/*
 * Zigbee Coordinator: forms the network on first boot, reuses the existing network afterwards.
 * Based on the on_off_light / zigbee_gateway examples of ESP Zigbee SDK 2.x.
 */

#include <stdio.h>
#include <string.h>

#include "esp_check.h"
#include "esp_log.h"
#include "esp_timer.h"
#include "freertos/FreeRTOS.h"
#include "freertos/semphr.h"
#include "freertos/task.h"

#include "alarm_timer.h"
#include "esp_zigbee.h"
#include "ezbee/zha.h"

#include "sys_util.h"
#include "zb_devices.h"
#include "zb_gateway.h"

static const char *TAG = "ZB_GW";

/* Info shared with other tasks (web, console), protected by a mutex. */
static SemaphoreHandle_t     s_lock;
static zb_gateway_info_t     s_info;
static int64_t               s_permit_deadline_us;
static zb_gateway_event_cb_t s_event_cb;

static void info_lock(void) { xSemaphoreTake(s_lock, portMAX_DELAY); }
static void info_unlock(void) { xSemaphoreGive(s_lock); }

void zb_gateway_emit(const char *json)
{
    zb_gateway_event_cb_t cb = s_event_cb;
    if (cb) {
        cb(json);
    }
}

static void bdb_commissioning_retry(alarm_timer_arg_t mode)
{
    esp_zigbee_lock_acquire(portMAX_DELAY);
    (void)ezb_bdb_start_top_level_commissioning(mode);
    esp_zigbee_lock_release();
}

/* Called in the Zigbee task: copy network parameters into s_info. */
static void update_network_info(const char *prefix)
{
    ezb_extpanid_t ext_panid;
    ezb_nwk_get_extended_panid(&ext_panid);

    info_lock();
    s_info.state      = ZB_GATEWAY_RUNNING;
    s_info.channel    = ezb_nwk_get_current_channel();
    s_info.pan_id     = ezb_nwk_get_panid();
    s_info.short_addr = ezb_nwk_get_short_address();
    memcpy(s_info.ext_pan_id, ext_panid.u8, 8);
    info_unlock();

    zb_devices_on_network_ready();
    ESP_LOGI(TAG, "%s: PAN ID 0x%04hx, Ext PAN ID 0x%016llx, channel %d, address 0x%04hx", prefix, s_info.pan_id,
             ext_panid.u64, s_info.channel, s_info.short_addr);
}

static void record_join(uint16_t short_addr, const uint8_t ieee[8])
{
    info_lock();
    size_t n = s_info.join_count;
    /* Drop the old entry with the same address, insert the new one at the front */
    for (size_t i = 0; i < n; i++) {
        if (s_info.joins[i].short_addr == short_addr) {
            memmove(&s_info.joins[i], &s_info.joins[i + 1], (n - i - 1) * sizeof(zb_gateway_join_t));
            n--;
            break;
        }
    }
    if (n == ZB_GATEWAY_RECENT_JOINS) {
        n--;
    }
    memmove(&s_info.joins[1], &s_info.joins[0], n * sizeof(zb_gateway_join_t));
    s_info.joins[0].short_addr = short_addr;
    memcpy(s_info.joins[0].ieee, ieee, 8);
    s_info.joins[0].time_us = esp_timer_get_time();
    s_info.join_count       = n + 1;
    info_unlock();

    char ieee_str[24];
    sys_format_eui64(ieee, ieee_str, sizeof(ieee_str));
    char json[128];
    snprintf(json, sizeof(json), "{\"type\":\"device_joined\",\"short_addr\":%u,\"ieee\":\"%s\"}", short_addr, ieee_str);
    zb_gateway_emit(json);
}

static void record_permit(uint8_t duration)
{
    info_lock();
    if (duration) {
        s_permit_deadline_us  = esp_timer_get_time() + (int64_t)duration * 1000000;
        s_info.permit_total_s = duration;
    } else {
        s_permit_deadline_us = 0;
    }
    uint16_t total = s_info.permit_total_s;
    info_unlock();

    char json[80];
    snprintf(json, sizeof(json), "{\"type\":\"permit_join\",\"seconds\":%u,\"total\":%u}", duration, total);
    zb_gateway_emit(json);
}

static bool app_signal_handler(const ezb_app_signal_t *app_signal)
{
    ezb_app_signal_type_t signal_type = ezb_app_signal_get_type(app_signal);

    switch (signal_type) {
    case EZB_ZDO_SIGNAL_SKIP_STARTUP:
        ESP_LOGI(TAG, "Initializing Zigbee stack");
        ezb_bdb_start_top_level_commissioning(EZB_BDB_MODE_INITIALIZATION);
        break;

    case EZB_BDB_SIGNAL_DEVICE_FIRST_START:
    case EZB_BDB_SIGNAL_DEVICE_REBOOT: {
        ezb_bdb_comm_status_t status = *((ezb_bdb_comm_status_t *)ezb_app_signal_get_params(app_signal));
        if (status != EZB_BDB_STATUS_SUCCESS) {
            ESP_LOGW(TAG, "%s failed (0x%02x), retrying in 1 second", ezb_app_signal_to_string(signal_type), status);
            alarm_timer_schedule(bdb_commissioning_retry, EZB_BDB_MODE_INITIALIZATION, 1000);
            break;
        }
        if (ezb_bdb_is_factory_new()) {
            ESP_LOGI(TAG, "No network yet, forming a new network");
            ezb_bdb_start_top_level_commissioning(EZB_BDB_MODE_NETWORK_FORMATION);
        } else {
            /* Do not open pairing automatically on restart: only when the user asks. */
            update_network_info("Reusing existing network");
        }
    } break;

    case EZB_BDB_SIGNAL_FORMATION: {
        ezb_bdb_comm_status_t status = *((ezb_bdb_comm_status_t *)ezb_app_signal_get_params(app_signal));
        if (status == EZB_BDB_STATUS_SUCCESS) {
            update_network_info("New network formed");
        } else {
            ESP_LOGW(TAG, "Network formation failed (0x%02x), retrying in 1 second", status);
            alarm_timer_schedule(bdb_commissioning_retry, EZB_BDB_MODE_NETWORK_FORMATION, 1000);
        }
    } break;

    case EZB_ZDO_SIGNAL_DEVICE_ANNCE: {
        const ezb_zdo_signal_device_annce_params_t *p = ezb_app_signal_get_params(app_signal);
        ESP_LOGI(TAG, "Device joined / rejoined (address 0x%04hx, IEEE 0x%016llx)", p->short_addr,
                 p->device_addr.u64);
        record_join(p->short_addr, p->device_addr.u8);
        zb_devices_on_announce(p->short_addr, p->device_addr.u8);
    } break;

    case EZB_NWK_SIGNAL_PERMIT_JOIN_STATUS: {
        uint8_t duration = *(uint8_t *)ezb_app_signal_get_params(app_signal);
        if (duration) {
            ESP_LOGI(TAG, "Device pairing open for %d seconds", duration);
        } else {
            ESP_LOGI(TAG, "Device pairing closed");
        }
        record_permit(duration);
    } break;

    default:
        ESP_LOGI(TAG, "Zigbee signal: %s (0x%02x)", ezb_app_signal_to_string(signal_type), signal_type);
        break;
    }
    return true;
}

static esp_err_t create_gateway_endpoint(void)
{
    ezb_af_device_desc_t            dev_desc = ezb_af_create_device_desc();
    ezb_zha_custom_gateway_config_t gw_cfg   = EZB_ZHA_CUSTOM_GATEWAY_CONFIG();
    ezb_af_ep_desc_t                ep_desc  = ezb_zha_create_custom_gateway(ZB_GATEWAY_EP_ID, &gw_cfg);

    ezb_zcl_cluster_desc_t basic_desc = ezb_af_endpoint_get_cluster_desc(ep_desc, EZB_ZCL_CLUSTER_ID_BASIC,
                                                                         EZB_ZCL_CLUSTER_SERVER);
    ezb_zcl_basic_cluster_desc_add_attr(basic_desc, EZB_ZCL_ATTR_BASIC_MANUFACTURER_NAME_ID,
                                        (void *)ZB_GATEWAY_MANUFACTURER_NAME);
    ezb_zcl_basic_cluster_desc_add_attr(basic_desc, EZB_ZCL_ATTR_BASIC_MODEL_IDENTIFIER_ID,
                                        (void *)ZB_GATEWAY_MODEL_IDENTIFIER);

    ESP_RETURN_ON_ERROR(ezb_af_device_add_endpoint_desc(dev_desc, ep_desc), TAG, "Failed to add endpoint");
    ESP_RETURN_ON_ERROR(ezb_af_device_desc_register(dev_desc), TAG, "Failed to register device");
    return ESP_OK;
}

static void zigbee_task(void *arg)
{
    esp_zigbee_config_t config = {
        .device_config =
            {
                .device_type         = EZB_NWK_DEVICE_TYPE_COORDINATOR,
                .install_code_policy = false,
                .zczr_config         = {.max_children = ZB_GATEWAY_MAX_CHILDREN},
            },
        .platform_config =
            {
                .storage_partition_name = ZB_GATEWAY_STORAGE_PARTITION,
                .radio_config           = {.radio_mode = ESP_ZIGBEE_RADIO_MODE_NATIVE},
            },
    };

    if (esp_zigbee_init(&config) != ESP_OK) {
        ESP_LOGE(TAG, "Zigbee initialization failed");
        s_info.state = ZB_GATEWAY_ERROR;
        vTaskDelete(NULL);
    }

    ezb_aps_secur_enable_distributed_security(false);
    ESP_ERROR_CHECK(ezb_bdb_set_primary_channel_set(1U << CONFIG_ZB_EXAMPLE_PRIMARY_CHANNEL));
    ESP_ERROR_CHECK(ezb_bdb_set_secondary_channel_set(CONFIG_ZB_EXAMPLE_SECONDARY_CHANNEL_MASK));
    ESP_ERROR_CHECK(ezb_app_signal_add_handler(app_signal_handler));

    ESP_ERROR_CHECK(create_gateway_endpoint());

    ESP_ERROR_CHECK(esp_zigbee_start(false));
    esp_zigbee_launch_mainloop();

    esp_zigbee_deinit();
    vTaskDelete(NULL);
}

esp_err_t zb_gateway_start(void)
{
    s_lock = xSemaphoreCreateMutex();
    ESP_RETURN_ON_FALSE(s_lock, ESP_ERR_NO_MEM, TAG, "Could not create mutex");
    s_info.state          = ZB_GATEWAY_STARTING;
    s_info.permit_total_s = 180;
    BaseType_t ok         = xTaskCreate(zigbee_task, "zigbee_main", 6144, NULL, 5, NULL);
    return ok == pdPASS ? ESP_OK : ESP_ERR_NO_MEM;
}

void zb_gateway_get_info(zb_gateway_info_t *out)
{
    if (!s_lock) { /* not started yet */
        *out = s_info;
        return;
    }
    info_lock();
    *out = s_info;
    int64_t left_us = s_permit_deadline_us - esp_timer_get_time();
    info_unlock();
    out->permit_left_s = left_us > 0 ? (uint16_t)((left_us + 500000) / 1000000) : 0;
}

esp_err_t zb_gateway_permit_join(uint8_t seconds)
{
    ESP_RETURN_ON_FALSE(s_info.state == ZB_GATEWAY_RUNNING, ESP_ERR_INVALID_STATE, TAG, "Zigbee not running");
    ESP_RETURN_ON_FALSE(esp_zigbee_lock_acquire(pdMS_TO_TICKS(2000)), ESP_ERR_TIMEOUT, TAG, "Zigbee busy");
    ezb_err_t err = seconds ? ezb_bdb_open_network(seconds) : ezb_bdb_close_network();
    esp_zigbee_lock_release();
    if (err != EZB_ERR_NONE) {
        ESP_LOGE(TAG, "%s pairing failed (0x%04x)", seconds ? "Opening" : "Closing", err);
        return ESP_FAIL;
    }
    /* Update right away, without waiting for the stack signal, so the API returns the correct state */
    info_lock();
    s_permit_deadline_us = seconds ? esp_timer_get_time() + (int64_t)seconds * 1000000 : 0;
    if (seconds) {
        s_info.permit_total_s = seconds;
    }
    info_unlock();
    return ESP_OK;
}

void zb_gateway_set_event_cb(zb_gateway_event_cb_t cb)
{
    s_event_cb = cb;
}
