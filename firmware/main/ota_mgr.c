#include <stdio.h>
#include <string.h>

#include "esp_app_desc.h"
#include "esp_app_format.h"
#include "esp_log.h"
#include "esp_ota_ops.h"
#include "esp_timer.h"

#include "ota_mgr.h"

static const char *TAG = "OTA";

#define CONFIRM_AFTER_US (60LL * 1000000)

static esp_ota_handle_t       s_handle;
static const esp_partition_t *s_target;
static size_t                 s_written, s_expected;
static bool                   s_header_checked, s_pending;
static uint8_t                s_head[sizeof(esp_image_header_t) + sizeof(esp_image_segment_header_t) + sizeof(esp_app_desc_t)];
static size_t                 s_head_len;

#define SET_ERR(...) snprintf(err, err_len, __VA_ARGS__)

static void confirm_cb(void *arg)
{
    if (esp_ota_mark_app_valid_cancel_rollback() == ESP_OK) {
        s_pending = false;
        ESP_LOGI(TAG, "New firmware is running fine, confirmed (no rollback to the old one)");
    }
}

void ota_mgr_boot_check(void)
{
    const esp_partition_t *run = esp_ota_get_running_partition();
    esp_ota_img_states_t   st;
    ESP_LOGI(TAG, "Running from partition %s", run ? run->label : "?");
    if (run && esp_ota_get_state_partition(run, &st) == ESP_OK && st == ESP_OTA_IMG_PENDING_VERIFY) {
        s_pending = true;
        ESP_LOGW(TAG, "Firmware was just updated, confirming after 60 seconds of stable running");
        static esp_timer_handle_t t;
        const esp_timer_create_args_t a = {.callback = confirm_cb, .name = "ota_ok"};
        if (esp_timer_create(&a, &t) == ESP_OK) {
            esp_timer_start_once(t, CONFIRM_AFTER_US);
        }
    }
}

const char *ota_mgr_running_label(void)
{
    const esp_partition_t *run = esp_ota_get_running_partition();
    return run ? run->label : "?";
}

bool ota_mgr_pending_verify(void) { return s_pending; }

esp_err_t ota_mgr_begin(size_t image_size, char *err, size_t err_len)
{
    if (s_target) {
        SET_ERR("Another update is in progress");
        return ESP_ERR_INVALID_STATE;
    }
    const esp_partition_t *t = esp_ota_get_next_update_partition(NULL);
    if (!t) {
        SET_ERR("No partition available for the update");
        return ESP_ERR_NOT_FOUND;
    }
    if (image_size < sizeof(s_head) || image_size > t->size) {
        SET_ERR("Invalid file (%u bytes, max %u)", (unsigned)image_size, (unsigned)t->size);
        return ESP_ERR_INVALID_SIZE;
    }
    esp_err_t e = esp_ota_begin(t, image_size, &s_handle);
    if (e != ESP_OK) {
        SET_ERR("Could not erase the partition: %s", esp_err_to_name(e));
        return e;
    }
    s_target = t;
    s_written = 0;
    s_expected = image_size;
    s_header_checked = false;
    s_head_len = 0;
    ESP_LOGI(TAG, "Receiving firmware, %u bytes, into %s", (unsigned)image_size, t->label);
    return ESP_OK;
}

/* Check the file header: firmware for this chip and this project, to avoid flashing the wrong file */
static esp_err_t check_header(char *err, size_t err_len)
{
    const esp_image_header_t *h = (const esp_image_header_t *)s_head;
    if (h->magic != ESP_IMAGE_HEADER_MAGIC) {
        SET_ERR("Not an ESP32 firmware file (app .bin)");
        return ESP_ERR_INVALID_ARG;
    }
    if (h->chip_id != CONFIG_IDF_FIRMWARE_CHIP_ID) {
        SET_ERR("Firmware is for a different chip");
        return ESP_ERR_INVALID_ARG;
    }
    const esp_app_desc_t *d = (const esp_app_desc_t *)(s_head + sizeof(esp_image_header_t) +
                                                       sizeof(esp_image_segment_header_t));
    if (d->magic_word != ESP_APP_DESC_MAGIC_WORD || strncmp(d->project_name, esp_app_get_description()->project_name,
                                                            sizeof(d->project_name)) != 0) {
        SET_ERR("File is not Zigbee Gateway firmware");
        return ESP_ERR_INVALID_ARG;
    }
    ESP_LOGI(TAG, "New firmware: version %.32s, build %.16s %.16s", d->version, d->date, d->time);
    return ESP_OK;
}

esp_err_t ota_mgr_write(const void *data, size_t len, char *err, size_t err_len)
{
    if (!s_target) {
        SET_ERR("Update not started");
        return ESP_ERR_INVALID_STATE;
    }
    if (!s_header_checked) {
        size_t n = len < sizeof(s_head) - s_head_len ? len : sizeof(s_head) - s_head_len;
        memcpy(s_head + s_head_len, data, n);
        s_head_len += n;
        if (s_head_len == sizeof(s_head)) {
            esp_err_t e = check_header(err, err_len);
            if (e != ESP_OK) {
                return e;
            }
            s_header_checked = true;
        }
    }
    esp_err_t e = esp_ota_write(s_handle, data, len);
    if (e != ESP_OK) {
        SET_ERR("Flash write failed: %s", esp_err_to_name(e));
        return e;
    }
    s_written += len;
    return ESP_OK;
}

esp_err_t ota_mgr_end(char *err, size_t err_len)
{
    if (!s_target) {
        SET_ERR("Update not started");
        return ESP_ERR_INVALID_STATE;
    }
    if (s_written != s_expected || !s_header_checked) {
        SET_ERR("Incomplete upload (%u/%u bytes)", (unsigned)s_written, (unsigned)s_expected);
        ota_mgr_abort();
        return ESP_ERR_INVALID_SIZE;
    }
    esp_err_t e = esp_ota_end(s_handle); /* verifies the checksum / SHA256 of the whole file */
    if (e == ESP_OK) {
        e = esp_ota_set_boot_partition(s_target);
    }
    if (e != ESP_OK) {
        SET_ERR(e == ESP_ERR_OTA_VALIDATE_FAILED ? "Corrupted firmware file (checksum mismatch)" : "Could not activate the new firmware: %s",
                esp_err_to_name(e));
        s_target = NULL;
        return e;
    }
    ESP_LOGI(TAG, "Firmware fully received, next boot will run from %s", s_target->label);
    s_target = NULL;
    return ESP_OK;
}

void ota_mgr_abort(void)
{
    if (s_target) {
        esp_ota_abort(s_handle);
        s_target = NULL;
        ESP_LOGW(TAG, "Firmware update aborted");
    }
}
