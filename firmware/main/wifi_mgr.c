/*
 * WiFi management:
 *  - WiFi and Zigbee share the radio. Per the ESP-IDF coexistence table, when Zigbee runs as
 *    Coordinator/Router the SoftAP can only send beacons, phones can NOT join it. Hence 2 modes:
 *  - Setup mode (no home WiFi yet, or home WiFi lost for over 5 minutes): broadcast the setup WiFi "ZGW-xxxx"
 *    (open network, 192.168.4.1), Zigbee not started. Once home WiFi is joined, turn the setup WiFi off
 *    2 minutes later and only then start Zigbee (see wifi_mgr_wait_setup_done).
 *  - Normal mode: home WiFi only (STA), retry automatically when the connection drops. If it cannot
 *    reconnect for over 5 minutes, restart into setup mode (Zigbee cannot be stopped midway, so a restart is needed).
 *  - Enable coexistence and MIN_MODEM power saving as recommended by Espressif.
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
#define SETUP_AFTER_US        (5LL * 60 * 1000000) /* how long without home WiFi before going back to setup mode */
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

/* Survives a soft restart (esp_restart), lost on power loss */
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
    case WIFI_REASON_MIC_FAILURE: return "Wrong WiFi password";
    case WIFI_REASON_4WAY_HANDSHAKE_TIMEOUT:
    case WIFI_REASON_HANDSHAKE_TIMEOUT: return "Router did not confirm the password (wrong password or router busy)";
    case WIFI_REASON_NO_AP_FOUND:
    case WIFI_REASON_NO_AP_FOUND_W_COMPATIBLE_SECURITY:
    case WIFI_REASON_NO_AP_FOUND_IN_AUTHMODE_THRESHOLD:
    case WIFI_REASON_NO_AP_FOUND_IN_RSSI_THRESHOLD: return "Network not found (the gateway only supports 2.4 GHz WiFi)";
    case WIFI_REASON_ASSOC_FAIL:
    case WIFI_REASON_CONNECTION_FAIL: return "Router refused the connection";
    case WIFI_REASON_BEACON_TIMEOUT: return "Lost the router's signal";
    default: return "Connection lost";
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
    ESP_RETURN_ON_ERROR(nvs_open(NVS_NS, NVS_READWRITE, &h), TAG, "Failed to open NVS");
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

/* ---------- Setup WiFi (AP) ---------- */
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
    ESP_LOGI(TAG, "Setup WiFi \"%s\" on (open http://%s in a browser)", s_st.ap_ssid, s_st.ap_ip);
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
    ESP_LOGI(TAG, "Setup WiFi off");
    notify();
}

static void reboot_to_setup(void)
{
    s_boot_setup_magic = SETUP_MAGIC;
    esp_restart();
}

/* Connected to home WiFi for 2 minutes: turn off the setup WiFi, leave setup mode so Zigbee can start */
static void ap_off_timer_cb(void *arg)
{
    if (s_st.state == WIFI_MGR_CONNECTED) {
        ap_stop();
        if (s_setup_mode) {
            s_setup_mode = false;
            ESP_LOGI(TAG, "Setup mode finished");
            xEventGroupSetBits(s_events, EV_SETUP_DONE);
        }
    }
}

static void fallback_timer_cb(void *arg)
{
    if (!s_setup_mode && s_st.state != WIFI_MGR_CONNECTED) {
        ESP_LOGW(TAG, "No home WiFi for 5 minutes, restarting into setup mode");
        reboot_to_setup();
    }
}

/* ---------- Home WiFi connection (STA) ---------- */
/* Access point roaming: mesh WiFi has several access points with the same name. After a sudden board reset the router
 * still holds the old connection, the first handshake often fails (error 204) and the driver jumps to the next access
 * point, sometimes very far away, and sticks there. Periodically: if the signal is weak and an access point with the
 * same name is much stronger, switch to it (lock the BSSID for a few attempts). */
#define ROAM_CHECK_MS     (3 * 60 * 1000)
#define ROAM_WEAK_DBM     (-67)
#define ROAM_GAIN_DB      10
#define ROAM_LOCK_TRIES   3
static uint8_t s_roam_bssid[6];
static int     s_roam_tries; /* > 0: locked to s_roam_bssid, this many attempts left */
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
            return; /* network was forgotten */
        }
        s_fail_count++;
        lock();
        s_st.ip[0] = 0;
        strlcpy(s_st.error, reason_str(d->reason), sizeof(s_st.error));
        s_st.state = s_fail_count >= FAILS_BEFORE_FAILED ? WIFI_MGR_FAILED : WIFI_MGR_CONNECTING;
        unlock();
        ESP_LOGW(TAG, "Disconnected from \"%s\" (reason %d: %s), attempt %d", s_st.ssid, d->reason, s_st.error, s_fail_count);
        if (was_connected) {
            /* Just disconnected: if not back within 5 minutes, go to setup mode */
            esp_timer_stop(s_fallback_timer);
            esp_timer_start_once(s_fallback_timer, SETUP_AFTER_US);
            esp_timer_stop(s_ap_off_timer);
        }
        /* Retry: quickly at first, then less often so phones connected to the setup WiFi are not disturbed */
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
        ESP_LOGI(TAG, "Connected to WiFi \"%s\", IP %s, open http://%s.local", s_st.ssid, s_st.ip, WIFI_MGR_HOSTNAME);
        if (have_ap) {
            ESP_LOGI(TAG, "Access point " MACSTR ", channel %d, signal %d dBm", MAC2STR(ap.bssid), ap.primary, ap.rssi);
        }
        s_roam_tries = 0; /* connected: on the next disconnect, any access point may be chosen again */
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
    ESP_RETURN_ON_FALSE(s_lock && s_events, ESP_ERR_NO_MEM, TAG, "Could not create mutex");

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
        ESP_LOGI(TAG, "Connecting to home WiFi \"%s\"", s_st.ssid);
    } else {
        ESP_LOGI(TAG, "Home WiFi not set up");
    }
    if (s_setup_mode) {
        ESP_LOGI(TAG, "Setup mode: Zigbee paused until home WiFi is connected");
        ap_start();
    } else {
        esp_timer_start_once(s_fallback_timer, SETUP_AFTER_US);
    }

    /* mDNS: open http://zgw.local on the home network */
    if (mdns_init() == ESP_OK) {
        mdns_hostname_set(WIFI_MGR_HOSTNAME);
        mdns_instance_name_set("Zigbee Gateway");
        mdns_service_add(NULL, "_http", "_tcp", 80, NULL, 0);
    } else {
        ESP_LOGW(TAG, "Failed to start mDNS");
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
    ESP_RETURN_ON_FALSE(ssid && ssid[0] && strlen(ssid) <= 32, ESP_ERR_INVALID_ARG, TAG, "Invalid network name");
    ESP_RETURN_ON_FALSE(!password || strlen(password) <= 64, ESP_ERR_INVALID_ARG, TAG, "Password too long");
    ESP_RETURN_ON_ERROR(save_credentials(ssid, password ? password : ""), TAG, "Failed to save WiFi");

    lock();
    strlcpy(s_st.ssid, ssid, sizeof(s_st.ssid));
    strlcpy(s_pass, password ? password : "", sizeof(s_pass));
    s_st.state    = WIFI_MGR_CONNECTING;
    s_st.ip[0]    = 0;
    s_st.error[0] = 0;
    unlock();
    s_fail_count = 0;
    ESP_LOGI(TAG, "Switching to WiFi \"%s\"", ssid);
    notify();

    esp_timer_stop(s_retry_timer);
    esp_timer_stop(s_ap_off_timer);
    esp_wifi_disconnect(); /* the DISCONNECTED event would schedule a retry; connect right away instead */
    sta_connect();
    return ESP_OK;
}

esp_err_t wifi_mgr_forget(void)
{
    ESP_RETURN_ON_ERROR(save_credentials(NULL, NULL), TAG, "Failed to clear WiFi");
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
        vTaskDelay(pdMS_TO_TICKS(500)); /* give time to print/send the response */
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
    /* Wait for home WiFi to connect before starting Zigbee: the coordinator listens to Zigbee continuously, hogging the
     * shared radio so WPA2 handshake packets get missed (error 204) and the board skips the nearby access point for a
     * distant one. If not connected after 30 seconds, start Zigbee anyway. */
    if (!(xEventGroupWaitBits(s_events, EV_GOT_IP, pdFALSE, pdTRUE, pdMS_TO_TICKS(30000)) & EV_GOT_IP)) {
        ESP_LOGW(TAG, "Home WiFi not connected after 30 seconds, starting Zigbee anyway");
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
        int n = wifi_mgr_scan(list, 20); /* sorted by signal, strongest access point per network name */
        for (int i = 0; i < n; i++) {
            if (strcmp((char *)list[i].ssid, s_st.ssid) != 0) {
                continue;
            }
            if (memcmp(list[i].bssid, cur.bssid, 6) != 0 && list[i].rssi >= cur.rssi + ROAM_GAIN_DB) {
                ESP_LOGW(TAG, "Switching access point " MACSTR " (%d dBm) -> " MACSTR " (channel %d, %d dBm)", MAC2STR(cur.bssid),
                         cur.rssi, MAC2STR(list[i].bssid), list[i].primary, list[i].rssi);
                memcpy(s_roam_bssid, list[i].bssid, 6);
                s_roam_tries = ROAM_LOCK_TRIES;
                lock();
                s_st.roams++;
                unlock();
                esp_wifi_disconnect(); /* the disconnect event reconnects, this time locked to the new access point */
            }
            break;
        }
        free(list);
    }
}

int wifi_mgr_scan(wifi_ap_record_t *out, int max)
{
    /* Stop any connection attempt to scan (WiFi does not allow scanning while connecting) */
    s_scanning = true;
    if (s_st.state != WIFI_MGR_CONNECTED) {
        esp_timer_stop(s_retry_timer);
        esp_wifi_disconnect();
    }
    wifi_scan_config_t sc = {.show_hidden = false};
    esp_err_t          err = esp_wifi_scan_start(&sc, true);
    s_scanning             = false;
    if (err != ESP_OK) {
        ESP_LOGW(TAG, "WiFi scan failed: %s", esp_err_to_name(err));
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
