/*
 * Web server: serves the embedded UI (web/), the JSON API and a WebSocket for pushing events.
 *
 * Security:
 *  - Every API except /api/session, /api/setup (only while no password is set) and /api/login needs a session cookie.
 *  - Every POST requires the X-Requested-With header: foreign web pages cannot send it on their own (blocks CSRF).
 */

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "cJSON.h"
#include "esp_app_desc.h"
#include "esp_chip_info.h"
#include "esp_check.h"
#include "esp_http_server.h"
#include "esp_idf_version.h"
#include "esp_log.h"
#include "esp_flash.h"
#include "esp_heap_caps.h"
#include "esp_image_format.h"
#include "esp_mac.h"
#include "esp_ota_ops.h"
#include "nvs.h"
#include "esp_system.h"
#include "esp_timer.h"
#include "esp_zigbee_version.h"

#include "auth.h"
#include "hw_mon.h"
#include "ota_mgr.h"
#include "sys_util.h"
#include "web_files.h"
#include "web_server.h"
#include "wifi_mgr.h"
#include "zb_devices.h"
#include "zb_gateway.h"

static const char *TAG = "WEB";

#define COOKIE_NAME   "zgw_sid"
#define MAX_BODY      512
#define MAX_SCAN      20

static httpd_handle_t s_server;

/* ---------- Helpers ---------- */
static const char *status_line(int status)
{
    switch (status) {
    case 200: return "200 OK";
    case 202: return "202 Accepted";
    case 400: return "400 Bad Request";
    case 401: return "401 Unauthorized";
    case 403: return "403 Forbidden";
    case 404: return "404 Not Found";
    case 409: return "409 Conflict";
    case 429: return "429 Too Many Requests";
    case 503: return "503 Service Unavailable";
    default: return "500 Internal Server Error";
    }
}

static esp_err_t send_json(httpd_req_t *req, int status, cJSON *obj)
{
    char *body = obj ? cJSON_PrintUnformatted(obj) : NULL;
    httpd_resp_set_status(req, status_line(status));
    httpd_resp_set_type(req, "application/json");
    httpd_resp_set_hdr(req, "Cache-Control", "no-store");
    esp_err_t err = httpd_resp_sendstr(req, body ? body : "{}");
    free(body);
    if (obj) cJSON_Delete(obj);
    return err;
}

static esp_err_t send_error(httpd_req_t *req, int status, const char *msg)
{
    cJSON *o = cJSON_CreateObject();
    cJSON_AddStringToObject(o, "error", msg);
    return send_json(req, status, o);
}

static bool get_token(httpd_req_t *req, char *out, size_t len)
{
    size_t n = len;
    return httpd_req_get_cookie_val(req, COOKIE_NAME, out, &n) == ESP_OK;
}

static bool is_authed(httpd_req_t *req)
{
    char token[AUTH_TOKEN_LEN + 8];
    return get_token(req, token, sizeof(token)) && auth_session_valid(token);
}

/* Read the JSON body (≤ MAX_BODY bytes). Returns NULL, with the error already sent, on failure. */
static cJSON *read_json(httpd_req_t *req)
{
    if (httpd_req_get_hdr_value_len(req, "X-Requested-With") == 0) {
        send_error(req, 403, "Missing X-Requested-With header");
        return NULL;
    }
    if (req->content_len > MAX_BODY) {
        send_error(req, 400, "Request body too large");
        return NULL;
    }
    char buf[MAX_BODY + 1];
    int  got = 0;
    while (got < (int)req->content_len) {
        int r = httpd_req_recv(req, buf + got, req->content_len - got);
        if (r <= 0) {
            send_error(req, 400, "Could not read request body");
            return NULL;
        }
        got += r;
    }
    buf[got]    = 0;
    cJSON *json = got ? cJSON_Parse(buf) : cJSON_CreateObject();
    if (!json) send_error(req, 400, "Request body is not JSON");
    return json;
}

static const char *json_str(cJSON *o, const char *key)
{
    cJSON *v = cJSON_GetObjectItemCaseSensitive(o, key);
    return cJSON_IsString(v) ? v->valuestring : NULL;
}

static esp_err_t set_session_cookie(httpd_req_t *req, const char *token, bool clear)
{
    static char cookie[128]; /* httpd keeps the pointer until the response is sent; the server runs in 1 task so static is fine */
    if (clear) {
        snprintf(cookie, sizeof(cookie), COOKIE_NAME "=; Path=/; Max-Age=0; HttpOnly; SameSite=Strict");
    } else {
        snprintf(cookie, sizeof(cookie), COOKIE_NAME "=%s; Path=/; Max-Age=2592000; HttpOnly; SameSite=Strict", token);
    }
    return httpd_resp_set_hdr(req, "Set-Cookie", cookie);
}

#define REQUIRE_AUTH(req)                                     \
    do {                                                      \
        if (!is_authed(req)) return send_error(req, 401, "Not logged in"); \
    } while (0)

/* ---------- Status JSON ---------- */
static cJSON *wifi_json(void)
{
    wifi_mgr_status_t w;
    wifi_mgr_get_status(&w);
    cJSON *o = cJSON_CreateObject();
    cJSON_AddStringToObject(o, "state", wifi_mgr_state_str(w.state));
    cJSON_AddStringToObject(o, "ssid", w.ssid);
    cJSON_AddStringToObject(o, "ip", w.ip);
    cJSON_AddNumberToObject(o, "rssi", w.rssi);
    char bssid[18] = "";
    if (w.state == WIFI_MGR_CONNECTED) snprintf(bssid, sizeof(bssid), MACSTR, MAC2STR(w.bssid));
    cJSON_AddStringToObject(o, "bssid", bssid);
    cJSON_AddNumberToObject(o, "channel", w.state == WIFI_MGR_CONNECTED ? w.channel : 0);
    cJSON_AddNumberToObject(o, "roams", w.roams);
    cJSON_AddNumberToObject(o, "connected_s",
                            w.state == WIFI_MGR_CONNECTED && w.connected_us ? (double)((esp_timer_get_time() - w.connected_us) / 1000000) : -1);
    cJSON_AddStringToObject(o, "hostname", WIFI_MGR_HOSTNAME);
    cJSON_AddStringToObject(o, "error", w.error);
    cJSON *ap = cJSON_AddObjectToObject(o, "ap");
    cJSON_AddBoolToObject(ap, "active", w.ap_active);
    cJSON_AddStringToObject(ap, "ssid", w.ap_ssid);
    cJSON_AddStringToObject(ap, "ip", w.ap_ip);
    return o;
}

static cJSON *zigbee_json(void)
{
    zb_gateway_info_t *z = malloc(sizeof(zb_gateway_info_t));
    cJSON             *o = cJSON_CreateObject();
    if (!z) return o;
    zb_gateway_get_info(z);
    static const char *states[] = {"off", "starting", "running", "error"};
    char               buf[24];
    cJSON_AddStringToObject(o, "state", states[z->state]);
    cJSON_AddNumberToObject(o, "channel", z->channel);
    cJSON_AddNumberToObject(o, "pan_id", z->pan_id);
    sys_format_eui64(z->ext_pan_id, buf, sizeof(buf));
    cJSON_AddStringToObject(o, "ext_pan_id", buf);
    cJSON_AddNumberToObject(o, "short_addr", z->short_addr);
    cJSON_AddNumberToObject(o, "permit_join_s", z->permit_left_s);
    cJSON_AddNumberToObject(o, "permit_total_s", z->permit_total_s);
    cJSON  *joins = cJSON_AddArrayToObject(o, "recent_joins");
    int64_t now   = esp_timer_get_time();
    for (size_t i = 0; i < z->join_count; i++) {
        cJSON *j = cJSON_CreateObject();
        cJSON_AddNumberToObject(j, "short_addr", z->joins[i].short_addr);
        static const uint8_t zero[8] = {0};
        if (memcmp(z->joins[i].ieee, zero, 8)) {
            sys_format_eui64(z->joins[i].ieee, buf, sizeof(buf));
            cJSON_AddStringToObject(j, "ieee", buf);
        } else {
            cJSON_AddStringToObject(j, "ieee", "");
        }
        cJSON_AddNumberToObject(j, "ago_s", (double)((now - z->joins[i].time_us) / 1000000));
        cJSON_AddItemToArray(joins, j);
    }
    free(z);
    return o;
}

/* ---------- API ---------- */
static esp_err_t h_session(httpd_req_t *req)
{
    wifi_mgr_status_t w;
    wifi_mgr_get_status(&w);
    cJSON *o = cJSON_CreateObject();
    cJSON_AddBoolToObject(o, "setup_required", !auth_has_password());
    cJSON_AddBoolToObject(o, "authenticated", is_authed(req));
    cJSON_AddBoolToObject(o, "ap_mode", w.ap_active);
    return send_json(req, 200, o);
}

static esp_err_t h_setup(httpd_req_t *req)
{
    cJSON *in = read_json(req);
    if (!in) return ESP_OK;
    if (auth_has_password()) {
        cJSON_Delete(in);
        return send_error(req, 409, "Gateway already has a password, please log in");
    }
    const char *pw = json_str(in, "password");
    if (!pw || strlen(pw) < AUTH_MIN_PASSWORD || strlen(pw) > AUTH_MAX_PASSWORD) {
        cJSON_Delete(in);
        return send_error(req, 400, "Password must be 8–64 characters");
    }
    esp_err_t err = auth_set_password(pw);
    cJSON_Delete(in);
    if (err != ESP_OK) return send_error(req, 500, "Could not save the password");
    char token[AUTH_TOKEN_LEN + 1];
    auth_session_create(token);
    set_session_cookie(req, token, false);
    return send_json(req, 200, NULL);
}

static esp_err_t h_login(httpd_req_t *req)
{
    cJSON *in = read_json(req);
    if (!in) return ESP_OK;
    uint32_t  retry = 0;
    esp_err_t err   = auth_check_password(json_str(in, "password"), &retry);
    cJSON_Delete(in);
    if (err == ESP_ERR_INVALID_STATE) {
        cJSON *o = cJSON_CreateObject();
        cJSON_AddStringToObject(o, "error", "Too many wrong attempts, wait a moment and try again");
        cJSON_AddNumberToObject(o, "retry_after", retry);
        return send_json(req, 429, o);
    }
    if (err != ESP_OK) return send_error(req, 401, "Wrong password");
    char token[AUTH_TOKEN_LEN + 1];
    auth_session_create(token);
    set_session_cookie(req, token, false);
    return send_json(req, 200, NULL);
}

static esp_err_t h_logout(httpd_req_t *req)
{
    cJSON *in = read_json(req);
    if (!in) return ESP_OK;
    cJSON_Delete(in);
    char token[AUTH_TOKEN_LEN + 8];
    if (get_token(req, token, sizeof(token))) auth_session_delete(token);
    set_session_cookie(req, NULL, true);
    return send_json(req, 200, NULL);
}

static esp_err_t h_password(httpd_req_t *req)
{
    REQUIRE_AUTH(req);
    cJSON *in = read_json(req);
    if (!in) return ESP_OK;
    const char *cur = json_str(in, "current"), *pw = json_str(in, "new");
    uint32_t    retry = 0;
    esp_err_t   err   = auth_check_password(cur, &retry);
    if (err == ESP_ERR_INVALID_STATE) {
        cJSON_Delete(in);
        return send_error(req, 429, "Too many wrong attempts, wait a moment and try again");
    }
    if (err != ESP_OK) {
        cJSON_Delete(in);
        return send_error(req, 401, "Current password is wrong");
    }
    if (!pw || strlen(pw) < AUTH_MIN_PASSWORD || strlen(pw) > AUTH_MAX_PASSWORD) {
        cJSON_Delete(in);
        return send_error(req, 400, "New password must be 8–64 characters");
    }
    err = auth_set_password(pw); /* clears all old sessions */
    cJSON_Delete(in);
    if (err != ESP_OK) return send_error(req, 500, "Could not save the password");
    char token[AUTH_TOKEN_LEN + 1];
    auth_session_create(token); /* keep the browser making the change logged in */
    set_session_cookie(req, token, false);
    return send_json(req, 200, NULL);
}

static esp_err_t h_status(httpd_req_t *req)
{
    REQUIRE_AUTH(req);
    const esp_app_desc_t *app = esp_app_get_description();
    cJSON                *o   = cJSON_CreateObject();
    char                  buf[48];

    cJSON *fw = cJSON_AddObjectToObject(o, "firmware");
    cJSON_AddStringToObject(fw, "version", app->version);
    cJSON_AddStringToObject(fw, "project", app->project_name);
    snprintf(buf, sizeof(buf), "%s %s", app->date, app->time);
    cJSON_AddStringToObject(fw, "build", buf);
    cJSON_AddStringToObject(fw, "idf", esp_get_idf_version());
    cJSON_AddStringToObject(fw, "zigbee", esp_zigbee_get_version_string());
    char sha[17];
    esp_app_get_elf_sha256(sha, sizeof(sha));
    cJSON_AddStringToObject(fw, "build_id", sha);
    cJSON_AddStringToObject(fw, "partition", ota_mgr_running_label());
    cJSON_AddBoolToObject(fw, "pending_verify", ota_mgr_pending_verify());

    esp_chip_info_t chip;
    esp_chip_info(&chip);
    uint8_t mac[6];
    esp_read_mac(mac, ESP_MAC_BASE);
    cJSON *sys = cJSON_AddObjectToObject(o, "system");
    snprintf(buf, sizeof(buf), "ESP32-C6 rev v%d.%d", chip.revision / 100, chip.revision % 100);
    cJSON_AddStringToObject(sys, "chip", buf);
    snprintf(buf, sizeof(buf), "%02x:%02x:%02x:%02x:%02x:%02x", mac[0], mac[1], mac[2], mac[3], mac[4], mac[5]);
    cJSON_AddStringToObject(sys, "mac", buf);
    cJSON_AddNumberToObject(sys, "uptime_s", (double)(esp_timer_get_time() / 1000000));
    cJSON_AddNumberToObject(sys, "heap_free", esp_get_free_heap_size());
    cJSON_AddNumberToObject(sys, "heap_min", esp_get_minimum_free_heap_size());
    cJSON_AddStringToObject(sys, "reset_reason", sys_reset_reason_str(esp_reset_reason()));
    cJSON_AddNumberToObject(sys, "heap_total", heap_caps_get_total_size(MALLOC_CAP_DEFAULT));
    cJSON_AddNumberToObject(sys, "heap_largest", heap_caps_get_largest_free_block(MALLOC_CAP_DEFAULT));

    hw_mon_stats_t hw;
    hw_mon_get(&hw);
    if (hw.cpu_pct >= 0) cJSON_AddNumberToObject(sys, "cpu_pct", (int)(hw.cpu_pct * 10 + 0.5f) / 10.0);
    else cJSON_AddNullToObject(sys, "cpu_pct");
    if (hw.temp_c > -100) cJSON_AddNumberToObject(sys, "temp_c", (int)(hw.temp_c * 10 + 0.5f) / 10.0);
    else cJSON_AddNullToObject(sys, "temp_c");
    cJSON *top = cJSON_AddArrayToObject(sys, "tasks");
    for (int i = 0; i < hw.top_count; i++) {
        cJSON *t = cJSON_CreateObject();
        cJSON_AddStringToObject(t, "name", hw.top[i].name);
        cJSON_AddNumberToObject(t, "pct", (int)(hw.top[i].pct * 10 + 0.5f) / 10.0);
        cJSON_AddItemToArray(top, t);
    }

    uint32_t flash = 0;
    esp_flash_get_size(NULL, &flash);
    cJSON_AddNumberToObject(sys, "flash_size", flash);
    const esp_partition_t *run = esp_ota_get_running_partition();
    static uint32_t        s_app_size; /* measuring reads the whole firmware image, so do it only once */
    if (!s_app_size) {
        esp_partition_pos_t  pos = {.offset = run->address, .size = run->size};
        esp_image_metadata_t meta;
        if (esp_image_verify(ESP_IMAGE_VERIFY_SILENT, &pos, &meta) == ESP_OK) s_app_size = meta.image_len;
    }
    if (s_app_size) cJSON_AddNumberToObject(sys, "app_size", s_app_size);
    cJSON_AddNumberToObject(sys, "app_partition_size", run->size);
    nvs_stats_t nvs;
    if (nvs_get_stats(NULL, &nvs) == ESP_OK) {
        cJSON_AddNumberToObject(sys, "nvs_used", nvs.used_entries);
        cJSON_AddNumberToObject(sys, "nvs_total", nvs.total_entries);
    }

    cJSON_AddItemToObject(o, "wifi", wifi_json());
    cJSON_AddItemToObject(o, "zigbee", zigbee_json());
    return send_json(req, 200, o);
}

static esp_err_t h_wifi_scan(httpd_req_t *req)
{
    REQUIRE_AUTH(req);
    wifi_ap_record_t *recs = calloc(MAX_SCAN, sizeof(wifi_ap_record_t));
    if (!recs) return send_error(req, 500, "Out of memory");
    int n = wifi_mgr_scan(recs, MAX_SCAN);
    if (n < 0) {
        free(recs);
        return send_error(req, 503, "WiFi is busy, try again in a few seconds");
    }
    cJSON *o    = cJSON_CreateObject();
    cJSON *list = cJSON_AddArrayToObject(o, "networks");
    for (int i = 0; i < n; i++) {
        cJSON *it = cJSON_CreateObject();
        cJSON_AddStringToObject(it, "ssid", (char *)recs[i].ssid);
        cJSON_AddNumberToObject(it, "rssi", recs[i].rssi);
        cJSON_AddBoolToObject(it, "secure", recs[i].authmode != WIFI_AUTH_OPEN);
        cJSON_AddItemToArray(list, it);
    }
    free(recs);
    return send_json(req, 200, o);
}

static esp_err_t h_wifi_set(httpd_req_t *req)
{
    REQUIRE_AUTH(req);
    cJSON *in = read_json(req);
    if (!in) return ESP_OK;
    const char *ssid = json_str(in, "ssid"), *pw = json_str(in, "password");
    esp_err_t   err  = (ssid && ssid[0]) ? wifi_mgr_set_credentials(ssid, pw ? pw : "") : ESP_ERR_INVALID_ARG;
    cJSON_Delete(in);
    if (err == ESP_ERR_INVALID_ARG) return send_error(req, 400, "Invalid WiFi network name or password");
    if (err != ESP_OK) return send_error(req, 500, "Could not save WiFi settings");
    return send_json(req, 202, NULL);
}

static esp_err_t h_permit(httpd_req_t *req)
{
    REQUIRE_AUTH(req);
    cJSON *in = read_json(req);
    if (!in) return ESP_OK;
    cJSON *v   = cJSON_GetObjectItemCaseSensitive(in, "seconds");
    int    sec = cJSON_IsNumber(v) ? v->valueint : -1;
    cJSON_Delete(in);
    if (sec < 0 || sec > 254) return send_error(req, 400, "Pairing time must be 0 to 254 seconds");
    esp_err_t err = zb_gateway_permit_join((uint8_t)sec);
    if (err == ESP_ERR_INVALID_STATE) return send_error(req, 503, "Zigbee is not ready");
    if (err != ESP_OK) return send_error(req, 500, "Zigbee did not accept the command");
    zb_gateway_info_t *z = malloc(sizeof(*z));
    cJSON             *o = cJSON_CreateObject();
    if (z) {
        zb_gateway_get_info(z);
        cJSON_AddNumberToObject(o, "permit_join_s", z->permit_left_s);
        cJSON_AddNumberToObject(o, "permit_total_s", z->permit_total_s);
        free(z);
    }
    return send_json(req, 200, o);
}

/* ---------- Devices and signal map ---------- */
static bool parse_eui64(const char *s, uint8_t le[8])
{
    unsigned b[8];
    if (!s || sscanf(s, "%2x:%2x:%2x:%2x:%2x:%2x:%2x:%2x", &b[0], &b[1], &b[2], &b[3], &b[4], &b[5], &b[6], &b[7]) != 8) {
        return false;
    }
    for (int i = 0; i < 8; i++) le[i] = (uint8_t)b[7 - i]; /* the string has the most significant byte first */
    return true;
}

static bool zigbee_running(void)
{
    zb_gateway_info_t *z = malloc(sizeof(*z));
    if (!z) return false;
    zb_gateway_get_info(z);
    bool ok = z->state == ZB_GATEWAY_RUNNING;
    free(z);
    return ok;
}

static esp_err_t h_devices(httpd_req_t *req)
{
    REQUIRE_AUTH(req);
    zb_device_t *devs = malloc(ZB_DEV_MAX * sizeof(zb_device_t));
    if (!devs) return send_error(req, 500, "Out of memory");
    size_t  n   = zb_devices_snapshot(devs, ZB_DEV_MAX);
    int64_t now = esp_timer_get_time();
    cJSON  *o   = cJSON_CreateObject();
    cJSON  *arr = cJSON_AddArrayToObject(o, "devices");
    char    buf[24];
    for (size_t i = 0; i < n; i++) {
        const zb_device_t *d = &devs[i];
        if (d->short_addr == 0xFFFF) continue; /* left the network / changed address */
        cJSON *j = cJSON_CreateObject();
        sys_format_eui64(d->ieee, buf, sizeof(buf));
        cJSON_AddStringToObject(j, "ieee", buf);
        cJSON_AddNumberToObject(j, "short_addr", d->short_addr);
        cJSON_AddStringToObject(j, "name", d->name);
        cJSON_AddStringToObject(j, "manufacturer", d->manufacturer);
        cJSON_AddStringToObject(j, "model", d->model);
        cJSON_AddStringToObject(j, "type", zb_dev_type_str(d->type));
        cJSON_AddNumberToObject(j, "power_source", d->power_source == 0xFF ? -1 : d->power_source);
        cJSON_AddBoolToObject(j, "interviewed", d->interviewed);
        cJSON_AddNumberToObject(j, "interview_tries", d->interview_tries);
        cJSON_AddNumberToObject(j, "last_seen_s", d->last_seen_us ? (double)((now - d->last_seen_us) / 1000000) : -1);
        if (d->has_signal) cJSON_AddNumberToObject(j, "lqi", d->lqi);
        else cJSON_AddNullToObject(j, "lqi");
        if (d->has_rssi) cJSON_AddNumberToObject(j, "rssi", d->rssi);
        else cJSON_AddNullToObject(j, "rssi");
        if (d->parent != 0xFFFF) cJSON_AddNumberToObject(j, "parent", d->parent);
        else cJSON_AddNullToObject(j, "parent");
        if (d->sensor_us) {
            cJSON *sv = cJSON_AddObjectToObject(j, "sensor");
            if (d->has_temp) cJSON_AddNumberToObject(sv, "temperature", d->temp_c100 / 100.0);
            if (d->has_hum) cJSON_AddNumberToObject(sv, "humidity", d->hum_c100 / 100.0);
            if (d->has_batt_pct) cJSON_AddNumberToObject(sv, "battery", d->batt_pct2 > 200 ? 100 : d->batt_pct2 / 2);
            if (d->has_batt_mv) cJSON_AddNumberToObject(sv, "voltage", d->batt_mv100 / 10.0);
            cJSON_AddNumberToObject(sv, "updated_s", (double)((now - d->sensor_us) / 1000000));
        } else {
            cJSON_AddNullToObject(j, "sensor");
        }
        /* Endpoints, clusters and on/off state (switches, plugs) */
        if (d->eps_done) {
            cJSON *eps = cJSON_AddArrayToObject(j, "endpoints");
            for (int k = 0; k < d->ep_count; k++) {
                const zb_ep_t *e  = &d->eps[k];
                cJSON         *ej = cJSON_CreateObject();
                cJSON_AddNumberToObject(ej, "ep", e->ep);
                cJSON *in = cJSON_AddArrayToObject(ej, "in"), *out = cJSON_AddArrayToObject(ej, "out");
                for (int c = 0; c < e->n_in + e->n_out; c++) {
                    cJSON_AddItemToArray(c < e->n_in ? in : out, cJSON_CreateNumber(e->cl[c]));
                }
                if (zb_ep_has_in(e, 0x0006)) {
                    if (d->onoff_known & (1u << k)) cJSON_AddBoolToObject(ej, "on", d->onoff_on & (1u << k));
                    else cJSON_AddNullToObject(ej, "on");
                }
                cJSON_AddItemToArray(eps, ej);
            }
        } else {
            cJSON_AddNullToObject(j, "endpoints");
        }
        cJSON_AddBoolToObject(j, "offline", d->offline);
        if (d->meas_us) {
            zb_meas_t m;
            zb_dev_meas(d, &m);
            cJSON *pv = cJSON_AddObjectToObject(j, "power");
            if (m.has_power) cJSON_AddNumberToObject(pv, "power", (int)(m.power_w * 10 + (m.power_w < 0 ? -0.5 : 0.5)) / 10.0);
            if (m.has_voltage) cJSON_AddNumberToObject(pv, "voltage", (int)(m.voltage_v * 10 + 0.5) / 10.0);
            if (m.has_current) cJSON_AddNumberToObject(pv, "current", (int)(m.current_a * 1000 + 0.5) / 1000.0);
            if (m.has_energy) cJSON_AddNumberToObject(pv, "energy", (int64_t)(m.energy_kwh * 100 + 0.5) / 100.0);
            cJSON_AddNumberToObject(pv, "updated_s", (double)((now - d->meas_us) / 1000000));
        } else {
            cJSON_AddNullToObject(j, "power");
        }
        cJSON_AddItemToArray(arr, j);
    }
    free(devs);
    return send_json(req, 200, o);
}

/* Recently received ZCL frames, for debugging unknown devices over WiFi */
static esp_err_t h_frames(httpd_req_t *req)
{
    REQUIRE_AUTH(req);
    zb_frame_t *fr = malloc(ZB_FRAME_LOG * sizeof(zb_frame_t));
    if (!fr) return send_error(req, 500, "Out of memory");
    size_t  n   = zb_devices_get_frames(fr, ZB_FRAME_LOG);
    int64_t now = esp_timer_get_time();
    cJSON  *o   = cJSON_CreateObject();
    cJSON  *arr = cJSON_AddArrayToObject(o, "frames");
    char    hex[ZB_FRAME_BYTES * 2 + 1];
    for (size_t i = 0; i < n; i++) {
        const zb_frame_t *f = &fr[i];
        cJSON            *j = cJSON_CreateObject();
        cJSON_AddNumberToObject(j, "ago_s", (double)((now - f->us) / 1000000));
        cJSON_AddNumberToObject(j, "src", f->src);
        cJSON_AddNumberToObject(j, "ep", f->src_ep);
        cJSON_AddNumberToObject(j, "cluster", f->cluster);
        cJSON_AddNumberToObject(j, "cmd", f->cmd);
        cJSON_AddNumberToObject(j, "fc", f->fc);
        cJSON_AddNumberToObject(j, "rssi", f->rssi);
        cJSON_AddNumberToObject(j, "lqi", f->lqi);
        cJSON_AddNumberToObject(j, "len", f->len);
        size_t m = f->len < ZB_FRAME_BYTES ? f->len : ZB_FRAME_BYTES;
        for (size_t k = 0; k < m; k++) snprintf(hex + 2 * k, 3, "%02x", f->data[k]);
        hex[2 * m] = 0;
        cJSON_AddStringToObject(j, "data", hex);
        cJSON_AddItemToArray(arr, j);
    }
    free(fr);
    return send_json(req, 200, o);
}

static esp_err_t h_device_name(httpd_req_t *req)
{
    REQUIRE_AUTH(req);
    cJSON *in = read_json(req);
    if (!in) return ESP_OK;
    uint8_t     ieee[8];
    const char *name = json_str(in, "name");
    bool        ok   = parse_eui64(json_str(in, "ieee"), ieee) && name;
    bool        long_name = ok && strlen(name) >= 32;
    char        clean[32] = "";
    if (ok && !long_name) {
        while (*name == ' ') name++; /* trim leading/trailing spaces */
        strlcpy(clean, name, sizeof(clean));
        for (int i = (int)strlen(clean) - 1; i >= 0 && clean[i] == ' '; i--) clean[i] = 0;
    }
    cJSON_Delete(in);
    if (!ok) return send_error(req, 400, "Missing device or name");
    if (long_name) return send_error(req, 400, "Name too long (max 31 bytes)");
    esp_err_t err = zb_devices_rename(ieee, clean);
    if (err == ESP_ERR_NOT_FOUND) return send_error(req, 404, "Device not found");
    if (err != ESP_OK) return send_error(req, 400, "Invalid name");
    return send_json(req, 200, cJSON_CreateObject());
}

/* Turn an endpoint on / off / toggle it. Returns immediately; the result (or the error "Device did not respond" after 3 seconds)
 * is pushed as the WebSocket event onoff_result, because the web server has only one task and waiting here would block every open page. */
static esp_err_t h_device_onoff(httpd_req_t *req)
{
    REQUIRE_AUTH(req);
    cJSON *in = read_json(req);
    if (!in) return ESP_OK;
    uint8_t     ieee[8];
    cJSON      *epv   = cJSON_GetObjectItemCaseSensitive(in, "ep");
    const char *state = json_str(in, "state");
    int         cmd   = !state ? -1 : !strcmp(state, "on") ? ZB_ONOFF_ON : !strcmp(state, "off") ? ZB_ONOFF_OFF
                                    : !strcmp(state, "toggle") ? ZB_ONOFF_TOGGLE : -1;
    bool ok = parse_eui64(json_str(in, "ieee"), ieee) && cJSON_IsNumber(epv) && epv->valueint >= 1 &&
              epv->valueint <= 240 && cmd >= 0;
    int ep = ok ? epv->valueint : 0;
    cJSON_Delete(in);
    if (!ok) return send_error(req, 400, "Missing device, endpoint or command (on, off, toggle)");
    if (!zigbee_running()) return send_error(req, 503, "Zigbee is not ready");
    esp_err_t err = zb_devices_onoff(ieee, (uint8_t)ep, (zb_onoff_cmd_t)cmd);
    if (err == ESP_ERR_NOT_FOUND) return send_error(req, 404, "Device not found");
    if (err == ESP_ERR_NOT_SUPPORTED) return send_error(req, 400, "This endpoint cannot be switched on/off");
    if (err == ESP_ERR_NO_MEM) return send_error(req, 503, "Waiting for the device to answer earlier commands, try again in a few seconds");
    if (err == ESP_ERR_TIMEOUT) return send_error(req, 503, "Zigbee is busy, try again in a few seconds");
    if (err != ESP_OK) return send_error(req, 500, "Zigbee could not send the command");
    return send_json(req, 202, cJSON_CreateObject());
}

static esp_err_t h_map(httpd_req_t *req)
{
    REQUIRE_AUTH(req);
    zb_link_t *links = malloc(ZB_LINK_MAX * sizeof(zb_link_t));
    if (!links) return send_error(req, 500, "Out of memory");
    zb_map_info_t info;
    size_t        n = zb_devices_get_map(links, ZB_LINK_MAX, &info);
    cJSON        *o = cJSON_CreateObject();
    cJSON_AddBoolToObject(o, "scanning", info.scanning);
    cJSON_AddNumberToObject(o, "scanned_ago_s",
                            info.scanned_us ? (double)((esp_timer_get_time() - info.scanned_us) / 1000000) : -1);
    cJSON_AddNumberToObject(o, "routers_total", info.routers_total);
    cJSON_AddNumberToObject(o, "routers_failed", info.routers_failed);
    cJSON *arr = cJSON_AddArrayToObject(o, "links");
    for (size_t i = 0; i < n; i++) {
        cJSON *l = cJSON_CreateObject();
        cJSON_AddNumberToObject(l, "from", links[i].from);
        cJSON_AddNumberToObject(l, "to", links[i].to);
        cJSON_AddNumberToObject(l, "lqi", links[i].lqi);
        cJSON_AddNumberToObject(l, "relation", links[i].relation);
        cJSON_AddItemToArray(arr, l);
    }
    free(links);
    return send_json(req, 200, o);
}

static esp_err_t h_map_scan(httpd_req_t *req)
{
    REQUIRE_AUTH(req);
    if (!zigbee_running()) return send_error(req, 503, "Zigbee is not ready");
    if (zb_devices_scan_map() != ESP_OK) return send_error(req, 503, "Zigbee is busy, try again in a few seconds");
    return send_json(req, 202, cJSON_CreateObject());
}

static void restart_cb(void *arg) { esp_restart(); }

static void schedule_restart(int ms)
{
    static esp_timer_handle_t t;
    const esp_timer_create_args_t args = {.callback = restart_cb, .name = "reboot"};
    if (!t) esp_timer_create(&args, &t);
    esp_timer_stop(t);
    esp_timer_start_once(t, (uint64_t)ms * 1000);
}

/* Receive a firmware file (the request body is the .bin content), write it to the other OTA partition, then restart. */
static esp_err_t h_ota(httpd_req_t *req)
{
    REQUIRE_AUTH(req);
    if (httpd_req_get_hdr_value_len(req, "X-Requested-With") == 0) return send_error(req, 403, "Missing X-Requested-With header");
    char err[96] = "";
    if (ota_mgr_begin(req->content_len, err, sizeof(err)) != ESP_OK) return send_error(req, 400, err);
    char  *buf  = malloc(4096);
    size_t left = req->content_len;
    if (!buf) {
        ota_mgr_abort();
        return send_error(req, 500, "Out of memory");
    }
    int64_t t0       = esp_timer_get_time();
    int     timeouts = 0;
    while (left) {
        int r = httpd_req_recv(req, buf, left < 4096 ? left : 4096);
        /* Wait longer on a slow network, but give up if the sender goes away midway, otherwise the whole web server is stuck */
        if (r == HTTPD_SOCK_ERR_TIMEOUT && ++timeouts < 3) continue;
        if (r > 0) timeouts = 0;
        if (r <= 0) {
            free(buf);
            ota_mgr_abort();
            ESP_LOGW(TAG, "Connection lost while receiving firmware");
            return ESP_FAIL;
        }
        if (ota_mgr_write(buf, r, err, sizeof(err)) != ESP_OK) {
            free(buf);
            ota_mgr_abort();
            /* Drop the rest so the browser receives the error message */
            httpd_resp_set_hdr(req, "Connection", "close");
            return send_error(req, 400, err);
        }
        left -= r;
    }
    free(buf);
    if (ota_mgr_end(err, sizeof(err)) != ESP_OK) return send_error(req, 400, err);
    ESP_LOGW(TAG, "Firmware received in %lld ms, restarting to run the new image", (esp_timer_get_time() - t0) / 1000);
    schedule_restart(1000);
    return send_json(req, 200, cJSON_CreateObject());
}

static esp_err_t h_reboot(httpd_req_t *req)
{
    REQUIRE_AUTH(req);
    cJSON *in = read_json(req);
    if (!in) return ESP_OK;
    cJSON_Delete(in);
    ESP_LOGW(TAG, "Restarting on request from the web");
    schedule_restart(800);
    return send_json(req, 202, NULL);
}

/* ---------- WebSocket ---------- */
static esp_err_t h_ws(httpd_req_t *req)
{
    if (req->method == HTTP_GET) {
        /* Handshake: accept only logged-in browsers */
        if (!is_authed(req)) return ESP_FAIL;
        return ESP_OK;
    }
    /* Read and discard frames sent by the browser (unused) */
    httpd_ws_frame_t f = {0};
    if (httpd_ws_recv_frame(req, &f, 0) != ESP_OK) return ESP_FAIL;
    if (f.len && f.len < 256) {
        uint8_t buf[256];
        f.payload = buf;
        httpd_ws_recv_frame(req, &f, f.len);
    }
    return ESP_OK;
}

static void ws_broadcast_work(void *arg)
{
    char  *msg = arg;
    size_t n   = CONFIG_LWIP_MAX_SOCKETS;
    int    fds[CONFIG_LWIP_MAX_SOCKETS];
    if (httpd_get_client_list(s_server, &n, fds) == ESP_OK) {
        httpd_ws_frame_t f = {.type = HTTPD_WS_TYPE_TEXT, .payload = (uint8_t *)msg, .len = strlen(msg)};
        for (size_t i = 0; i < n; i++) {
            if (httpd_ws_get_fd_info(s_server, fds[i]) == HTTPD_WS_CLIENT_WEBSOCKET) {
                httpd_ws_send_frame_async(s_server, fds[i], &f);
            }
        }
    }
    free(msg);
}

void web_server_broadcast(const char *json)
{
    if (!s_server) return;
    char *copy = strdup(json);
    if (copy && httpd_queue_work(s_server, ws_broadcast_work, copy) != ESP_OK) free(copy);
}

static void on_wifi_change(void)
{
    cJSON *o = cJSON_CreateObject();
    cJSON_AddStringToObject(o, "type", "wifi");
    cJSON_AddItemToObject(o, "wifi", wifi_json());
    char *s = cJSON_PrintUnformatted(o);
    cJSON_Delete(o);
    if (s) {
        web_server_broadcast(s);
        free(s);
    }
}

/* ---------- UI files ---------- */
static const web_file_t *find_file(const char *uri)
{
    char path[64];
    size_t n = strcspn(uri, "?#");
    if (n >= sizeof(path)) return NULL;
    memcpy(path, uri, n);
    path[n] = 0;
    if (strcmp(path, "/") == 0) strcpy(path, "/index.html");
    for (size_t i = 0; i < web_files_count; i++) {
        if (strcmp(web_files[i].path, path) == 0) return &web_files[i];
    }
    return NULL;
}

static esp_err_t h_static(httpd_req_t *req)
{
    const web_file_t *f = find_file(req->uri);
    if (!f) {
        wifi_mgr_status_t w;
        wifi_mgr_get_status(&w);
        if (w.ap_active) {
            /* Setup WiFi: every unknown path (phones probing for a captive portal) redirects to the main page */
            httpd_resp_set_status(req, "302 Found");
            httpd_resp_set_hdr(req, "Location", "http://192.168.4.1/");
            return httpd_resp_send(req, NULL, 0);
        }
        httpd_resp_send_err(req, HTTPD_404_NOT_FOUND, "Page not found");
        return ESP_OK;
    }
    char inm[24];
    if (httpd_req_get_hdr_value_str(req, "If-None-Match", inm, sizeof(inm)) == ESP_OK && strcmp(inm, f->etag) == 0) {
        httpd_resp_set_status(req, "304 Not Modified");
        return httpd_resp_send(req, NULL, 0);
    }
    httpd_resp_set_type(req, f->mime);
    httpd_resp_set_hdr(req, "ETag", f->etag);
    httpd_resp_set_hdr(req, "Cache-Control", strncmp(f->path, "/fonts/", 7) == 0 ? "max-age=31536000" : "no-cache");
    if (f->gzip) httpd_resp_set_hdr(req, "Content-Encoding", "gzip");
    return httpd_resp_send(req, (const char *)f->data, f->len);
}

/* ---------- Startup ---------- */
esp_err_t web_server_start(void)
{
    httpd_config_t cfg   = HTTPD_DEFAULT_CONFIG();
    cfg.max_uri_handlers = 24;
    cfg.uri_match_fn     = httpd_uri_match_wildcard;
    cfg.lru_purge_enable = true;
    cfg.stack_size       = 8192;
    cfg.recv_wait_timeout = 15; /* firmware upload: slow flash erases sometimes delay socket reads */
    cfg.max_open_sockets = 8;
    ESP_RETURN_ON_ERROR(httpd_start(&s_server, &cfg), TAG, "Could not start web server");

    const httpd_uri_t uris[] = {
        {.uri = "/api/session", .method = HTTP_GET, .handler = h_session},
        {.uri = "/api/setup", .method = HTTP_POST, .handler = h_setup},
        {.uri = "/api/login", .method = HTTP_POST, .handler = h_login},
        {.uri = "/api/logout", .method = HTTP_POST, .handler = h_logout},
        {.uri = "/api/password", .method = HTTP_POST, .handler = h_password},
        {.uri = "/api/status", .method = HTTP_GET, .handler = h_status},
        {.uri = "/api/wifi/scan", .method = HTTP_GET, .handler = h_wifi_scan},
        {.uri = "/api/wifi", .method = HTTP_POST, .handler = h_wifi_set},
        {.uri = "/api/zigbee/permit", .method = HTTP_POST, .handler = h_permit},
        {.uri = "/api/reboot", .method = HTTP_POST, .handler = h_reboot},
        {.uri = "/api/ota", .method = HTTP_POST, .handler = h_ota},
        {.uri = "/api/devices", .method = HTTP_GET, .handler = h_devices},
        {.uri = "/api/devices/name", .method = HTTP_POST, .handler = h_device_name},
        {.uri = "/api/devices/onoff", .method = HTTP_POST, .handler = h_device_onoff},
        {.uri = "/api/zigbee/map", .method = HTTP_GET, .handler = h_map},
        {.uri = "/api/zigbee/frames", .method = HTTP_GET, .handler = h_frames},
        {.uri = "/api/zigbee/map/scan", .method = HTTP_POST, .handler = h_map_scan},
        {.uri = "/ws", .method = HTTP_GET, .handler = h_ws, .is_websocket = true},
        {.uri = "/*", .method = HTTP_GET, .handler = h_static},
    };
    for (size_t i = 0; i < sizeof(uris) / sizeof(uris[0]); i++) {
        ESP_ERROR_CHECK(httpd_register_uri_handler(s_server, &uris[i]));
    }

    zb_gateway_set_event_cb(web_server_broadcast);
    wifi_mgr_set_change_cb(on_wifi_change);
    ESP_LOGI(TAG, "Web server running on port 80 (%u UI files)", (unsigned)web_files_count);
    return ESP_OK;
}
