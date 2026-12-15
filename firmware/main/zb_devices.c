/*
 * Danh sách thiết bị và bản đồ sóng.
 *
 * - Nhận diện: khi thiết bị vào mạng (hoặc lần đầu gateway nghe thấy nó), đọc một loạt thuộc tính của cluster
 *   Basic trong một lệnh, giống gateway Tuya làm: nhiều thiết bị Tuya chỉ chạy đúng sau khi được đọc kiểu này.
 * - Bản đồ sóng: đọc bảng hàng xóm của gateway, rồi hỏi lần lượt từng router (Mgmt_Lqi_req) xem nó nghe thấy
 *   ai, chất lượng sóng (LQI 0–255) bao nhiêu. Thiết bị chạy pin không trả lời lệnh này; nó hiện qua router cha.
 * - Hàm có hậu tố "_zb" phải chạy khi đang giữ khóa Zigbee (trong task Zigbee, hoặc đã esp_zigbee_lock_acquire).
 *   Hẹn giờ alarm_timer chạy trong task esp_timer nên tự lấy khóa. Thứ tự khóa luôn là: Zigbee trước, s_lock sau.
 */

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "esp_check.h"
#include "esp_log.h"
#include "esp_timer.h"
#include "freertos/FreeRTOS.h"
#include "freertos/semphr.h"
#include "nvs.h"

#include "alarm_timer.h"
#include "esp_zigbee.h"

#include "sys_util.h"
#include "zb_devices.h"
#include "zb_gateway.h"

static const char *TAG = "ZB_DEV";

#define NVS_NS            "zbdev"
#define SAVE_VERSION      1
#define INTERVIEW_TRIES   5
#define INTERVIEW_GAP_US  (20LL * 1000000)
#define MAP_FIRST_MS      (20 * 1000)
#define MAP_PERIOD_MS     (5 * 60 * 1000) /* mỗi router chỉ 1–2 gói nhỏ, quét dày để số sóng không bị cũ */
#define MAP_REQ_TIMEOUT_MS (6000)
#define TICK_MS           (30 * 1000)
#define NO_ADDR           0xFFFF

typedef struct __attribute__((packed)) {
    uint8_t  ieee[8];
    uint16_t short_addr;
    char     name[32];
    char     manufacturer[33];
    char     model[33];
    uint8_t  power_source;
    uint8_t  type;
    uint8_t  interviewed;
} saved_dev_t;

static SemaphoreHandle_t  s_lock;
static zb_device_t        s_devs[ZB_DEV_MAX];
static size_t             s_dev_count;
static zb_link_t          s_links[ZB_LINK_MAX];
static size_t             s_link_count;
static zb_map_info_t      s_map;
static esp_timer_handle_t s_save_timer;

/* Hàng đợi router cần hỏi trong lần quét hiện tại */
static uint16_t s_queue[ZB_DEV_MAX + 1];
static size_t   s_queue_len, s_queue_pos;
static uint32_t s_req_seq; /* chống callback/timeout của yêu cầu cũ */

static void lock(void) { xSemaphoreTake(s_lock, portMAX_DELAY); }
static void unlock(void) { xSemaphoreGive(s_lock); }

const char *zb_dev_type_str(uint8_t type)
{
    switch (type) {
    case ZB_DEV_TYPE_ROUTER: return "router";
    case ZB_DEV_TYPE_END_DEVICE: return "end_device";
    default: return "unknown";
    }
}

/* ---------- Lưu / đọc flash ---------- */
static void save_timer_cb(void *arg)
{
    saved_dev_t *buf = calloc(ZB_DEV_MAX, sizeof(saved_dev_t));
    if (!buf) {
        return;
    }
    lock();
    size_t n = s_dev_count;
    for (size_t i = 0; i < n; i++) {
        const zb_device_t *d = &s_devs[i];
        saved_dev_t       *o = &buf[i];
        memcpy(o->ieee, d->ieee, 8);
        o->short_addr = d->short_addr;
        memcpy(o->name, d->name, sizeof(o->name));
        memcpy(o->manufacturer, d->manufacturer, sizeof(o->manufacturer));
        memcpy(o->model, d->model, sizeof(o->model));
        o->power_source = d->power_source;
        o->type         = d->type;
        o->interviewed  = d->interviewed;
    }
    unlock();
    nvs_handle_t h;
    if (nvs_open(NVS_NS, NVS_READWRITE, &h) == ESP_OK) {
        nvs_set_u8(h, "ver", SAVE_VERSION);
        esp_err_t err = n ? nvs_set_blob(h, "devs", buf, n * sizeof(saved_dev_t)) : nvs_erase_key(h, "devs");
        if (err == ESP_OK || err == ESP_ERR_NVS_NOT_FOUND) {
            nvs_commit(h);
        } else {
            ESP_LOGW(TAG, "Lưu danh sách thiết bị lỗi: %s", esp_err_to_name(err));
        }
        nvs_close(h);
    }
    free(buf);
}

static void schedule_save(void)
{
    esp_timer_stop(s_save_timer);
    esp_timer_start_once(s_save_timer, 2 * 1000000);
}

static void load(void)
{
    nvs_handle_t h;
    if (nvs_open(NVS_NS, NVS_READONLY, &h) != ESP_OK) {
        return;
    }
    uint8_t ver = 0;
    size_t  len = 0;
    if (nvs_get_u8(h, "ver", &ver) == ESP_OK && ver == SAVE_VERSION && nvs_get_blob(h, "devs", NULL, &len) == ESP_OK &&
        len % sizeof(saved_dev_t) == 0 && len / sizeof(saved_dev_t) <= ZB_DEV_MAX) {
        saved_dev_t *buf = malloc(len ? len : 1);
        if (buf && nvs_get_blob(h, "devs", buf, &len) == ESP_OK) {
            s_dev_count = len / sizeof(saved_dev_t);
            for (size_t i = 0; i < s_dev_count; i++) {
                zb_device_t *d = &s_devs[i];
                memset(d, 0, sizeof(*d));
                memcpy(d->ieee, buf[i].ieee, 8);
                d->short_addr = buf[i].short_addr;
                memcpy(d->name, buf[i].name, sizeof(d->name));
                memcpy(d->manufacturer, buf[i].manufacturer, sizeof(d->manufacturer));
                memcpy(d->model, buf[i].model, sizeof(d->model));
                d->name[sizeof(d->name) - 1]                 = 0;
                d->manufacturer[sizeof(d->manufacturer) - 1] = 0;
                d->model[sizeof(d->model) - 1]               = 0;
                d->power_source                              = buf[i].power_source;
                d->type                                      = buf[i].type;
                d->interviewed                               = buf[i].interviewed;
                d->parent                                    = NO_ADDR;
            }
        }
        free(buf);
    }
    nvs_close(h);
}

/* ---------- Bảng thiết bị (gọi khi đang giữ lock) ---------- */
static const uint8_t ZERO_IEEE[8];

static zb_device_t *find_by_short(uint16_t short_addr)
{
    for (size_t i = 0; i < s_dev_count; i++) {
        if (s_devs[i].short_addr == short_addr) {
            return &s_devs[i];
        }
    }
    return NULL;
}

static zb_device_t *find_by_ieee(const uint8_t ieee[8])
{
    for (size_t i = 0; i < s_dev_count; i++) {
        if (memcmp(s_devs[i].ieee, ieee, 8) == 0) {
            return &s_devs[i];
        }
    }
    return NULL;
}

/* Thêm hoặc cập nhật thiết bị theo IEEE. Trả về NULL nếu đầy. `*changed` = có gì cần lưu. */
static zb_device_t *upsert(const uint8_t ieee[8], uint16_t short_addr, uint8_t type, bool *changed)
{
    zb_device_t *d = find_by_ieee(ieee);
    if (!d) {
        if (s_dev_count >= ZB_DEV_MAX) {
            return NULL;
        }
        d = &s_devs[s_dev_count++];
        memset(d, 0, sizeof(*d));
        memcpy(d->ieee, ieee, 8);
        d->power_source = 0xFF;
        d->parent       = NO_ADDR;
        d->short_addr   = short_addr;
        *changed        = true;
    }
    if (d->short_addr != short_addr) {
        /* Địa chỉ ngắn đổi (thiết bị vào lại mạng): bỏ bản ghi cũ trùng địa chỉ nếu có */
        zb_device_t *other = find_by_short(short_addr);
        if (other && other != d) {
            other->short_addr = NO_ADDR;
        }
        d->short_addr = short_addr;
        *changed      = true;
    }
    if (type != ZB_DEV_TYPE_UNKNOWN && d->type != type) {
        d->type  = type;
        *changed = true;
    }
    return d;
}

static uint8_t map_nwk_type(uint8_t nwk_type)
{
    switch (nwk_type) {
    case EZB_NWK_DEVICE_TYPE_ROUTER: return ZB_DEV_TYPE_ROUTER;
    case EZB_NWK_DEVICE_TYPE_END_DEVICE: return ZB_DEV_TYPE_END_DEVICE;
    default: return ZB_DEV_TYPE_UNKNOWN;
    }
}

static void emit_simple(const char *type)
{
    char json[40];
    snprintf(json, sizeof(json), "{\"type\":\"%s\"}", type);
    zb_gateway_emit(json);
}

/* ---------- Nhận diện (đọc cluster Basic) ---------- */
static void send_interview_zb(zb_device_t *d)
{
    /* Đọc nhiều thuộc tính trong một lần như gateway Tuya: hãng, phiên bản ZCL, phiên bản app, model,
     * nguồn điện, 0xFFFE (thuộc tính riêng Tuya hay hỏi). */
    uint16_t attrs[] = {
        EZB_ZCL_ATTR_BASIC_MANUFACTURER_NAME_ID, EZB_ZCL_ATTR_BASIC_ZCL_VERSION_ID,
        EZB_ZCL_ATTR_BASIC_APPLICATION_VERSION_ID, EZB_ZCL_ATTR_BASIC_MODEL_IDENTIFIER_ID,
        EZB_ZCL_ATTR_BASIC_POWER_SOURCE_ID, 0xFFFE,
    };
    ezb_zcl_read_attr_cmd_t cmd = {
        .cmd_ctrl =
            {
                .dst_addr.addr_mode    = EZB_ADDR_MODE_SHORT,
                .dst_addr.u.short_addr = d->short_addr,
                .dst_ep                = 1,
                .src_ep                = ZB_GATEWAY_EP_ID,
                .cluster_id            = EZB_ZCL_CLUSTER_ID_BASIC,
            },
        .payload.attr_number = sizeof(attrs) / sizeof(attrs[0]),
        .payload.attr_field  = attrs,
    };
    d->interview_tries++;
    d->interview_sent_us = esp_timer_get_time();
    ezb_err_t err        = ezb_zcl_read_attr_cmd_req(&cmd);
    ESP_LOGI(TAG, "Nhận diện thiết bị 0x%04hx (lần %d)%s", d->short_addr, d->interview_tries,
             err == EZB_ERR_NONE ? "" : ": gửi lỗi");
}

static bool interview_due(const zb_device_t *d)
{
    return !d->interviewed && d->short_addr != NO_ADDR && d->interview_tries < INTERVIEW_TRIES &&
           esp_timer_get_time() - d->interview_sent_us > INTERVIEW_GAP_US;
}

static void copy_zcl_string(char *dst, size_t size, const void *value)
{
    const uint8_t *v   = value;
    size_t         len = v[0] == 0xFF ? 0 : v[0];
    if (len >= size) {
        len = size - 1;
    }
    memcpy(dst, v + 1, len);
    dst[len] = 0;
    /* Bỏ ký tự điều khiển và khoảng trắng cuối (một số hãng đệm thêm 0x00 / dấu cách) */
    for (size_t i = 0; i < len; i++) {
        if ((uint8_t)dst[i] < 0x20) {
            dst[i] = 0;
            break;
        }
    }
    for (int i = (int)strlen(dst) - 1; i >= 0 && dst[i] == ' '; i--) {
        dst[i] = 0;
    }
}

static void on_read_attr_rsp_zb(ezb_zcl_cmd_read_attr_rsp_message_t *m)
{
    m->out.result = EZB_ZCL_STATUS_SUCCESS;
    if (m->info.cluster_id != EZB_ZCL_CLUSTER_ID_BASIC || m->in.header->src_addr.addr_mode != EZB_ADDR_MODE_SHORT) {
        return;
    }
    uint16_t src = m->in.header->src_addr.u.short_addr;
    bool     changed = false;
    char     manuf[33] = "", model[33] = "";
    uint8_t  power = 0xFF;
    for (ezb_zcl_read_attr_rsp_variable_t *v = m->in.variables; v; v = v->next) {
        if (v->status != EZB_ZCL_STATUS_SUCCESS || !v->attr_value) {
            continue;
        }
        switch (v->attr_id) {
        case EZB_ZCL_ATTR_BASIC_MANUFACTURER_NAME_ID: copy_zcl_string(manuf, sizeof(manuf), v->attr_value); break;
        case EZB_ZCL_ATTR_BASIC_MODEL_IDENTIFIER_ID: copy_zcl_string(model, sizeof(model), v->attr_value); break;
        case EZB_ZCL_ATTR_BASIC_POWER_SOURCE_ID: power = *(uint8_t *)v->attr_value; break;
        default: break;
        }
    }
    lock();
    zb_device_t *d = find_by_short(src);
    if (d) {
        if (manuf[0] && strcmp(d->manufacturer, manuf)) {
            strlcpy(d->manufacturer, manuf, sizeof(d->manufacturer));
            changed = true;
        }
        if (model[0] && strcmp(d->model, model)) {
            strlcpy(d->model, model, sizeof(d->model));
            changed = true;
        }
        if (power != 0xFF && d->power_source != power) {
            d->power_source = power;
            changed         = true;
        }
        if (!d->interviewed && (d->manufacturer[0] || d->model[0])) {
            d->interviewed = true;
            changed        = true;
        }
    }
    unlock();
    ESP_LOGI(TAG, "Thiết bị 0x%04hx: hãng \"%s\", model \"%s\", nguồn 0x%02x", src, manuf, model, power);
    if (changed) {
        schedule_save();
        emit_simple("devices");
    }
}

static void zcl_action_handler(ezb_zcl_core_action_callback_id_t id, void *message)
{
    if (id == EZB_ZCL_CORE_READ_ATTR_RSP_CB_ID) {
        on_read_attr_rsp_zb(message);
    }
}

/* LQI do chính gateway đo: chip ESP32-C6 cho thang rất thấp (≈ RSSI + 97, sát nhau cũng chỉ ~30) nên không so được
 * với LQI router Tuya báo về (sát nhau ~110–150). Quy về cùng thang 0–255 theo RSSI: -100 dBm (ngưỡng nghe được)
 * là 0, -50 dBm trở lên là 255. Mốc giao diện: >= 120 (≈ -76 dBm) mạnh, >= 60 (≈ -88 dBm) trung bình. */
static uint8_t gw_lqi(int8_t rssi, uint8_t raw_lqi)
{
    int r = (rssi < 0 && rssi > -128) ? rssi : (int)raw_lqi - 97;
    int v = (r + 100) * 255 / 50;
    return v < 0 ? 0 : v > 255 ? 255 : (uint8_t)v;
}

/* Tìm thiết bị trong bảng hàng xóm của chính gateway (nối thẳng, có RSSI). */
static bool local_neighbor_zb(uint16_t short_addr, ezb_nwk_neighbor_info_t *out)
{
    ezb_nwk_info_iterator_t it = EZB_NWK_INFO_ITERATOR_INIT;
    while (ezb_nwk_get_next_neighbor(&it, out) == EZB_ERR_NONE) {
        if (out->short_addr == short_addr) {
            return true;
        }
    }
    return false;
}

/* Mọi gói ZCL nhận được: cập nhật "lần cuối thấy", sóng nếu nối thẳng, nhận diện nếu chưa. */
static bool raw_frame_handler(const ezb_zcl_raw_frame_t *f)
{
    if (!f || !f->header || f->header->src_addr.addr_mode != EZB_ADDR_MODE_SHORT) {
        return false;
    }
    uint16_t                src = f->header->src_addr.u.short_addr;
    ezb_nwk_neighbor_info_t nb;
    bool                    direct  = local_neighbor_zb(src, &nb);
    bool                    changed = false, added = false;

    lock();
    zb_device_t *d = find_by_short(src);
    if (!d) {
        ezb_extaddr_t ieee;
        if (ezb_address_extended_by_short(src, &ieee) == EZB_ERR_NONE && memcmp(ieee.u8, ZERO_IEEE, 8)) {
            d     = upsert(ieee.u8, src, direct ? map_nwk_type(nb.device_type) : ZB_DEV_TYPE_UNKNOWN, &changed);
            added = d != NULL;
        }
    }
    bool due = false;
    if (d) {
        d->last_seen_us = esp_timer_get_time();
        if (direct) {
            d->lqi        = gw_lqi(nb.rssi, nb.lqi);
            d->rssi       = nb.rssi;
            d->has_signal = true;
            d->has_rssi   = true;
            d->parent     = 0x0000;
        }
        due = interview_due(d);
        if (due) {
            send_interview_zb(d);
        }
    }
    unlock();
    if (changed) {
        schedule_save();
    }
    if (added) {
        emit_simple("devices");
    }
    return false; /* để stack xử lý tiếp như bình thường */
}

/* ---------- Bản đồ sóng ---------- */
static void add_link(uint16_t from, uint16_t to, uint8_t lqi, uint8_t relation)
{
    for (size_t i = 0; i < s_link_count; i++) {
        if (s_links[i].from == from && s_links[i].to == to) {
            s_links[i].lqi      = lqi;
            s_links[i].relation = relation;
            return;
        }
    }
    if (s_link_count < ZB_LINK_MAX) {
        s_links[s_link_count++] = (zb_link_t){.from = from, .to = to, .lqi = lqi, .relation = relation};
    }
}

static bool queued(uint16_t short_addr)
{
    for (size_t i = 0; i < s_queue_len; i++) {
        if (s_queue[i] == short_addr) {
            return true;
        }
    }
    return false;
}

static void enqueue_router(uint16_t short_addr)
{
    if (short_addr != 0x0000 && !queued(short_addr) && s_queue_len < sizeof(s_queue) / sizeof(s_queue[0])) {
        s_queue[s_queue_len++] = short_addr;
    }
}

/* Lấy LQI liên kết giữa a và b: lấy chiều yếu hơn nếu đo được cả hai chiều. */
static int link_lqi(uint16_t a, uint16_t b)
{
    int best = -1;
    for (size_t i = 0; i < s_link_count; i++) {
        const zb_link_t *l = &s_links[i];
        if ((l->from == a && l->to == b) || (l->from == b && l->to == a)) {
            best = best < 0 ? l->lqi : (l->lqi < best ? l->lqi : best);
        }
    }
    return best;
}

/* Quét xong: tính sóng của từng thiết bị không nối thẳng gateway (theo router cha / router tốt nhất). */
static void finish_scan_zb(void)
{
    lock();
    for (size_t i = 0; i < s_dev_count; i++) {
        zb_device_t *d = &s_devs[i];
        if (d->short_addr == NO_ADDR) {
            continue;
        }
        int best = -1;
        if (d->type == ZB_DEV_TYPE_END_DEVICE && d->parent != NO_ADDR) {
            best = link_lqi(d->short_addr, d->parent);
        } else {
            /* Router: liên kết tốt nhất tới router khác hoặc gateway */
            for (size_t k = 0; k < s_link_count; k++) {
                const zb_link_t *l = &s_links[k];
                if (l->from == d->short_addr || l->to == d->short_addr) {
                    int v = link_lqi(l->from, l->to);
                    best  = v > best ? v : best;
                }
            }
        }
        if (best >= 0 && !(d->has_rssi && d->parent == 0x0000)) {
            d->lqi        = (uint8_t)best;
            d->has_signal = true;
        }
    }
    s_map.scanning      = false;
    s_map.scanned_us    = esp_timer_get_time();
    s_map.routers_total = s_queue_len;
    size_t links = s_link_count, devs = s_dev_count;
    unlock();
    ESP_LOGI(TAG, "Quét bản đồ xong: %u thiết bị, %u liên kết, %u/%u router không trả lời", (unsigned)devs,
             (unsigned)links, s_map.routers_failed, s_map.routers_total);
    emit_simple("map");

    /* Thiết bị cắm điện chưa nhận diện: hỏi luôn */
    lock();
    for (size_t i = 0; i < s_dev_count; i++) {
        if (s_devs[i].type != ZB_DEV_TYPE_END_DEVICE && interview_due(&s_devs[i])) {
            send_interview_zb(&s_devs[i]);
        }
    }
    unlock();
}

static void send_lqi_req_zb(uint16_t dst, uint8_t start_index);

static void next_router_zb(void)
{
    if (s_queue_pos >= s_queue_len) {
        finish_scan_zb();
        return;
    }
    send_lqi_req_zb(s_queue[s_queue_pos], 0);
}

static void lqi_timeout_cb(alarm_timer_arg_t seq)
{
    esp_zigbee_lock_acquire(portMAX_DELAY);
    if (seq != s_req_seq || !s_map.scanning) {
        esp_zigbee_lock_release();
        return;
    }
    ESP_LOGW(TAG, "Router 0x%04hx không trả lời bảng hàng xóm", s_queue[s_queue_pos]);
    s_map.routers_failed++;
    s_req_seq++;
    s_queue_pos++;
    next_router_zb();
    esp_zigbee_lock_release();
}

static void lqi_rsp_cb(const ezb_zdo_nwk_mgmt_lqi_req_result_t *result, void *user_ctx)
{
    uint32_t seq = (uint32_t)(uintptr_t)user_ctx;
    if (seq != s_req_seq || !s_map.scanning) {
        return; /* đã hết giờ chờ, bỏ */
    }
    s_req_seq++;
    uint16_t router = s_queue[s_queue_pos];
    const ezb_zdp_nwk_mgmt_lqi_rsp_field_t *rsp = result ? result->rsp : NULL;
    if (!rsp || result->error != EZB_ERR_NONE || rsp->status != 0) {
        ESP_LOGW(TAG, "Router 0x%04hx trả lỗi bảng hàng xóm", router);
        s_map.routers_failed++;
        s_queue_pos++;
        next_router_zb();
        return;
    }
    ezb_extpanid_t our_pan;
    ezb_nwk_get_extended_panid(&our_pan);
    bool changed = false;
    lock();
    for (uint8_t i = 0; i < rsp->neighbor_table_list_count; i++) {
        const ezb_zdp_nwk_mgmt_lqi_neighbor_table_entry_t *e = &rsp->neighbor_table_list[i];
        if (memcmp(e->extended_pan_id.u8, our_pan.u8, 8) != 0) {
            continue; /* hàng xóm thuộc mạng khác */
        }
        add_link(router, e->nwk_addr, e->lqa, e->affinity);
        if (e->device_type == EZB_NWK_DEVICE_TYPE_COORDINATOR) {
            continue;
        }
        zb_device_t *d = NULL;
        if (memcmp(e->extended_addr.u8, ZERO_IEEE, 8) && e->extended_addr.u64 != UINT64_MAX) {
            d = upsert(e->extended_addr.u8, e->nwk_addr, map_nwk_type(e->device_type), &changed);
        }
        if (d && e->affinity == EZB_NWK_RELATIONSHIP_CHILD) {
            d->parent = router;
        }
        if (e->device_type == EZB_NWK_DEVICE_TYPE_ROUTER) {
            enqueue_router(e->nwk_addr);
        }
    }
    unlock();
    if (changed) {
        schedule_save();
        emit_simple("devices");
    }
    uint8_t next = rsp->start_index + rsp->neighbor_table_list_count;
    if (rsp->neighbor_table_list_count && next < rsp->neighbor_table_entries) {
        send_lqi_req_zb(router, next); /* còn trang sau */
    } else {
        s_queue_pos++;
        next_router_zb();
    }
}

static void send_lqi_req_zb(uint16_t dst, uint8_t start_index)
{
    uint32_t                   seq = ++s_req_seq;
    ezb_zdo_nwk_mgmt_lqi_req_t req = {
        .dst_nwk_addr      = dst,
        .field.start_index = start_index,
        .cb                = lqi_rsp_cb,
        .user_ctx          = (void *)(uintptr_t)seq,
    };
    if (ezb_zdo_nwk_mgmt_lqi_req(&req) != EZB_ERR_NONE) {
        ESP_LOGW(TAG, "Gửi Mgmt_Lqi_req tới 0x%04hx lỗi", dst);
        s_map.routers_failed++;
        s_queue_pos++;
        next_router_zb();
        return;
    }
    alarm_timer_schedule(lqi_timeout_cb, seq, MAP_REQ_TIMEOUT_MS);
}

static void start_scan_zb(void)
{
    if (s_map.scanning) {
        return;
    }
    bool changed = false;
    lock();
    s_map.scanning       = true;
    s_map.routers_failed = 0;
    s_link_count         = 0;
    s_queue_len = s_queue_pos = 0;
    for (size_t i = 0; i < s_dev_count; i++) {
        s_devs[i].parent = NO_ADDR;
        if (!s_devs[i].has_rssi) {
            s_devs[i].has_signal = false;
        }
        s_devs[i].has_rssi = false;
    }
    /* Hàng xóm của chính gateway: đo trực tiếp, có cả RSSI */
    ezb_nwk_info_iterator_t it = EZB_NWK_INFO_ITERATOR_INIT;
    ezb_nwk_neighbor_info_t nb;
    while (ezb_nwk_get_next_neighbor(&it, &nb) == EZB_ERR_NONE) {
        add_link(0x0000, nb.short_addr, gw_lqi(nb.rssi, nb.lqi), nb.relationship);
        zb_device_t *d = NULL;
        if (memcmp(nb.ieee_addr.u8, ZERO_IEEE, 8)) {
            d = upsert(nb.ieee_addr.u8, nb.short_addr, map_nwk_type(nb.device_type), &changed);
        }
        if (d) {
            d->lqi        = gw_lqi(nb.rssi, nb.lqi);
            d->rssi       = nb.rssi;
            d->has_signal = true;
            d->has_rssi   = true;
            /* Nằm trong bảng hàng xóm của gateway = nối thẳng vào gateway (con hoặc router cạnh) */
            d->parent = 0x0000;
        }
        if (nb.device_type == EZB_NWK_DEVICE_TYPE_ROUTER) {
            enqueue_router(nb.short_addr);
        }
    }
    /* Router đã biết mà không nằm trong bảng hàng xóm của gateway cũng hỏi luôn */
    for (size_t i = 0; i < s_dev_count; i++) {
        if (s_devs[i].type == ZB_DEV_TYPE_ROUTER && s_devs[i].short_addr != NO_ADDR) {
            enqueue_router(s_devs[i].short_addr);
        }
    }
    unlock();
    ESP_LOGI(TAG, "Bắt đầu quét bản đồ sóng (%u router cần hỏi)", (unsigned)s_queue_len);
    if (changed) {
        schedule_save();
        emit_simple("devices");
    }
    emit_simple("map");
    next_router_zb();
}

static void scan_alarm_cb(alarm_timer_arg_t arg)
{
    esp_zigbee_lock_acquire(portMAX_DELAY);
    start_scan_zb();
    esp_zigbee_lock_release();
    alarm_timer_schedule(scan_alarm_cb, 0, MAP_PERIOD_MS);
}

/* Định kỳ: thử nhận diện lại thiết bị cắm điện chưa nhận diện được */
static void tick_cb(alarm_timer_arg_t arg)
{
    esp_zigbee_lock_acquire(portMAX_DELAY);
    lock();
    for (size_t i = 0; i < s_dev_count; i++) {
        zb_device_t *d = &s_devs[i];
        if (d->type != ZB_DEV_TYPE_END_DEVICE && interview_due(d)) {
            send_interview_zb(d);
        }
    }
    unlock();
    esp_zigbee_lock_release();
    alarm_timer_schedule(tick_cb, 0, TICK_MS);
}

/* ---------- API ---------- */
esp_err_t zb_devices_init(void)
{
    s_lock = xSemaphoreCreateMutex();
    ESP_RETURN_ON_FALSE(s_lock, ESP_ERR_NO_MEM, TAG, "Không tạo được mutex");
    const esp_timer_create_args_t t = {.callback = save_timer_cb, .name = "zbdev_save"};
    ESP_RETURN_ON_ERROR(esp_timer_create(&t, &s_save_timer), TAG, "Tạo timer lỗi");
    load();
    ESP_LOGI(TAG, "Đã nhớ %u thiết bị", (unsigned)s_dev_count);
    return ESP_OK;
}

void zb_devices_on_network_ready(void)
{
    static bool done;
    if (done) {
        return;
    }
    done = true;
    ezb_zcl_core_action_handler_register(zcl_action_handler);
    ezb_zcl_raw_command_handler_register(raw_frame_handler);
    alarm_timer_schedule(scan_alarm_cb, 0, MAP_FIRST_MS);
    alarm_timer_schedule(tick_cb, 0, TICK_MS);
}

static void announce_interview_cb(alarm_timer_arg_t short_addr)
{
    esp_zigbee_lock_acquire(portMAX_DELAY);
    lock();
    zb_device_t *d = find_by_short((uint16_t)short_addr);
    if (d && interview_due(d)) {
        send_interview_zb(d);
    }
    unlock();
    esp_zigbee_lock_release();
}

void zb_devices_on_announce(uint16_t short_addr, const uint8_t ieee[8])
{
    bool changed = false;
    lock();
    zb_device_t *d = upsert(ieee, short_addr, ZB_DEV_TYPE_UNKNOWN, &changed);
    if (d) {
        d->last_seen_us      = esp_timer_get_time();
        d->interview_tries   = 0;
        d->interview_sent_us = 0;
    }
    unlock();
    if (!d) {
        ESP_LOGW(TAG, "Danh sách thiết bị đã đầy (%d)", ZB_DEV_MAX);
        return;
    }
    if (changed) {
        schedule_save();
    }
    emit_simple("devices");
    /* Chờ thiết bị xong bước vào mạng (nhận khóa, xin địa chỉ) rồi mới hỏi */
    alarm_timer_schedule(announce_interview_cb, short_addr, 1500);
}

size_t zb_devices_snapshot(zb_device_t *out, size_t max)
{
    lock();
    size_t n = s_dev_count < max ? s_dev_count : max;
    memcpy(out, s_devs, n * sizeof(zb_device_t));
    unlock();
    return n;
}

esp_err_t zb_devices_rename(const uint8_t ieee[8], const char *name)
{
    ESP_RETURN_ON_FALSE(name && strlen(name) < sizeof(((zb_device_t *)0)->name), ESP_ERR_INVALID_ARG, TAG,
                        "Tên quá dài");
    lock();
    zb_device_t *d = find_by_ieee(ieee);
    if (d) {
        strlcpy(d->name, name, sizeof(d->name));
    }
    unlock();
    ESP_RETURN_ON_FALSE(d, ESP_ERR_NOT_FOUND, TAG, "Không có thiết bị này");
    schedule_save();
    emit_simple("devices");
    return ESP_OK;
}

esp_err_t zb_devices_scan_map(void)
{
    ESP_RETURN_ON_FALSE(esp_zigbee_lock_acquire(pdMS_TO_TICKS(2000)), ESP_ERR_TIMEOUT, TAG, "Zigbee bận");
    start_scan_zb();
    esp_zigbee_lock_release();
    return ESP_OK;
}

size_t zb_devices_get_map(zb_link_t *out, size_t max, zb_map_info_t *info)
{
    lock();
    size_t n = s_link_count < max ? s_link_count : max;
    memcpy(out, s_links, n * sizeof(zb_link_t));
    if (info) {
        *info = s_map;
        if (s_map.scanning) {
            info->routers_total = s_queue_len;
        }
    }
    unlock();
    return n;
}
