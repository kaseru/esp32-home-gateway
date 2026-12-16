/*
 * Device list and signal map.
 *
 * - Interview: when a device joins (or the gateway hears it for the first time), read a batch of Basic cluster
 *   attributes in one command, the way the Tuya gateway does: many Tuya devices only work correctly after this read.
 * - Signal map: read the gateway's neighbor table, then ask each router in turn (Mgmt_Lqi_req) whom it hears and
 *   with what signal quality (LQI 0–255). Battery devices do not answer this; they show up via their parent router.
 * - Functions with the "_zb" suffix must run while holding the Zigbee lock (in the Zigbee task, or after
 *   esp_zigbee_lock_acquire). The alarm_timer runs in the esp_timer task and takes the lock itself. Lock order is
 *   always: Zigbee first, then s_lock.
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
#define MAP_PERIOD_MS     (5 * 60 * 1000) /* only 1–2 small packets per router, scan often so signal values stay fresh */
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

/* Endpoints are stored under a separate key ("eps") so old device lists (key "devs") still load as before */
#define EPS_VERSION 1
typedef struct __attribute__((packed)) {
    uint8_t ieee[8];
    uint8_t ep_count;
    zb_ep_t eps[ZB_EP_MAX];
} saved_eps_t;

static SemaphoreHandle_t  s_lock;
static zb_device_t        s_devs[ZB_DEV_MAX];
static size_t             s_dev_count;
static zb_link_t          s_links[ZB_LINK_MAX];
static size_t             s_link_count;
static zb_map_info_t      s_map;
static esp_timer_handle_t s_save_timer;

/* Queue of routers to ask in the current scan */
static uint16_t s_queue[ZB_DEV_MAX + 1];
static size_t   s_queue_len, s_queue_pos;
static uint32_t s_req_seq; /* guards against callbacks/timeouts of stale requests */

/* Recently received ZCL frames (ring buffer) */
static zb_frame_t s_frames[ZB_FRAME_LOG];
static size_t     s_frame_pos, s_frame_count;

#define CL_POWER    0x0001
#define CL_TEMP     0x0402
#define CL_HUMIDITY 0x0405
#define CL_ONOFF    0x0006
#define CL_ELEC     0x0B04
#define CL_METER    0x0702
#define SETUP_GAP_US (3LL * 1000000)
#define MS_IDLE  0
#define MS_RUN   1
#define MS_DONE  2
#define MS_FAIL  3
#define MS_STEP_TIMEOUT_MS (8000)              /* if a setup step gets no answer, give up on the device and retry later */
#define MS_RETRY_US        (5LL * 60 * 1000000)
#define POLL_STALE_US      (60LL * 1000000)    /* re-read the state of mains-powered devices that stay silent too long */
#define READ_WAIT_US       (10LL * 1000000)    /* wait for the answer to a periodic read */
#define OFFLINE_MISSES     3
#define CMD_TIMEOUT_MS     3000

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

bool zb_dev_is_mains(const zb_device_t *d)
{
    uint8_t p = d->power_source & 0x7f;
    return d->type == ZB_DEV_TYPE_ROUTER || p == 1 || p == 2 || p == 4;
}

bool zb_ep_has_in(const zb_ep_t *ep, uint16_t cluster)
{
    for (uint8_t i = 0; i < ep->n_in; i++) {
        if (ep->cl[i] == cluster) {
            return true;
        }
    }
    return false;
}

/* ---------- Flash save / load ---------- */
static void save_eps(nvs_handle_t h)
{
    saved_eps_t *buf = calloc(ZB_DEV_MAX, sizeof(saved_eps_t));
    if (!buf) {
        ESP_LOGW(TAG, "Out of memory while saving endpoints");
        return;
    }
    size_t n = 0;
    lock();
    for (size_t i = 0; i < s_dev_count; i++) {
        const zb_device_t *d = &s_devs[i];
        if (!d->eps_done) {
            continue;
        }
        memcpy(buf[n].ieee, d->ieee, 8);
        buf[n].ep_count = d->ep_count;
        memcpy(buf[n].eps, d->eps, sizeof(buf[n].eps));
        n++;
    }
    unlock();
    nvs_set_u8(h, "eps_ver", EPS_VERSION);
    esp_err_t err = n ? nvs_set_blob(h, "eps", buf, n * sizeof(saved_eps_t)) : nvs_erase_key(h, "eps");
    if (err != ESP_OK && err != ESP_ERR_NVS_NOT_FOUND) {
        ESP_LOGW(TAG, "Failed to save endpoints: %s", esp_err_to_name(err));
    }
    free(buf);
}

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
        save_eps(h);
        if (err == ESP_OK || err == ESP_ERR_NVS_NOT_FOUND) {
            nvs_commit(h);
        } else {
            ESP_LOGW(TAG, "Failed to save device list: %s", esp_err_to_name(err));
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
    uint8_t eps_ver = 0;
    len             = 0;
    if (nvs_get_u8(h, "eps_ver", &eps_ver) == ESP_OK && eps_ver == EPS_VERSION &&
        nvs_get_blob(h, "eps", NULL, &len) == ESP_OK && len % sizeof(saved_eps_t) == 0 && len) {
        saved_eps_t *eb = malloc(len);
        if (eb && nvs_get_blob(h, "eps", eb, &len) == ESP_OK) {
            for (size_t k = 0; k < len / sizeof(saved_eps_t); k++) {
                for (size_t i = 0; i < s_dev_count; i++) {
                    zb_device_t *d = &s_devs[i];
                    if (memcmp(d->ieee, eb[k].ieee, 8) == 0 && eb[k].ep_count <= ZB_EP_MAX) {
                        d->eps_done = true;
                        d->ep_count = eb[k].ep_count;
                        memcpy(d->eps, eb[k].eps, sizeof(d->eps));
                    }
                }
            }
        }
        free(eb);
    }
    nvs_close(h);
}

/* ---------- Device table (call while holding the lock) ---------- */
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

/* Add or update a device by IEEE. Returns NULL if full. `*changed` = something needs saving. */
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
        /* Short address changed (device rejoined): drop any old entry with the same address */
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

/* ---------- Interview (read the Basic cluster) ---------- */
static void send_interview_zb(zb_device_t *d)
{
    /* Read several attributes at once like the Tuya gateway: manufacturer, ZCL version, app version, model,
     * power source, 0xFFFE (a Tuya-specific attribute it often asks for). */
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
    ESP_LOGI(TAG, "Interviewing device 0x%04hx (try %d)%s", d->short_addr, d->interview_tries,
             err == EZB_ERR_NONE ? "" : ": send failed");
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
    /* Strip control characters and trailing spaces (some vendors pad with 0x00 / spaces) */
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

/* ---------- Sensors: setup and decoding readings ---------- */
/* Temperature/humidity sensor: a known model, or one that has reported temperature/humidity */
static bool is_climate(const zb_device_t *d)
{
    return d->has_temp || d->has_hum || !strncmp(d->model, "TS0201", 6) || !strncmp(d->model, "SNZB-02", 7) ||
           strstr(d->model, "weather") || strstr(d->model, "sensor_ht");
}

/* Steps for battery sensors, one step each time it wakes (sleepy devices cannot take many queued commands):
 * bind the cluster to the gateway so it sends reports here, then read the initial value. */
typedef struct {
    bool     bind;
    uint16_t cluster;
    uint16_t attrs[2];
    uint8_t  n;
} setup_step_t;
static const setup_step_t SETUP_STEPS[] = {
    {true, CL_TEMP, {0}, 0},          {true, CL_HUMIDITY, {0}, 0},  {true, CL_POWER, {0}, 0},
    {false, CL_TEMP, {0x0000}, 1},    {false, CL_HUMIDITY, {0x0000}, 1},
    {false, CL_POWER, {0x0021, 0x0020}, 2},
};
#define SETUP_DONE (sizeof(SETUP_STEPS) / sizeof(SETUP_STEPS[0]))

static void setup_next_zb(zb_device_t *d);

static void bind_rsp_cb(const ezb_zdp_bind_req_result_t *result, void *user_ctx)
{
    uint32_t ctx   = (uint32_t)(uintptr_t)user_ctx;
    uint16_t addr  = ctx & 0xFFFF;
    uint8_t  step  = ctx >> 16;
    bool     ok    = result && result->error == EZB_ERR_NONE && result->rsp;
    lock();
    zb_device_t *d = find_by_short(addr);
    if (d && d->setup_step == step) {
        if (ok) {
            ESP_LOGI(TAG, "Bind cluster 0x%04x of 0x%04hx: status 0x%02x", SETUP_STEPS[step].cluster, addr,
                     result->rsp->status);
            d->setup_step++;    /* even if the device reports it unsupported: skip this step */
            d->setup_sent_us = 0; /* it is awake: do the next step right away */
            setup_next_zb(d);
        } else {
            ESP_LOGW(TAG, "Bind cluster 0x%04x of 0x%04hx got no answer, retrying on next wake",
                     SETUP_STEPS[step].cluster, addr);
        }
    }
    unlock();
}

/* Call while holding the Zigbee lock and s_lock, right after hearing from the device (it is awake). */
static void setup_next_zb(zb_device_t *d)
{
    if (!d->interviewed || d->type != ZB_DEV_TYPE_END_DEVICE || !is_climate(d) || d->setup_step >= SETUP_DONE ||
        esp_timer_get_time() - d->setup_sent_us < SETUP_GAP_US) {
        return;
    }
    const setup_step_t *st = &SETUP_STEPS[d->setup_step];
    d->setup_sent_us       = esp_timer_get_time();
    if (st->bind) {
        ezb_zdo_bind_req_t req = {
            .dst_nwk_addr        = d->short_addr,
            .field.src_ep        = 1,
            .field.cluster_id    = st->cluster,
            .field.dst_addr_mode = 0x03,
            .field.dst_ep        = ZB_GATEWAY_EP_ID,
            .cb                  = bind_rsp_cb,
            .user_ctx            = (void *)(uintptr_t)(d->short_addr | ((uint32_t)d->setup_step << 16)),
        };
        memcpy(req.field.src_addr.u8, d->ieee, 8);
        ezb_get_extended_address(&req.field.dst_addr.extended_addr);
        ezb_err_t err = ezb_zdo_bind_req(&req);
        ESP_LOGI(TAG, "Bind cluster 0x%04x of 0x%04hx to gateway%s", st->cluster, d->short_addr,
                 err == EZB_ERR_NONE ? "" : ": send failed");
    } else {
        uint16_t               attrs[2] = {st->attrs[0], st->attrs[1]};
        ezb_zcl_read_attr_cmd_t cmd     = {
                .cmd_ctrl =
                {
                        .dst_addr.addr_mode    = EZB_ADDR_MODE_SHORT,
                        .dst_addr.u.short_addr = d->short_addr,
                        .dst_ep                = 1,
                        .src_ep                = ZB_GATEWAY_EP_ID,
                        .cluster_id            = st->cluster,
                },
                .payload.attr_number = st->n,
                .payload.attr_field  = attrs,
        };
        ezb_zcl_read_attr_cmd_req(&cmd);
        ESP_LOGI(TAG, "Reading cluster 0x%04x of 0x%04hx", st->cluster, d->short_addr);
        d->setup_step++; /* no need to wait for the read: values are taken whenever they arrive, and the device also reports periodically */
    }
}

/* ---------- Mains-powered devices: endpoints, bind, reporting, on/off ---------- */
/* Switches and plugs are always awake, so do all steps in one go, one device at a time:
 * 1. Endpoints unknown: Active_EP_req, then Simple_Desc_req for each endpoint, save to flash.
 * 2. Every endpoint with On/Off, and the first endpoint with 0x0B04 / 0x0702: bind to the gateway, configure
 *    reporting, read initial values. Redone on every gateway boot so the web has the state right away. */
typedef struct {
    uint8_t  ep;
    uint16_t cluster;
} bind_target_t;

static struct {
    bool     busy;
    uint16_t addr;
    uint8_t  phase; /* 0 query endpoints, 1 bind */
    uint8_t  step;
    uint32_t seq;   /* guards against callbacks / timeouts of stale requests */
} s_ms;

typedef struct {
    bool     used;
    uint16_t addr;
    uint8_t  ep;
    uint8_t  cmd;
    uint32_t seq;
    uint8_t  ieee[8];
} pending_cmd_t;
static pending_cmd_t s_cmds[8];
static uint32_t      s_cmd_seq;

static void ms_kick_zb(void);

static int ep_index(const zb_device_t *d, uint8_t ep)
{
    for (int i = 0; i < d->ep_count; i++) {
        if (d->eps[i].ep == ep) {
            return i;
        }
    }
    return -1;
}

static void send_read_zb(uint16_t addr, uint8_t ep, uint16_t cluster, const uint16_t *attrs, uint8_t n)
{
    uint16_t buf[8];
    memcpy(buf, attrs, n * sizeof(uint16_t));
    ezb_zcl_read_attr_cmd_t cmd = {
        .cmd_ctrl =
            {
                .dst_addr.addr_mode    = EZB_ADDR_MODE_SHORT,
                .dst_addr.u.short_addr = addr,
                .dst_ep                = ep,
                .src_ep                = ZB_GATEWAY_EP_ID,
                .cluster_id            = cluster,
            },
        .payload.attr_number = n,
        .payload.attr_field  = buf,
    };
    if (ezb_zcl_read_attr_cmd_req(&cmd) != EZB_ERR_NONE) {
        ESP_LOGW(TAG, "Failed to send read of cluster 0x%04x to 0x%04hx/%u", cluster, addr, ep);
    }
}

typedef struct {
    uint16_t attr;
    uint8_t  type;
    uint16_t min, max;
    uint32_t change;
} report_cfg_t;

static void send_report_cfg_zb(uint16_t addr, uint8_t ep, uint16_t cluster, const report_cfg_t *c, uint8_t n)
{
    ezb_zcl_config_report_record_t rec[4];
    memset(rec, 0, sizeof(rec));
    for (uint8_t i = 0; i < n && i < 4; i++) {
        rec[i].direction                    = EZB_ZCL_REPORTING_SEND;
        rec[i].attr_id                      = c[i].attr;
        rec[i].client.attr_type             = c[i].type;
        rec[i].client.min_interval          = c[i].min;
        rec[i].client.max_interval          = c[i].max;
        rec[i].client.reportable_change.u64 = c[i].change;
    }
    ezb_zcl_config_report_cmd_t cmd = {
        .cmd_ctrl =
            {
                .dst_addr.addr_mode    = EZB_ADDR_MODE_SHORT,
                .dst_addr.u.short_addr = addr,
                .dst_ep                = ep,
                .src_ep                = ZB_GATEWAY_EP_ID,
                .cluster_id            = cluster,
            },
        .payload.record_number = n,
        .payload.record_field  = rec,
    };
    if (ezb_zcl_config_report_cmd_req(&cmd) != EZB_ERR_NONE) {
        ESP_LOGW(TAG, "Failed to send configure reporting for cluster 0x%04x to 0x%04hx/%u", cluster, addr, ep);
    }
}

static const uint16_t READ_ONOFF[]     = {0x0000};
static const uint16_t READ_ELEC[]      = {0x050B, 0x0505, 0x0508};
static const uint16_t READ_ELEC_DIV[]  = {0x0604, 0x0605, 0x0600, 0x0601, 0x0602, 0x0603};
static const uint16_t READ_METER[]     = {0x0000};
static const uint16_t READ_METER_DIV[] = {0x0301, 0x0302};

/* Configure reporting and read the initial values of a cluster (after binding) */
static void configure_cluster_zb(uint16_t addr, uint8_t ep, uint16_t cluster)
{
    if (cluster == CL_ONOFF) {
        static const report_cfg_t r[] = {{0x0000, EZB_ZCL_ATTR_TYPE_BOOL, 0, 600, 0}};
        send_report_cfg_zb(addr, ep, cluster, r, 1);
        send_read_zb(addr, ep, cluster, READ_ONOFF, 1);
    } else if (cluster == CL_ELEC) {
        /* Thresholds are in the device's raw units (TS011F: 1 W, 1 V, 1 mA) */
        static const report_cfg_t r[] = {
            {0x050B, EZB_ZCL_ATTR_TYPE_INT16, 5, 300, 1},
            {0x0505, EZB_ZCL_ATTR_TYPE_UINT16, 5, 300, 2},
            {0x0508, EZB_ZCL_ATTR_TYPE_UINT16, 5, 300, 10},
        };
        send_report_cfg_zb(addr, ep, cluster, r, 3);
        send_read_zb(addr, ep, cluster, READ_ELEC_DIV, 6);
        send_read_zb(addr, ep, cluster, READ_ELEC, 3);
    } else if (cluster == CL_METER) {
        static const report_cfg_t r[] = {{0x0000, EZB_ZCL_ATTR_TYPE_UINT48, 10, 600, 1}};
        send_report_cfg_zb(addr, ep, cluster, r, 1);
        send_read_zb(addr, ep, cluster, READ_METER_DIV, 2);
        send_read_zb(addr, ep, cluster, READ_METER, 1);
    }
}

static int bind_targets(const zb_device_t *d, bind_target_t *out)
{
    int n = 0;
    for (int i = 0; i < d->ep_count; i++) {
        if (zb_ep_has_in(&d->eps[i], CL_ONOFF)) {
            out[n++] = (bind_target_t){d->eps[i].ep, CL_ONOFF};
        }
    }
    static const uint16_t meas[] = {CL_ELEC, CL_METER};
    for (int k = 0; k < 2; k++) {
        for (int i = 0; i < d->ep_count; i++) {
            if (zb_ep_has_in(&d->eps[i], meas[k])) {
                out[n++] = (bind_target_t){d->eps[i].ep, meas[k]};
                break;
            }
        }
    }
    return n;
}

static bool has_cluster(const zb_device_t *d, uint16_t cluster)
{
    for (int i = 0; i < d->ep_count; i++) {
        if (zb_ep_has_in(&d->eps[i], cluster)) return true;
    }
    return false;
}

static void ms_fail(zb_device_t *d, const char *why)
{
    ESP_LOGW(TAG, "Setup of device 0x%04hx stopped: %s, retrying in 5 minutes", d->short_addr, why);
    d->ms_state = MS_FAIL;
    d->ms_us    = esp_timer_get_time();
    s_ms.busy   = false;
}

static void ms_timeout_cb(alarm_timer_arg_t seq)
{
    esp_zigbee_lock_acquire(portMAX_DELAY);
    lock();
    if (s_ms.busy && seq == s_ms.seq) {
        zb_device_t *d = find_by_short(s_ms.addr);
        if (d) {
            ms_fail(d, "no answer");
        }
        s_ms.busy = false;
        ms_kick_zb();
    }
    unlock();
    esp_zigbee_lock_release();
}

static void active_ep_cb(const ezb_zdo_active_ep_req_result_t *result, void *user_ctx);
static void simple_desc_cb(const ezb_zdo_simple_desc_req_result_t *result, void *user_ctx);
static void ms_bind_cb(const ezb_zdp_bind_req_result_t *result, void *user_ctx);

/* Send the current step for the device being set up. Returns false if the device is done / stopped (s_ms.busy = false). */
static bool ms_step_zb(zb_device_t *d)
{
    void     *ctx = (void *)(uintptr_t)(++s_ms.seq);
    ezb_err_t err = EZB_ERR_NONE;
    if (s_ms.phase == 0) {
        if (s_ms.step == 0) {
            ezb_zdo_active_ep_req_t req = {
                .dst_nwk_addr                    = d->short_addr,
                .field.nwk_addr_of_interest      = d->short_addr,
                .cb                              = active_ep_cb,
                .user_ctx                        = ctx,
            };
            err = ezb_zdo_active_ep_req(&req);
            ESP_LOGI(TAG, "Querying endpoints of 0x%04hx", d->short_addr);
        } else if (s_ms.step - 1 < d->ep_count) {
            ezb_zdo_simple_desc_req_t req = {
                .dst_nwk_addr               = d->short_addr,
                .field.nwk_addr_of_interest = d->short_addr,
                .field.endpoint             = d->eps[s_ms.step - 1].ep,
                .cb                         = simple_desc_cb,
                .user_ctx                   = ctx,
            };
            err = ezb_zdo_simple_desc_req(&req);
        } else {
            d->eps_done = true;
            ESP_LOGI(TAG, "Device 0x%04hx: %u endpoints, On/Off %s, metering %s", d->short_addr, d->ep_count,
                     has_cluster(d, CL_ONOFF) ? "yes" : "no",
                     has_cluster(d, CL_ELEC) || has_cluster(d, CL_METER) ? "yes" : "no");
            schedule_save();
            emit_simple("devices");
            s_ms.phase = 1;
            s_ms.step  = 0;
        }
    }
    if (s_ms.phase == 1) {
        bind_target_t t[ZB_EP_MAX + 2];
        int           n = bind_targets(d, t);
        if (s_ms.step >= n) {
            d->ms_state = MS_DONE;
            s_ms.busy   = false;
            ESP_LOGI(TAG, "Setup of device 0x%04hx done", d->short_addr);
            return false;
        }
        ezb_zdo_bind_req_t req = {
            .dst_nwk_addr        = d->short_addr,
            .field.src_ep        = t[s_ms.step].ep,
            .field.cluster_id    = t[s_ms.step].cluster,
            .field.dst_addr_mode = 0x03,
            .field.dst_ep        = ZB_GATEWAY_EP_ID,
            .cb                  = ms_bind_cb,
            .user_ctx            = ctx,
        };
        memcpy(req.field.src_addr.u8, d->ieee, 8);
        ezb_get_extended_address(&req.field.dst_addr.extended_addr);
        err = ezb_zdo_bind_req(&req);
        ESP_LOGI(TAG, "Bind cluster 0x%04x endpoint %u of 0x%04hx to gateway", t[s_ms.step].cluster, t[s_ms.step].ep,
                 d->short_addr);
    }
    if (err != EZB_ERR_NONE) {
        ms_fail(d, "send failed");
        return false;
    }
    alarm_timer_schedule(ms_timeout_cb, s_ms.seq, MS_STEP_TIMEOUT_MS);
    return true;
}

/* Start setting up the next mains-powered device if idle. Call while holding the Zigbee lock and s_lock. */
static void ms_kick_zb(void)
{
    int64_t now = esp_timer_get_time();
    while (!s_ms.busy) {
        zb_device_t *d = NULL;
        for (size_t i = 0; i < s_dev_count && !d; i++) {
            zb_device_t *x = &s_devs[i];
            if (x->interviewed && x->short_addr != NO_ADDR && zb_dev_is_mains(x) &&
                (x->ms_state == MS_IDLE || (x->ms_state == MS_FAIL && now - x->ms_us > MS_RETRY_US))) {
                d = x;
            }
        }
        if (!d) {
            return;
        }
        s_ms.busy   = true;
        s_ms.addr   = d->short_addr;
        s_ms.phase  = d->eps_done ? 1 : 0;
        s_ms.step   = 0;
        d->ms_state = MS_RUN;
        d->ms_us    = now;
        ms_step_zb(d);
    }
}

/* Get the device being set up if the callback matches the pending request */
static zb_device_t *ms_current(void *user_ctx)
{
    if (!s_ms.busy || (uint32_t)(uintptr_t)user_ctx != s_ms.seq) {
        return NULL;
    }
    zb_device_t *d = find_by_short(s_ms.addr);
    if (!d) {
        s_ms.busy = false;
    }
    return d;
}

static void ms_continue_zb(zb_device_t *d)
{
    if (!ms_step_zb(d)) {
        ms_kick_zb();
    }
}

static void active_ep_cb(const ezb_zdo_active_ep_req_result_t *result, void *user_ctx)
{
    lock();
    zb_device_t *d = ms_current(user_ctx);
    if (d) {
        const ezb_zdp_active_ep_rsp_field_t *rsp = result && result->error == EZB_ERR_NONE ? result->rsp : NULL;
        if (!rsp || rsp->status != 0) {
            ms_fail(d, "no answer to endpoint list");
            ms_kick_zb();
        } else {
            d->ep_count = 0;
            memset(d->eps, 0, sizeof(d->eps));
            for (uint8_t i = 0; i < rsp->active_ep_count && d->ep_count < ZB_EP_MAX; i++) {
                uint8_t ep = rsp->active_ep_list[i];
                if (ep == 0 || ep > 240) {
                    continue; /* 242 is Green Power, unused */
                }
                d->eps[d->ep_count++].ep = ep;
            }
            if (rsp->active_ep_count > ZB_EP_MAX) {
                ESP_LOGW(TAG, "Device 0x%04hx has %u endpoints, only %d remembered", d->short_addr, rsp->active_ep_count,
                         ZB_EP_MAX);
            }
            s_ms.step = 1;
            ms_continue_zb(d);
        }
    } else if (!s_ms.busy) {
        ms_kick_zb();
    }
    unlock();
}

static void simple_desc_cb(const ezb_zdo_simple_desc_req_result_t *result, void *user_ctx)
{
    lock();
    zb_device_t *d = ms_current(user_ctx);
    if (d) {
        const ezb_zdp_simple_desc_rsp_field_t *rsp = result && result->error == EZB_ERR_NONE ? result->rsp : NULL;
        if (!rsp || rsp->status != 0) {
            ms_fail(d, "no answer to endpoint clusters");
            ms_kick_zb();
        } else {
            zb_ep_t                    *e    = &d->eps[s_ms.step - 1];
            const ezb_af_simple_desc_t *desc = &rsp->desc;
            uint8_t n_in  = desc->app_input_cluster_count < ZB_EP_CL_MAX ? desc->app_input_cluster_count : ZB_EP_CL_MAX;
            uint8_t n_out = desc->app_output_cluster_count < ZB_EP_CL_MAX - n_in ? desc->app_output_cluster_count
                                                                                : ZB_EP_CL_MAX - n_in;
            /* Important clusters beyond the remembered range are still kept (replacing the last cluster) */
            e->n_in  = n_in;
            e->n_out = n_out;
            if (desc->app_cluster_list) {
                memcpy(e->cl, desc->app_cluster_list, n_in * sizeof(uint16_t));
                memcpy(e->cl + n_in, desc->app_cluster_list + desc->app_input_cluster_count, n_out * sizeof(uint16_t));
                uint8_t last = n_in;
                for (uint8_t j = n_in; j < desc->app_input_cluster_count && last > 0; j++) {
                    uint16_t c = desc->app_cluster_list[j];
                    if ((c == CL_ONOFF || c == CL_ELEC || c == CL_METER) && !zb_ep_has_in(e, c)) {
                        e->cl[--last] = c;
                    }
                }
            }
            ESP_LOGI(TAG, "Endpoint %u of 0x%04hx: %u input clusters, %u output clusters", e->ep, d->short_addr,
                     desc->app_input_cluster_count, desc->app_output_cluster_count);
            s_ms.step++;
            ms_continue_zb(d);
        }
    } else if (!s_ms.busy) {
        ms_kick_zb();
    }
    unlock();
}

static void ms_bind_cb(const ezb_zdp_bind_req_result_t *result, void *user_ctx)
{
    lock();
    zb_device_t *d = ms_current(user_ctx);
    if (d) {
        if (!result || result->error != EZB_ERR_NONE || !result->rsp) {
            ms_fail(d, "no answer to bind");
            ms_kick_zb();
        } else {
            bind_target_t t[ZB_EP_MAX + 2];
            int           n = bind_targets(d, t);
            if (s_ms.step < n) {
                ESP_LOGI(TAG, "Bind cluster 0x%04x endpoint %u of 0x%04hx: status 0x%02x", t[s_ms.step].cluster,
                         t[s_ms.step].ep, d->short_addr, result->rsp->status);
                /* Even if the device reports bind unsupported: still configure reporting and read initial values */
                configure_cluster_zb(d->short_addr, t[s_ms.step].ep, t[s_ms.step].cluster);
            }
            s_ms.step++;
            ms_continue_zb(d);
        }
    } else if (!s_ms.busy) {
        ms_kick_zb();
    }
    unlock();
}

/* Periodic (called in the tick, lock held): re-read long-silent mains-powered devices, count missed answers. */
static bool poll_mains_zb(void)
{
    int64_t now     = esp_timer_get_time();
    bool    changed = false;
    for (size_t i = 0; i < s_dev_count; i++) {
        zb_device_t *d = &s_devs[i];
        if (d->ms_state != MS_DONE || d->short_addr == NO_ADDR || !d->ep_count) {
            continue;
        }
        if (d->read_pending && now - d->read_sent_us > READ_WAIT_US) {
            d->read_pending = false;
            if (++d->miss >= OFFLINE_MISSES && !d->offline) {
                d->offline = true;
                changed    = true;
                ESP_LOGW(TAG, "Device 0x%04hx missed %d consecutive reads: offline", d->short_addr,
                         OFFLINE_MISSES);
            }
        }
        bool sent = false;
        if (!d->read_pending && (!d->last_seen_us || now - d->last_seen_us >= POLL_STALE_US)) {
            for (int k = 0; k < d->ep_count; k++) {
                if (zb_ep_has_in(&d->eps[k], CL_ONOFF)) {
                    send_read_zb(d->short_addr, d->eps[k].ep, CL_ONOFF, READ_ONOFF, 1);
                    sent = true;
                }
            }
        }
        /* Metering plug: re-read when on (or power not yet back to 0) and no new reading for a while */
        bool on = (d->onoff_on & d->onoff_known) != 0 || (d->has_power && d->power_raw != 0);
        if (on && !d->offline && (!d->meas_us || now - d->meas_us >= POLL_STALE_US)) {
            for (int k = 0; k < d->ep_count; k++) {
                if (zb_ep_has_in(&d->eps[k], CL_ELEC)) {
                    send_read_zb(d->short_addr, d->eps[k].ep, CL_ELEC, READ_ELEC, 3);
                    sent = true;
                    break;
                }
            }
            for (int k = 0; k < d->ep_count; k++) {
                if (zb_ep_has_in(&d->eps[k], CL_METER)) {
                    send_read_zb(d->short_addr, d->eps[k].ep, CL_METER, READ_METER, 1);
                    sent = true;
                    break;
                }
            }
        }
        if (sent && !d->read_pending) {
            d->read_pending = true;
            d->read_sent_us = now;
        }
    }
    return changed;
}

/* ---------- On/off commands ---------- */
static void emit_onoff_result(const uint8_t ieee[8], uint8_t ep, bool ok, const char *error)
{
    char ieee_str[24], json[200];
    sys_format_eui64(ieee, ieee_str, sizeof(ieee_str));
    snprintf(json, sizeof(json), "{\"type\":\"onoff_result\",\"ieee\":\"%s\",\"ep\":%u,\"ok\":%s,\"error\":\"%s\"}",
             ieee_str, ep, ok ? "true" : "false", error ? error : "");
    zb_gateway_emit(json);
}

static void cmd_timeout_cb(alarm_timer_arg_t seq)
{
    bool    found = false;
    uint8_t ieee[8], ep = 0;
    uint16_t addr = 0;
    lock();
    for (size_t i = 0; i < sizeof(s_cmds) / sizeof(s_cmds[0]); i++) {
        if (s_cmds[i].used && s_cmds[i].seq == seq) {
            found = true;
            memcpy(ieee, s_cmds[i].ieee, 8);
            ep             = s_cmds[i].ep;
            addr           = s_cmds[i].addr;
            s_cmds[i].used = false;
        }
    }
    unlock();
    if (found) {
        ESP_LOGW(TAG, "Device 0x%04hx endpoint %u did not answer the on/off command after %d ms", addr, ep, CMD_TIMEOUT_MS);
        emit_onoff_result(ieee, ep, false, "Device did not respond");
    }
}

/* The device answered the pending command for (addr, ep): remove it from the pending list. Returns the sent command, -1 if none. */
static int take_cmd(uint16_t addr, uint8_t ep, uint8_t ieee_out[8])
{
    for (size_t i = 0; i < sizeof(s_cmds) / sizeof(s_cmds[0]); i++) {
        if (s_cmds[i].used && s_cmds[i].addr == addr && s_cmds[i].ep == ep) {
            s_cmds[i].used = false;
            memcpy(ieee_out, s_cmds[i].ieee, 8);
            return s_cmds[i].cmd;
        }
    }
    return -1;
}

esp_err_t zb_devices_onoff(const uint8_t ieee[8], uint8_t ep, zb_onoff_cmd_t cmd)
{
    ESP_RETURN_ON_FALSE(cmd <= ZB_ONOFF_TOGGLE, ESP_ERR_INVALID_ARG, TAG, "Invalid command");
    ESP_RETURN_ON_FALSE(esp_zigbee_lock_acquire(pdMS_TO_TICKS(2000)), ESP_ERR_TIMEOUT, TAG, "Zigbee busy");
    esp_err_t ret  = ESP_OK;
    uint16_t  addr = NO_ADDR;
    lock();
    zb_device_t *d = find_by_ieee(ieee);
    int          i = d ? ep_index(d, ep) : -1;
    if (!d || d->short_addr == NO_ADDR) {
        ret = ESP_ERR_NOT_FOUND;
    } else if (i < 0 || !zb_ep_has_in(&d->eps[i], CL_ONOFF)) {
        ret = ESP_ERR_NOT_SUPPORTED;
    } else {
        addr                = d->short_addr;
        pending_cmd_t *slot = NULL;
        for (size_t k = 0; k < sizeof(s_cmds) / sizeof(s_cmds[0]) && !slot; k++) {
            if (s_cmds[k].used && s_cmds[k].addr == addr && s_cmds[k].ep == ep) {
                slot = &s_cmds[k]; /* the new command replaces an old unanswered one */
            }
        }
        for (size_t k = 0; k < sizeof(s_cmds) / sizeof(s_cmds[0]) && !slot; k++) {
            if (!s_cmds[k].used) {
                slot = &s_cmds[k];
            }
        }
        if (!slot) {
            ret = ESP_ERR_NO_MEM;
        } else {
            ezb_zcl_on_off_cmd_t c = {
                .cmd_ctrl =
                    {
                        .dst_addr.addr_mode    = EZB_ADDR_MODE_SHORT,
                        .dst_addr.u.short_addr = addr,
                        .dst_ep                = ep,
                        .src_ep                = ZB_GATEWAY_EP_ID,
                        .dis_default_rsp       = false, /* need the Default Response to know the device received it */
                    },
            };
            ezb_err_t err = cmd == ZB_ONOFF_ON    ? ezb_zcl_on_off_on_cmd_req(&c)
                            : cmd == ZB_ONOFF_OFF ? ezb_zcl_on_off_off_cmd_req(&c)
                                                  : ezb_zcl_on_off_toggle_cmd_req(&c);
            if (err != EZB_ERR_NONE) {
                slot->used = false;
                ret        = ESP_FAIL;
            } else {
                *slot = (pending_cmd_t){.used = true, .addr = addr, .ep = ep, .cmd = cmd, .seq = ++s_cmd_seq};
                memcpy(slot->ieee, ieee, 8);
                alarm_timer_schedule(cmd_timeout_cb, slot->seq, CMD_TIMEOUT_MS);
            }
        }
    }
    unlock();
    esp_zigbee_lock_release();
    static const char *names[] = {"off", "on", "toggle"};
    if (ret == ESP_OK) {
        ESP_LOGI(TAG, "Sent %s command to 0x%04hx endpoint %u", names[cmd], addr, ep);
    } else {
        ESP_LOGW(TAG, "Could not send %s command to endpoint %u: %s", names[cmd], ep, esp_err_to_name(ret));
    }
    return ret;
}

void zb_dev_meas(const zb_device_t *d, zb_meas_t *out)
{
    /* If the device does not report factors, use those of the TS011F plug. Source: zigbee-herdsman-converters,
     * src/devices/tuya.ts, model TS011F_plug_1 (configure: acCurrentDivisor 1000, seMetering divisor 100;
     * power W and voltage V are not divided). */
    double p_mul = d->p_mul ? d->p_mul : 1, p_div = d->p_div ? d->p_div : 1;
    double v_mul = d->v_mul ? d->v_mul : 1, v_div = d->v_div ? d->v_div : 1;
    double i_mul = d->i_mul ? d->i_mul : 1, i_div = d->i_div ? d->i_div : 1000;
    double e_mul = d->e_mul ? d->e_mul : 1, e_div = d->e_div ? d->e_div : 100;
    out->has_power   = d->has_power;
    out->has_voltage = d->has_voltage;
    out->has_current = d->has_current;
    out->has_energy  = d->has_energy;
    out->power_w     = d->power_raw * p_mul / p_div;
    out->voltage_v   = d->voltage_raw * v_mul / v_div;
    out->current_a   = d->current_raw * i_mul / i_div;
    out->energy_kwh  = (double)d->energy_raw * e_mul / e_div;
}

/* Value length for a ZCL data type, -1 if unknown (stop decoding) */
static int zcl_value_len(uint8_t type, const uint8_t *p, size_t left)
{
    if ((type >= 0x08 && type <= 0x0f) || (type >= 0x18 && type <= 0x1f) || (type >= 0x20 && type <= 0x2f)) {
        return (type & 0x07) + 1;
    }
    switch (type) {
    case 0x10: case 0x30: return 1;
    case 0x31: case 0x38: case 0xe8: case 0xe9: return 2;
    case 0x39: case 0xe0: case 0xe1: case 0xe2: case 0xea: return 4;
    case 0x3a: case 0xf0: return 8;
    case 0xf1: return 16;
    case 0x41: case 0x42: return left >= 1 ? 1 + (p[0] == 0xff ? 0 : p[0]) : -1;
    case 0x43: case 0x44: return left >= 2 ? 2 + ((p[0] | p[1] << 8) == 0xffff ? 0 : (p[0] | p[1] << 8)) : -1;
    default: return -1;
    }
}

/* Little-endian unsigned integer of len bytes (max 8) */
static uint64_t le_uint(const uint8_t *v, int len)
{
    uint64_t x = 0;
    for (int i = len - 1; i >= 0; i--) {
        x = (x << 8) | v[i];
    }
    return x;
}

/* On/Off state and electrical measurements. Returns true if the value is understood. */
static bool apply_mains_value(zb_device_t *d, uint8_t src_ep, uint16_t cluster, uint16_t attr, const uint8_t *v, int len)
{
    if (cluster == CL_ONOFF) {
        int i = ep_index(d, src_ep);
        if (attr != 0x0000 || len != 1 || i < 0) return false;
        uint8_t bit = 1u << i;
        d->onoff_known |= bit;
        d->onoff_on = v[0] ? (d->onoff_on | bit) : (d->onoff_on & ~bit);
        return true;
    }
    if (cluster == CL_ELEC && len == 2) {
        uint16_t x = (uint16_t)le_uint(v, 2);
        switch (attr) {
        case 0x050B: if (x == 0x8000) return false; d->power_raw = (int16_t)x; d->has_power = true; break;
        case 0x0505: if (x == 0xffff) return false; d->voltage_raw = x; d->has_voltage = true; break;
        case 0x0508: if (x == 0xffff) return false; d->current_raw = x; d->has_current = true; break;
        case 0x0600: if (x) d->v_mul = x; return true;
        case 0x0601: if (x) d->v_div = x; return true;
        case 0x0602: if (x) d->i_mul = x; return true;
        case 0x0603: if (x) d->i_div = x; return true;
        case 0x0604: if (x) d->p_mul = x; return true;
        case 0x0605: if (x) d->p_div = x; return true;
        default: return false;
        }
        d->meas_us = esp_timer_get_time();
        return true;
    }
    if (cluster == CL_METER) {
        if (attr == 0x0000 && len == 6) {
            d->energy_raw = le_uint(v, 6);
            d->has_energy = true;
            d->meas_us    = esp_timer_get_time();
            return true;
        }
        if ((attr == 0x0301 || attr == 0x0302) && len == 3) {
            uint32_t x = (uint32_t)le_uint(v, 3);
            if (x) *(attr == 0x0301 ? &d->e_mul : &d->e_div) = x;
            return true;
        }
    }
    return false;
}

/* Store a received value in the device. Returns true if it is a reading we understand. */
static bool apply_value(zb_device_t *d, uint8_t src_ep, uint16_t cluster, uint16_t attr, const uint8_t *v, int len)
{
    if (cluster == CL_ONOFF || cluster == CL_ELEC || cluster == CL_METER) {
        return apply_mains_value(d, src_ep, cluster, attr, v, len);
    }
    if (cluster == CL_TEMP && attr == 0x0000 && len == 2) {
        int16_t t = (int16_t)(v[0] | v[1] << 8);
        if (t == (int16_t)0x8000) return false;
        d->temp_c100 = t;
        d->has_temp  = true;
    } else if (cluster == CL_HUMIDITY && attr == 0x0000 && len == 2) {
        uint16_t h = v[0] | v[1] << 8;
        if (h == 0xffff) return false;
        d->hum_c100 = h;
        d->has_hum  = true;
    } else if (cluster == CL_POWER && attr == 0x0021 && len == 1) {
        if (v[0] == 0xff) return false;
        d->batt_pct2    = v[0];
        d->has_batt_pct = true;
    } else if (cluster == CL_POWER && attr == 0x0020 && len == 1) {
        if (v[0] == 0 || v[0] == 0xff) return false;
        d->batt_mv100  = v[0];
        d->has_batt_mv = true;
    } else {
        return false;
    }
    d->sensor_us = esp_timer_get_time();
    return true;
}

/* Decode Report Attributes (0x0A) and Read Attributes Response (0x01) */
static bool parse_attrs(zb_device_t *d, const ezb_zcl_raw_frame_t *f)
{
    const ezb_zcl_cmd_hdr_t *h = f->header;
    if ((h->fc & 0x03) != 0 || (h->fc & 0x04)) {
        return false; /* cluster-specific or manufacturer-specific command */
    }
    bool is_report = h->cmd_id == 0x0A, is_read_rsp = h->cmd_id == 0x01;
    if (!is_report && !is_read_rsp) {
        return false;
    }
    const uint8_t *p = f->payload;
    size_t         left = f->payload_length;
    bool           any  = false;
    while (left >= 3) {
        uint16_t attr = p[0] | p[1] << 8;
        p += 2, left -= 2;
        if (is_read_rsp) {
            uint8_t status = *p++;
            left--;
            if (status != 0) continue;
            if (left < 1) break;
        }
        uint8_t type = *p++;
        left--;
        int len = zcl_value_len(type, p, left);
        if (len < 0 || (size_t)len > left) break;
        any |= apply_value(d, h->src_ep, h->cluster_id, attr, p, len);
        p += len, left -= len;
    }
    return any;
}

static void log_frame(const ezb_zcl_raw_frame_t *f)
{
    zb_frame_t *o = &s_frames[s_frame_pos];
    s_frame_pos   = (s_frame_pos + 1) % ZB_FRAME_LOG;
    if (s_frame_count < ZB_FRAME_LOG) s_frame_count++;
    o->us      = esp_timer_get_time();
    o->src     = f->header->src_addr.u.short_addr;
    o->src_ep  = f->header->src_ep;
    o->cluster = f->header->cluster_id;
    o->cmd     = f->header->cmd_id;
    o->fc      = f->header->fc;
    o->rssi    = f->header->rssi;
    o->lqi     = f->header->lqi;
    o->len     = f->payload_length;
    memset(o->data, 0, sizeof(o->data));
    memcpy(o->data, f->payload, f->payload_length < ZB_FRAME_BYTES ? f->payload_length : ZB_FRAME_BYTES);
}

size_t zb_devices_get_frames(zb_frame_t *out, size_t max)
{
    lock();
    size_t n = s_frame_count < max ? s_frame_count : max;
    for (size_t i = 0; i < n; i++) {
        out[i] = s_frames[(s_frame_pos + ZB_FRAME_LOG - 1 - i) % ZB_FRAME_LOG];
    }
    unlock();
    return n;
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
        setup_next_zb(d); /* it just answered, so it is awake */
        ms_kick_zb();     /* mains-powered device: query endpoints, bind, read state */
    }
    unlock();
    ESP_LOGI(TAG, "Device 0x%04hx: manufacturer \"%s\", model \"%s\", power 0x%02x", src, manuf, model, power);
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

/* LQI measured by the gateway itself: the ESP32-C6 uses a very low scale (≈ RSSI + 97, only ~30 even side by side) so
 * it cannot be compared with the LQI Tuya routers report (~110–150 side by side). Map it onto the same 0–255 scale
 * from RSSI: -100 dBm (sensitivity limit) is 0, -50 dBm and above is 255. UI thresholds: >= 120 (≈ -76 dBm) strong,
 * >= 60 (≈ -88 dBm) medium. */
static uint8_t gw_lqi(int8_t rssi, uint8_t raw_lqi)
{
    int r = (rssi < 0 && rssi > -128) ? rssi : (int)raw_lqi - 97;
    int v = (r + 100) * 255 / 50;
    return v < 0 ? 0 : v > 255 ? 255 : (uint8_t)v;
}

/* Find a device in the gateway's own neighbor table (direct connection, has RSSI). */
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

/* Every received ZCL frame: update "last seen", signal if directly connected, interview if not done yet. */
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
    log_frame(f);
    bool    due = false, values = false;
    int     result_cmd = -1; /* on/off command that just got an answer */
    bool    result_ok  = false;
    char    result_err[48] = "";
    uint8_t result_ieee[8];
    uint8_t ep = f->header->src_ep;
    if (d) {
        values          = parse_attrs(d, f);
        d->last_seen_us = esp_timer_get_time();
        d->miss         = 0;
        d->read_pending = false;
        if (d->offline) {
            d->offline = false;
            values     = true;
            ESP_LOGI(TAG, "Device 0x%04hx is responding again", src);
        }
        bool general = (f->header->fc & 0x07) == 0;
        if (general && f->header->cmd_id == 0x07 && f->payload_length >= 1) {
            /* Configure Reporting Response: some Tuya models reject it but still report on their own after binding */
            if (f->payload[0] == 0) {
                ESP_LOGI(TAG, "0x%04hx/%u accepted reporting config for cluster 0x%04x", src, ep, f->header->cluster_id);
            } else {
                ESP_LOGI(TAG, "0x%04hx/%u rejected reporting config for cluster 0x%04x (code 0x%02x), still waiting for its own reports", src, ep,
                         f->header->cluster_id, f->payload[0]);
            }
        }
        if (f->header->cluster_id == CL_ONOFF && general) {
            if (f->header->cmd_id == 0x0B && f->payload_length >= 2 && f->payload[0] <= 0x02) {
                /* Default Response for Off(0)/On(1)/Toggle(2) commands */
                result_cmd = take_cmd(src, ep, result_ieee);
                int i      = ep_index(d, ep);
                if (result_cmd >= 0 && f->payload[1] == 0) {
                    result_ok = true;
                    if (i >= 0) {
                        uint8_t bit = 1u << i;
                        if (result_cmd == ZB_ONOFF_TOGGLE) {
                            if (d->onoff_known & bit) d->onoff_on ^= bit;
                            else send_read_zb(src, ep, CL_ONOFF, READ_ONOFF, 1);
                        } else {
                            d->onoff_known |= bit;
                            d->onoff_on = result_cmd == ZB_ONOFF_ON ? (d->onoff_on | bit) : (d->onoff_on & ~bit);
                        }
                        values = true;
                    }
                } else if (result_cmd >= 0) {
                    snprintf(result_err, sizeof(result_err), "Device rejected the command (code 0x%02x)", f->payload[1]);
                }
            } else if (values) {
                /* The device reports the new state instead of a Default Response */
                result_cmd = take_cmd(src, ep, result_ieee);
                result_ok  = result_cmd >= 0;
            }
        }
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
        } else {
            setup_next_zb(d);
        }
    }
    unlock();
    if (changed) {
        schedule_save();
    }
    if (result_cmd >= 0) {
        emit_onoff_result(result_ieee, ep, result_ok, result_err);
    }
    if (added || values) {
        emit_simple("devices");
    }
    return false; /* let the stack continue processing as usual */
}

/* ---------- Signal map ---------- */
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

/* LQI of the link between a and b: the weaker direction if both directions were measured. */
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

/* Scan finished: compute the signal of each device not directly connected to the gateway (via the parent / best router). */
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
            /* Router: best link to another router or the gateway */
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
    ESP_LOGI(TAG, "Map scan done: %u devices, %u links, %u/%u routers did not respond", (unsigned)devs,
             (unsigned)links, s_map.routers_failed, s_map.routers_total);
    emit_simple("map");

    /* Mains-powered devices not yet interviewed: query them now */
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
    ESP_LOGW(TAG, "Router 0x%04hx did not answer the neighbor table request", s_queue[s_queue_pos]);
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
        return; /* already timed out, drop */
    }
    s_req_seq++;
    uint16_t router = s_queue[s_queue_pos];
    const ezb_zdp_nwk_mgmt_lqi_rsp_field_t *rsp = result ? result->rsp : NULL;
    if (!rsp || result->error != EZB_ERR_NONE || rsp->status != 0) {
        ESP_LOGW(TAG, "Router 0x%04hx returned an error for the neighbor table", router);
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
            continue; /* neighbor belongs to another network */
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
        send_lqi_req_zb(router, next); /* more pages remain */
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
        ESP_LOGW(TAG, "Failed to send Mgmt_Lqi_req to 0x%04hx", dst);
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
    /* The gateway's own neighbors: measured directly, RSSI included */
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
            /* In the gateway's neighbor table = directly connected to the gateway (child or adjacent router) */
            d->parent = 0x0000;
        }
        if (nb.device_type == EZB_NWK_DEVICE_TYPE_ROUTER) {
            enqueue_router(nb.short_addr);
        }
    }
    /* Also ask known routers that are not in the gateway's neighbor table */
    for (size_t i = 0; i < s_dev_count; i++) {
        if (s_devs[i].type == ZB_DEV_TYPE_ROUTER && s_devs[i].short_addr != NO_ADDR) {
            enqueue_router(s_devs[i].short_addr);
        }
    }
    unlock();
    ESP_LOGI(TAG, "Starting signal map scan (%u routers to ask)", (unsigned)s_queue_len);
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

/* Periodic: retry interviewing mains-powered devices not yet interviewed, finish setting up mains-powered devices,
 * re-read switches / plugs silent for over 60 seconds */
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
    ms_kick_zb();
    bool offline_changed = poll_mains_zb();
    unlock();
    esp_zigbee_lock_release();
    if (offline_changed) {
        emit_simple("devices");
    }
    alarm_timer_schedule(tick_cb, 0, TICK_MS);
}

/* ---------- API ---------- */
esp_err_t zb_devices_init(void)
{
    s_lock = xSemaphoreCreateMutex();
    ESP_RETURN_ON_FALSE(s_lock, ESP_ERR_NO_MEM, TAG, "Could not create mutex");
    const esp_timer_create_args_t t = {.callback = save_timer_cb, .name = "zbdev_save"};
    ESP_RETURN_ON_ERROR(esp_timer_create(&t, &s_save_timer), TAG, "Failed to create timer");
    load();
    ESP_LOGI(TAG, "%u devices remembered", (unsigned)s_dev_count);
    return ESP_OK;
}

/* Once the network is up: set up switches / plugs again so the web has their state right away (no waiting for the first tick) */
static void ms_first_cb(alarm_timer_arg_t arg)
{
    esp_zigbee_lock_acquire(portMAX_DELAY);
    lock();
    ms_kick_zb();
    unlock();
    esp_zigbee_lock_release();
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
    alarm_timer_schedule(ms_first_cb, 0, 5000);
}

static void announce_interview_cb(alarm_timer_arg_t short_addr)
{
    esp_zigbee_lock_acquire(portMAX_DELAY);
    lock();
    zb_device_t *d = find_by_short((uint16_t)short_addr);
    if (d && interview_due(d)) {
        send_interview_zb(d);
    } else if (d) {
        setup_next_zb(d);
        ms_kick_zb();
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
        d->setup_step        = 0; /* rejoined (usually after a reset): the device's bind table is gone, redo it */
        d->setup_sent_us     = 0;
        d->eps_done          = false; /* firmware may have changed / may be another device: query endpoints again */
        d->ep_count          = 0;
        d->ms_state          = MS_IDLE;
        d->onoff_known       = 0;
        d->offline           = false;
        d->miss              = 0;
        d->read_pending      = false;
        if (s_ms.busy && s_ms.addr == short_addr) {
            s_ms.busy = false; /* drop the unfinished setup, start over */
        }
    }
    unlock();
    if (!d) {
        ESP_LOGW(TAG, "Device list is full (%d)", ZB_DEV_MAX);
        return;
    }
    if (changed) {
        schedule_save();
    }
    emit_simple("devices");
    /* Wait for the device to finish joining (receive the key, get an address) before querying */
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
                        "Name too long");
    lock();
    zb_device_t *d = find_by_ieee(ieee);
    if (d) {
        strlcpy(d->name, name, sizeof(d->name));
    }
    unlock();
    ESP_RETURN_ON_FALSE(d, ESP_ERR_NOT_FOUND, TAG, "Device not found");
    schedule_save();
    emit_simple("devices");
    return ESP_OK;
}

esp_err_t zb_devices_scan_map(void)
{
    ESP_RETURN_ON_FALSE(esp_zigbee_lock_acquire(pdMS_TO_TICKS(2000)), ESP_ERR_TIMEOUT, TAG, "Zigbee busy");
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
