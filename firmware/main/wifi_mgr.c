/*
 * Quản lý WiFi:
 *  - WiFi và Zigbee dùng chung radio. Theo bảng coexistence của ESP-IDF, khi Zigbee chạy vai trò
 *    Coordinator/Router thì SoftAP chỉ phát được beacon, điện thoại KHÔNG vào được. Vì vậy chia 2 chế độ:
 *  - Chế độ cài đặt (chưa có WiFi nhà, hoặc mất WiFi nhà quá 5 phút): phát WiFi cài đặt "ZGW-xxxx"
 *    (mạng mở, 192.168.4.1), Zigbee chưa bật. Vào được WiFi nhà thì 2 phút sau tắt WiFi cài đặt
 *    rồi mới bật Zigbee (xem wifi_mgr_wait_setup_done).
 *  - Chế độ thường: chỉ nối WiFi nhà (STA), mất mạng thì tự thử lại. Quá 5 phút không vào được thì
 *    khởi động lại vào chế độ cài đặt (Zigbee không tắt được giữa chừng nên phải khởi động lại).
 *  - Bật coexistence và chế độ tiết kiệm MIN_MODEM theo khuyến nghị của Espressif.
 */

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "esp_check.h"
#include "esp_coexist.h"
#include "esp_event.h"
#include "esp_log.h"
#include "esp_mac.h"
#include "esp_attr.h"
#include "esp_system.h"
#include "esp_netif.h"
#include "esp_timer.h"
#include "esp_wifi.h"
#include "freertos/FreeRTOS.h"
#include "freertos/semphr.h"
#include "freertos/task.h"
#include "freertos/event_groups.h"
#include "mdns.h"
#include "nvs.h"

#include "captive_dns.h"
#include "wifi_mgr.h"

static const char *TAG = "WIFI";

#define NVS_NS                "wifi"
#define SETUP_AFTER_US        (5LL * 60 * 1000000) /* mất WiFi nhà bao lâu thì về chế độ cài đặt */
#define AP_OFF_AFTER_US       (120LL * 1000000)
#define FAILS_BEFORE_FAILED   3

static SemaphoreHandle_t    s_lock;
static wifi_mgr_status_t    s_st;
static char                 s_pass[65];
static esp_netif_t         *s_sta_netif;
static esp_netif_t         *s_ap_netif;
static esp_timer_handle_t   s_retry_timer;
static esp_timer_handle_t   s_fallback_timer;
static esp_timer_handle_t   s_ap_off_timer;
static int                  s_fail_count;
static bool                 s_scanning;
static wifi_mgr_change_cb_t s_change_cb;
static bool                 s_setup_mode;
static EventGroupHandle_t   s_events;
#define EV_SETUP_DONE BIT0
#define EV_GOT_IP     BIT1

/* Giữ qua lần khởi động lại mềm (esp_restart), mất khi rút điện */
#define SETUP_MAGIC 0x5e7a9b01u
static RTC_NOINIT_ATTR uint32_t s_boot_setup_magic;

static void lock(void) { xSemaphoreTake(s_lock, portMAX_DELAY); }
static void unlock(void) { xSemaphoreGive(s_lock); }
static void notify(void)
{
    if (s_change_cb) {
        s_change_cb();
    }
}

const char *wifi_mgr_state_str(wifi_mgr_state_t s)
{
    switch (s) {
    case WIFI_MGR_CONNECTING: return "connecting";
    case WIFI_MGR_CONNECTED: return "connected";
    case WIFI_MGR_FAILED: return "failed";
    default: return "not_configured";
    }
}

static const char *reason_str(uint8_t reason)
{
    switch (reason) {
    case WIFI_REASON_AUTH_FAIL:
    case WIFI_REASON_MIC_FAILURE: return "Sai mật khẩu WiFi";
    case WIFI_REASON_4WAY_HANDSHAKE_TIMEOUT:
    case WIFI_REASON_HANDSHAKE_TIMEOUT: return "Router không xác nhận mật khẩu (sai mật khẩu hoặc router bận)";
    case WIFI_REASON_NO_AP_FOUND:
    case WIFI_REASON_NO_AP_FOUND_W_COMPATIBLE_SECURITY:
    case WIFI_REASON_NO_AP_FOUND_IN_AUTHMODE_THRESHOLD:
    case WIFI_REASON_NO_AP_FOUND_IN_RSSI_THRESHOLD: return "Không thấy mạng này (gateway chỉ dùng được WiFi 2,4 GHz)";
    case WIFI_REASON_ASSOC_FAIL:
    case WIFI_REASON_CONNECTION_FAIL: return "Router từ chối kết nối";
    case WIFI_REASON_BEACON_TIMEOUT: return "Mất tín hiệu router";
    default: return "Mất kết nối";
    }
}

/* ---------- NVS ---------- */
static void load_credentials(void)
{
    nvs_handle_t h;
    if (nvs_open(NVS_NS, NVS_READONLY, &h) != ESP_OK) {
        return;
    }
    size_t len = sizeof(s_st.ssid);
    if (nvs_get_str(h, "ssid", s_st.ssid, &len) != ESP_OK) {
        s_st.ssid[0] = 0;
    }
    len = sizeof(s_pass);
    if (nvs_get_str(h, "pass", s_pass, &len) != ESP_OK) {
        s_pass[0] = 0;
    }
    nvs_close(h);
}

static esp_err_t save_credentials(const char *ssid, const char *pass)
{
    nvs_handle_t h;
    ESP_RETURN_ON_ERROR(nvs_open(NVS_NS, NVS_READWRITE, &h), TAG, "Mở NVS lỗi");
    esp_err_t err = ssid ? nvs_set_str(h, "ssid", ssid) : nvs_erase_key(h, "ssid");
    if (err == ESP_OK || err == ESP_ERR_NVS_NOT_FOUND) {
        err = pass ? nvs_set_str(h, "pass", pass) : nvs_erase_key(h, "pass");
    }
    if (err == ESP_ERR_NVS_NOT_FOUND) {
        err = ESP_OK;
    }
    if (err == ESP_OK) {
        err = nvs_commit(h);
    }
    nvs_close(h);
    return err;
}

/* ---------- WiFi cài đặt (AP) ---------- */
static void ap_start(void)
{
    if (s_st.ap_active) {
        return;
    }
    wifi_config_t ap = {0};
    strlcpy((char *)ap.ap.ssid, s_st.ap_ssid, sizeof(ap.ap.ssid));
    ap.ap.ssid_len       = strlen(s_st.ap_ssid);
    ap.ap.channel        = 1;
    ap.ap.max_connection = 4;
    ap.ap.authmode       = WIFI_AUTH_OPEN;
    ESP_ERROR_CHECK(esp_wifi_set_mode(WIFI_MODE_APSTA));
    ESP_ERROR_CHECK(esp_wifi_set_config(WIFI_IF_AP, &ap));
    captive_dns_start();
    lock();
    s_st.ap_active = true;
    unlock();
    ESP_LOGI(TAG, "Bật WiFi cài đặt \"%s\" (mở trình duyệt vào http://%s)", s_st.ap_ssid, s_st.ap_ip);
    notify();
}

static void ap_stop(void)
{
    if (!s_st.ap_active) {
        return;
    }
    captive_dns_stop();
    ESP_ERROR_CHECK(esp_wifi_set_mode(WIFI_MODE_STA));
    lock();
    s_st.ap_active = false;
    unlock();
    ESP_LOGI(TAG, "Tắt WiFi cài đặt");
    notify();
}

static void reboot_to_setup(void)
{
    s_boot_setup_magic = SETUP_MAGIC;
    esp_restart();
}

/* Đã vào WiFi nhà được 2 phút: tắt WiFi cài đặt, rời chế độ cài đặt để bật Zigbee */
static void ap_off_timer_cb(void *arg)
{
    if (s_st.state == WIFI_MGR_CONNECTED) {
        ap_stop();
        if (s_setup_mode) {
            s_setup_mode = false;
            ESP_LOGI(TAG, "Xong chế độ cài đặt");
            xEventGroupSetBits(s_events, EV_SETUP_DONE);
        }
    }
}

static void fallback_timer_cb(void *arg)
{
    if (!s_setup_mode && s_st.state != WIFI_MGR_CONNECTED) {
        ESP_LOGW(TAG, "5 phút chưa vào được WiFi nhà, khởi động lại vào chế độ cài đặt");
        reboot_to_setup();
    }
}

/* ---------- Kết nối WiFi nhà (STA) ---------- */
/* Chuyển điểm phát: WiFi mesh có nhiều điểm phát cùng tên. Mạch bị reset đột ngột thì router còn giữ kết nối cũ,
 * lần bắt tay đầu hay hỏng (lỗi 204) và driver nhảy sang điểm phát kế tiếp, có khi ở rất xa, rồi bám luôn ở đó.
 * Định kỳ: sóng yếu mà có điểm phát cùng tên mạnh hơn hẳn thì chuyển sang (khoá BSSID vài lần thử). */
#define ROAM_CHECK_MS     (3 * 60 * 1000)
#define ROAM_WEAK_DBM     (-67)
#define ROAM_GAIN_DB      10
#define ROAM_LOCK_TRIES   3
static uint8_t s_roam_bssid[6];
static int     s_roam_tries; /* > 0: đang khoá vào s_roam_bssid, còn bấy nhiêu lần thử */
static void    roam_task(void *arg);

static void sta_connect(void)
{
    if (!s_st.ssid[0] || s_scanning) {
        return;
    }
    wifi_config_t sta = {0};
    strlcpy((char *)sta.sta.ssid, s_st.ssid, sizeof(sta.sta.ssid));
    strlcpy((char *)sta.sta.password, s_pass, sizeof(sta.sta.password));
    sta.sta.threshold.authmode = s_pass[0] ? WIFI_AUTH_WPA_PSK : WIFI_AUTH_OPEN;
    sta.sta.pmf_cfg.capable    = true;
    sta.sta.scan_method        = WIFI_ALL_CHANNEL_SCAN;
    sta.sta.sort_method        = WIFI_CONNECT_AP_BY_SIGNAL;
    if (s_roam_tries > 0) {
        s_roam_tries--;
        sta.sta.bssid_set = true;
        memcpy(sta.sta.bssid, s_roam_bssid, 6);
    }
    esp_wifi_set_config(WIFI_IF_STA, &sta);
    esp_wifi_connect();
}

static void retry_timer_cb(void *arg) { sta_connect(); }

static void on_wifi_event(void *arg, esp_event_base_t base, int32_t id, void *data)
{
    if (base == WIFI_EVENT && id == WIFI_EVENT_STA_START) {
        sta_connect();
    } else if (base == WIFI_EVENT && id == WIFI_EVENT_STA_DISCONNECTED) {
        const wifi_event_sta_disconnected_t *d = data;
        bool was_connected = s_st.state == WIFI_MGR_CONNECTED;
        if (!s_st.ssid[0]) {
            return; /* đã quên mạng */
        }
        s_fail_count++;
        lock();
        s_st.ip[0] = 0;
        strlcpy(s_st.error, reason_str(d->reason), sizeof(s_st.error));
        s_st.state = s_fail_count >= FAILS_BEFORE_FAILED ? WIFI_MGR_FAILED : WIFI_MGR_CONNECTING;
        unlock();
        ESP_LOGW(TAG, "Mất kết nối \"%s\" (lý do %d: %s), lần %d", s_st.ssid, d->reason, s_st.error, s_fail_count);
        if (was_connected) {
            /* Vừa rớt mạng: 5 phút chưa có lại thì về chế độ cài đặt */
            esp_timer_stop(s_fallback_timer);
            esp_timer_start_once(s_fallback_timer, SETUP_AFTER_US);
            esp_timer_stop(s_ap_off_timer);
        }
        /* Thử lại: nhanh lúc đầu, sau đó thưa dần để không làm phiền điện thoại đang nối WiFi cài đặt */
        uint64_t delay_ms = s_fail_count < 3 ? 2000 : (s_fail_count < 10 ? 10000 : 30000);
        esp_timer_stop(s_retry_timer);
        esp_timer_start_once(s_retry_timer, delay_ms * 1000);
        notify();
    } else if (base == IP_EVENT && id == IP_EVENT_STA_GOT_IP) {
        const ip_event_got_ip_t *e = data;
        wifi_ap_record_t         ap;
        lock();
        snprintf(s_st.ip, sizeof(s_st.ip), IPSTR, IP2STR(&e->ip_info.ip));
        s_st.state        = WIFI_MGR_CONNECTED;
        s_st.connected_us = esp_timer_get_time();
        s_st.error[0] = 0;
        bool have_ap = esp_wifi_sta_get_ap_info(&ap) == ESP_OK;
        if (have_ap) {
            s_st.rssi = ap.rssi;
        }
        unlock();
        s_fail_count = 0;
        esp_timer_stop(s_fallback_timer);
        xEventGroupSetBits(s_events, EV_GOT_IP);
        ESP_LOGI(TAG, "Đã vào WiFi \"%s\", IP %s, mở http://%s.local", s_st.ssid, s_st.ip, WIFI_MGR_HOSTNAME);
        if (have_ap) {
            ESP_LOGI(TAG, "Điểm phát " MACSTR ", kênh %d, sóng %d dBm", MAC2STR(ap.bssid), ap.primary, ap.rssi);
        }
        s_roam_tries = 0; /* đã vào: lần mất mạng sau lại cho chọn điểm phát tự do */
        if (s_st.ap_active) {
            esp_timer_stop(s_ap_off_timer);
            esp_timer_start_once(s_ap_off_timer, AP_OFF_AFTER_US);
        }
        notify();
    }
}

/* ---------- API ---------- */
esp_err_t wifi_mgr_start(void)
{
    s_lock   = xSemaphoreCreateMutex();
    s_events = xEventGroupCreate();
    ESP_RETURN_ON_FALSE(s_lock && s_events, ESP_ERR_NO_MEM, TAG, "Không tạo được mutex");

    ESP_ERROR_CHECK(esp_netif_init());
    ESP_ERROR_CHECK(esp_event_loop_create_default());
    s_sta_netif = esp_netif_create_default_wifi_sta();
    s_ap_netif  = esp_netif_create_default_wifi_ap();
    esp_netif_set_hostname(s_sta_netif, WIFI_MGR_HOSTNAME);

    wifi_init_config_t cfg = WIFI_INIT_CONFIG_DEFAULT();
    ESP_ERROR_CHECK(esp_wifi_init(&cfg));
    ESP_ERROR_CHECK(esp_wifi_set_storage(WIFI_STORAGE_RAM));
    ESP_ERROR_CHECK(esp_event_handler_register(WIFI_EVENT, ESP_EVENT_ANY_ID, on_wifi_event, NULL));
    ESP_ERROR_CHECK(esp_event_handler_register(IP_EVENT, IP_EVENT_STA_GOT_IP, on_wifi_event, NULL));

    const esp_timer_create_args_t t1 = {.callback = retry_timer_cb, .name = "wifi_retry"};
    const esp_timer_create_args_t t2 = {.callback = fallback_timer_cb, .name = "wifi_fallback"};
    const esp_timer_create_args_t t3 = {.callback = ap_off_timer_cb, .name = "wifi_ap_off"};
    ESP_ERROR_CHECK(esp_timer_create(&t1, &s_retry_timer));
    ESP_ERROR_CHECK(esp_timer_create(&t2, &s_fallback_timer));
    ESP_ERROR_CHECK(esp_timer_create(&t3, &s_ap_off_timer));

    uint8_t mac[6];
    esp_read_mac(mac, ESP_MAC_WIFI_SOFTAP);
    snprintf(s_st.ap_ssid, sizeof(s_st.ap_ssid), "ZGW-%02X%02X", mac[4], mac[5]);
    strlcpy(s_st.ap_ip, "192.168.4.1", sizeof(s_st.ap_ip));

    load_credentials();
    s_st.state   = s_st.ssid[0] ? WIFI_MGR_CONNECTING : WIFI_MGR_NOT_CONFIGURED;
    s_setup_mode = !s_st.ssid[0] || s_boot_setup_magic == SETUP_MAGIC;
    s_boot_setup_magic = 0;
    if (!s_setup_mode) {
        xEventGroupSetBits(s_events, EV_SETUP_DONE);
    }

    ESP_ERROR_CHECK(esp_wifi_set_mode(WIFI_MODE_STA));
    ESP_ERROR_CHECK(esp_wifi_start());
    xTaskCreate(roam_task, "wifi_roam", 3072, NULL, 3, NULL);
#if CONFIG_ESP_COEX_SW_COEXIST_ENABLE
    esp_coex_wifi_i154_enable();
    ESP_ERROR_CHECK(esp_wifi_set_ps(WIFI_PS_MIN_MODEM));
#endif

    if (s_st.ssid[0]) {
        ESP_LOGI(TAG, "Kết nối WiFi nhà \"%s\"", s_st.ssid);
    } else {
        ESP_LOGI(TAG, "Chưa cài WiFi nhà");
    }
    if (s_setup_mode) {
        ESP_LOGI(TAG, "Chế độ cài đặt: Zigbee tạm tắt tới khi vào được WiFi nhà");
        ap_start();
    } else {
        esp_timer_start_once(s_fallback_timer, SETUP_AFTER_US);
    }

    /* mDNS: mở http://zgw.local trong mạng nhà */
    if (mdns_init() == ESP_OK) {
        mdns_hostname_set(WIFI_MGR_HOSTNAME);
        mdns_instance_name_set("Zigbee Gateway");
        mdns_service_add(NULL, "_http", "_tcp", 80, NULL, 0);
    } else {
        ESP_LOGW(TAG, "Khởi động mDNS lỗi");
    }
    return ESP_OK;
}

void wifi_mgr_get_status(wifi_mgr_status_t *out)
{
    wifi_ap_record_t ap;
    if (s_st.state == WIFI_MGR_CONNECTED && esp_wifi_sta_get_ap_info(&ap) == ESP_OK) {
        lock();
        s_st.rssi    = ap.rssi;
        s_st.channel = ap.primary;
        memcpy(s_st.bssid, ap.bssid, 6);
        unlock();
    }
    lock();
    *out = s_st;
    unlock();
}

esp_err_t wifi_mgr_set_credentials(const char *ssid, const char *password)
{
    ESP_RETURN_ON_FALSE(ssid && ssid[0] && strlen(ssid) <= 32, ESP_ERR_INVALID_ARG, TAG, "Tên mạng không hợp lệ");
    ESP_RETURN_ON_FALSE(!password || strlen(password) <= 64, ESP_ERR_INVALID_ARG, TAG, "Mật khẩu quá dài");
    ESP_RETURN_ON_ERROR(save_credentials(ssid, password ? password : ""), TAG, "Lưu WiFi lỗi");

    lock();
    strlcpy(s_st.ssid, ssid, sizeof(s_st.ssid));
    strlcpy(s_pass, password ? password : "", sizeof(s_pass));
    s_st.state    = WIFI_MGR_CONNECTING;
    s_st.ip[0]    = 0;
    s_st.error[0] = 0;
    unlock();
    s_fail_count = 0;
    ESP_LOGI(TAG, "Đổi sang WiFi \"%s\"", ssid);
    notify();

    esp_timer_stop(s_retry_timer);
    esp_timer_stop(s_ap_off_timer);
    esp_wifi_disconnect(); /* sự kiện DISCONNECTED sẽ hẹn thử lại; kết nối ngay luôn */
    sta_connect();
    return ESP_OK;
}

esp_err_t wifi_mgr_forget(void)
{
    ESP_RETURN_ON_ERROR(save_credentials(NULL, NULL), TAG, "Xóa WiFi lỗi");
    lock();
    s_st.ssid[0]  = 0;
    s_pass[0]     = 0;
    s_st.ip[0]    = 0;
    s_st.error[0] = 0;
    s_st.state    = WIFI_MGR_NOT_CONFIGURED;
    unlock();
    esp_timer_stop(s_retry_timer);
    esp_wifi_disconnect();
    notify();
    if (!s_setup_mode) {
        vTaskDelay(pdMS_TO_TICKS(500)); /* cho kịp in/gửi phản hồi */
        reboot_to_setup();
    }
    return ESP_OK;
}

bool wifi_mgr_in_setup_mode(void)
{
    return s_setup_mode;
}

void wifi_mgr_wait_setup_done(void)
{
    xEventGroupWaitBits(s_events, EV_SETUP_DONE, pdFALSE, pdTRUE, portMAX_DELAY);
    /* Chờ vào WiFi nhà xong rồi mới bật Zigbee: coordinator nghe Zigbee liên tục, chiếm sóng chung làm lỡ gói
     * bắt tay WPA2 (lỗi 204), mạch bỏ điểm phát gần để vào điểm xa. Không vào được sau 30 giây thì vẫn bật Zigbee. */
    if (!(xEventGroupWaitBits(s_events, EV_GOT_IP, pdFALSE, pdTRUE, pdMS_TO_TICKS(30000)) & EV_GOT_IP)) {
        ESP_LOGW(TAG, "Chưa vào được WiFi nhà sau 30 giây, vẫn bật Zigbee");
    }
}

static int cmp_rssi(const void *a, const void *b)
{
    return ((const wifi_ap_record_t *)b)->rssi - ((const wifi_ap_record_t *)a)->rssi;
}

static void roam_task(void *arg)
{
    for (;;) {
        vTaskDelay(pdMS_TO_TICKS(ROAM_CHECK_MS));
        wifi_ap_record_t cur;
        if (s_st.state != WIFI_MGR_CONNECTED || s_st.ap_active || esp_wifi_sta_get_ap_info(&cur) != ESP_OK ||
            cur.rssi >= ROAM_WEAK_DBM) {
            continue;
        }
        wifi_ap_record_t *list = calloc(20, sizeof(wifi_ap_record_t));
        if (!list) {
            continue;
        }
        int n = wifi_mgr_scan(list, 20); /* đã xếp theo sóng, mỗi tên mạng lấy điểm phát mạnh nhất */
        for (int i = 0; i < n; i++) {
            if (strcmp((char *)list[i].ssid, s_st.ssid) != 0) {
                continue;
            }
            if (memcmp(list[i].bssid, cur.bssid, 6) != 0 && list[i].rssi >= cur.rssi + ROAM_GAIN_DB) {
                ESP_LOGW(TAG, "Chuyển điểm phát " MACSTR " (%d dBm) -> " MACSTR " (kênh %d, %d dBm)", MAC2STR(cur.bssid),
                         cur.rssi, MAC2STR(list[i].bssid), list[i].primary, list[i].rssi);
                memcpy(s_roam_bssid, list[i].bssid, 6);
                s_roam_tries = ROAM_LOCK_TRIES;
                lock();
                s_st.roams++;
                unlock();
                esp_wifi_disconnect(); /* sự kiện mất kết nối sẽ nối lại, lần này khoá vào điểm phát mới */
            }
            break;
        }
        free(list);
    }
}

int wifi_mgr_scan(wifi_ap_record_t *out, int max)
{
    /* Đang cố kết nối thì dừng lại để quét (WiFi không cho quét khi đang kết nối) */
    s_scanning = true;
    if (s_st.state != WIFI_MGR_CONNECTED) {
        esp_timer_stop(s_retry_timer);
        esp_wifi_disconnect();
    }
    wifi_scan_config_t sc = {.show_hidden = false};
    esp_err_t          err = esp_wifi_scan_start(&sc, true);
    s_scanning             = false;
    if (err != ESP_OK) {
        ESP_LOGW(TAG, "Quét WiFi lỗi: %s", esp_err_to_name(err));
        if (s_st.state != WIFI_MGR_CONNECTED) {
            esp_timer_start_once(s_retry_timer, 1000 * 1000);
        }
        return -1;
    }
    uint16_t n = 0;
    esp_wifi_scan_get_ap_num(&n);
    wifi_ap_record_t *all = calloc(n ? n : 1, sizeof(wifi_ap_record_t));
    if (!all) {
        esp_wifi_clear_ap_list();
        return -1;
    }
    esp_wifi_scan_get_ap_records(&n, all);
    qsort(all, n, sizeof(wifi_ap_record_t), cmp_rssi);

    int count = 0;
    for (int i = 0; i < n && count < max; i++) {
        if (!all[i].ssid[0]) {
            continue;
        }
        bool dup = false;
        for (int j = 0; j < count; j++) {
            if (strcmp((char *)out[j].ssid, (char *)all[i].ssid) == 0) {
                dup = true;
                break;
            }
        }
        if (!dup) {
            out[count++] = all[i];
        }
    }
    free(all);
    if (s_st.state != WIFI_MGR_CONNECTED && s_st.ssid[0]) {
        esp_timer_start_once(s_retry_timer, 1000 * 1000);
    }
    return count;
}

void wifi_mgr_set_change_cb(wifi_mgr_change_cb_t cb)
{
    s_change_cb = cb;
}
