/*
 * Admin password and web login sessions.
 * - Password: PBKDF2-HMAC-SHA256 with a random 16-byte salt, stored in NVS "auth".
 * - Sessions: up to 4 random tokens, stored in NVS so a restart does not require logging in again; expire after 30 days of non-use.
 */

#include <stdio.h>
#include <string.h>
#include <time.h>

#include "esp_check.h"
#include "esp_log.h"
#include "esp_random.h"
#include "esp_timer.h"
#include "freertos/FreeRTOS.h"
#include "freertos/semphr.h"
#include "mbedtls/md.h"
#include "mbedtls/pkcs5.h"
#include "nvs.h"

#include "auth.h"

static const char *TAG = "AUTH";

#define NVS_NS         "auth"
#define PBKDF2_ITER    2000
#define MAX_SESSIONS   4
#define SESSION_TTL_S  (30 * 24 * 3600)
#define LOCK_AFTER     5
#define LOCK_SECONDS   30

typedef struct {
    char     token[AUTH_TOKEN_LEN + 1];
    uint32_t last_used_s; /* accumulated run seconds (see uptime_total) */
} session_t;

static SemaphoreHandle_t s_lock;
static bool              s_has_pw;
static uint8_t           s_salt[16];
static uint8_t           s_hash[32];
static session_t         s_sessions[MAX_SESSIONS];
static int               s_fail;
static int64_t           s_locked_until_us;

/* Run time accumulated across boots (enough to expire sessions without a real clock). */
static uint32_t s_uptime_base_s;
static uint32_t uptime_total(void) { return s_uptime_base_s + (uint32_t)(esp_timer_get_time() / 1000000); }

static void lock(void) { xSemaphoreTake(s_lock, portMAX_DELAY); }
static void unlock(void) { xSemaphoreGive(s_lock); }

static void derive(const char *pw, const uint8_t salt[16], uint8_t out[32])
{
    mbedtls_pkcs5_pbkdf2_hmac_ext(MBEDTLS_MD_SHA256, (const unsigned char *)pw, strlen(pw), salt, 16, PBKDF2_ITER, 32,
                                  out);
}

static bool ct_equal(const uint8_t *a, const uint8_t *b, size_t n)
{
    uint8_t d = 0;
    for (size_t i = 0; i < n; i++) d |= a[i] ^ b[i];
    return d == 0;
}

static void save_sessions(void)
{
    nvs_handle_t h;
    if (nvs_open(NVS_NS, NVS_READWRITE, &h) == ESP_OK) {
        nvs_set_blob(h, "sess", s_sessions, sizeof(s_sessions));
        nvs_set_u32(h, "uptime", uptime_total());
        nvs_commit(h);
        nvs_close(h);
    }
}

esp_err_t auth_init(void)
{
    s_lock = xSemaphoreCreateMutex();
    ESP_RETURN_ON_FALSE(s_lock, ESP_ERR_NO_MEM, TAG, "Could not create mutex");
    nvs_handle_t h;
    if (nvs_open(NVS_NS, NVS_READONLY, &h) != ESP_OK) {
        return ESP_OK; /* nothing stored yet */
    }
    size_t len = sizeof(s_salt);
    size_t len2 = sizeof(s_hash);
    s_has_pw = nvs_get_blob(h, "salt", s_salt, &len) == ESP_OK && len == 16 &&
               nvs_get_blob(h, "hash", s_hash, &len2) == ESP_OK && len2 == 32;
    len = sizeof(s_sessions);
    if (nvs_get_blob(h, "sess", s_sessions, &len) != ESP_OK || len != sizeof(s_sessions)) {
        memset(s_sessions, 0, sizeof(s_sessions));
    }
    nvs_get_u32(h, "uptime", &s_uptime_base_s);
    nvs_close(h);
    ESP_LOGI(TAG, "Admin password: %s", s_has_pw ? "set" : "not set");
    return ESP_OK;
}

bool auth_has_password(void) { return s_has_pw; }

esp_err_t auth_set_password(const char *password)
{
    size_t n = strlen(password);
    ESP_RETURN_ON_FALSE(n >= AUTH_MIN_PASSWORD && n <= AUTH_MAX_PASSWORD, ESP_ERR_INVALID_ARG, TAG, "Invalid password length");
    uint8_t salt[16], hash[32];
    esp_fill_random(salt, sizeof(salt));
    derive(password, salt, hash);

    nvs_handle_t h;
    ESP_RETURN_ON_ERROR(nvs_open(NVS_NS, NVS_READWRITE, &h), TAG, "Failed to open NVS");
    esp_err_t err = nvs_set_blob(h, "salt", salt, sizeof(salt));
    if (err == ESP_OK) err = nvs_set_blob(h, "hash", hash, sizeof(hash));
    if (err == ESP_OK) err = nvs_commit(h);
    nvs_close(h);
    ESP_RETURN_ON_ERROR(err, TAG, "Failed to save password");

    lock();
    memcpy(s_salt, salt, sizeof(salt));
    memcpy(s_hash, hash, sizeof(hash));
    s_has_pw = true;
    memset(s_sessions, 0, sizeof(s_sessions));
    save_sessions();
    unlock();
    ESP_LOGI(TAG, "New admin password set");
    return ESP_OK;
}

esp_err_t auth_check_password(const char *password, uint32_t *retry_after_s)
{
    int64_t now = esp_timer_get_time();
    if (now < s_locked_until_us) {
        if (retry_after_s) *retry_after_s = (uint32_t)((s_locked_until_us - now) / 1000000) + 1;
        return ESP_ERR_INVALID_STATE;
    }
    if (!s_has_pw || !password) {
        return ESP_FAIL;
    }
    uint8_t hash[32];
    derive(password, s_salt, hash);
    if (ct_equal(hash, s_hash, 32)) {
        s_fail = 0;
        return ESP_OK;
    }
    if (++s_fail >= LOCK_AFTER) {
        s_fail            = 0;
        s_locked_until_us = now + (int64_t)LOCK_SECONDS * 1000000;
        ESP_LOGW(TAG, "Wrong password %d times, login locked for %d seconds", LOCK_AFTER, LOCK_SECONDS);
    }
    return ESP_FAIL;
}

esp_err_t auth_session_create(char *out)
{
    uint8_t rnd[AUTH_TOKEN_LEN / 2];
    esp_fill_random(rnd, sizeof(rnd));
    for (int i = 0; i < (int)sizeof(rnd); i++) {
        sprintf(out + i * 2, "%02x", rnd[i]);
    }
    lock();
    /* Replace an empty or the least recently used session */
    int slot = 0;
    for (int i = 0; i < MAX_SESSIONS; i++) {
        if (!s_sessions[i].token[0]) { slot = i; break; }
        if (s_sessions[i].last_used_s < s_sessions[slot].last_used_s) slot = i;
    }
    strlcpy(s_sessions[slot].token, out, sizeof(s_sessions[slot].token));
    s_sessions[slot].last_used_s = uptime_total();
    save_sessions();
    unlock();
    return ESP_OK;
}

bool auth_session_valid(const char *token)
{
    if (!token || strlen(token) != AUTH_TOKEN_LEN) return false;
    bool     ok  = false;
    uint32_t now = uptime_total();
    lock();
    for (int i = 0; i < MAX_SESSIONS; i++) {
        session_t *s = &s_sessions[i];
        if (s->token[0] && ct_equal((const uint8_t *)s->token, (const uint8_t *)token, AUTH_TOKEN_LEN)) {
            if (now - s->last_used_s > SESSION_TTL_S) {
                memset(s, 0, sizeof(*s));
                save_sessions();
            } else {
                /* Save the last-used time at most once an hour to reduce flash writes */
                if (now - s->last_used_s > 3600) {
                    s->last_used_s = now;
                    save_sessions();
                }
                ok = true;
            }
            break;
        }
    }
    unlock();
    return ok;
}

void auth_session_delete(const char *token)
{
    if (!token) return;
    lock();
    for (int i = 0; i < MAX_SESSIONS; i++) {
        if (s_sessions[i].token[0] && strcmp(s_sessions[i].token, token) == 0) {
            memset(&s_sessions[i], 0, sizeof(session_t));
            save_sessions();
        }
    }
    unlock();
}

esp_err_t auth_reset(void)
{
    nvs_handle_t h;
    ESP_RETURN_ON_ERROR(nvs_open(NVS_NS, NVS_READWRITE, &h), TAG, "Failed to open NVS");
    nvs_erase_all(h);
    nvs_commit(h);
    nvs_close(h);
    lock();
    s_has_pw = false;
    memset(s_sessions, 0, sizeof(s_sessions));
    unlock();
    ESP_LOGW(TAG, "Admin password cleared, open the web page to set a new one");
    return ESP_OK;
}
