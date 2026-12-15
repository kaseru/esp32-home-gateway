/*
 * Zigbee Coordinator: lập mạng lần đầu, các lần sau dùng lại mạng cũ.
 * Dựa trên ví dụ on_off_light / zigbee_gateway của ESP Zigbee SDK 2.x.
 */

#include "esp_check.h"
#include "esp_log.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"

#include "alarm_timer.h"
#include "esp_zigbee.h"
#include "ezbee/zha.h"

#include "zb_gateway.h"

static const char *TAG = "ZB_GW";

static void bdb_commissioning_retry(alarm_timer_arg_t mode)
{
    esp_zigbee_lock_acquire(portMAX_DELAY);
    (void)ezb_bdb_start_top_level_commissioning(mode);
    esp_zigbee_lock_release();
}

static void log_network_info(const char *prefix)
{
    ezb_extpanid_t ext_panid;
    ezb_nwk_get_extended_panid(&ext_panid);
    ESP_LOGI(TAG, "%s: PAN ID 0x%04hx, Ext PAN ID 0x%016llx, kênh %d, địa chỉ 0x%04hx", prefix, ezb_nwk_get_panid(),
             ext_panid.u64, ezb_nwk_get_current_channel(), ezb_nwk_get_short_address());
}

static bool app_signal_handler(const ezb_app_signal_t *app_signal)
{
    ezb_app_signal_type_t signal_type = ezb_app_signal_get_type(app_signal);

    switch (signal_type) {
    case EZB_ZDO_SIGNAL_SKIP_STARTUP:
        ESP_LOGI(TAG, "Khởi tạo Zigbee stack");
        ezb_bdb_start_top_level_commissioning(EZB_BDB_MODE_INITIALIZATION);
        break;

    case EZB_BDB_SIGNAL_DEVICE_FIRST_START:
    case EZB_BDB_SIGNAL_DEVICE_REBOOT: {
        ezb_bdb_comm_status_t status = *((ezb_bdb_comm_status_t *)ezb_app_signal_get_params(app_signal));
        if (status != EZB_BDB_STATUS_SUCCESS) {
            ESP_LOGW(TAG, "%s lỗi (0x%02x), thử lại sau 1 giây", ezb_app_signal_to_string(signal_type), status);
            alarm_timer_schedule(bdb_commissioning_retry, EZB_BDB_MODE_INITIALIZATION, 1000);
            break;
        }
        if (ezb_bdb_is_factory_new()) {
            ESP_LOGI(TAG, "Chưa có mạng, bắt đầu lập mạng mới");
            ezb_bdb_start_top_level_commissioning(EZB_BDB_MODE_NETWORK_FORMATION);
        } else {
            /* Không tự mở ghép khi khởi động lại: chỉ mở khi người dùng yêu cầu. */
            log_network_info("Dùng lại mạng cũ");
        }
    } break;

    case EZB_BDB_SIGNAL_FORMATION: {
        ezb_bdb_comm_status_t status = *((ezb_bdb_comm_status_t *)ezb_app_signal_get_params(app_signal));
        if (status == EZB_BDB_STATUS_SUCCESS) {
            log_network_info("Đã lập mạng mới");
        } else {
            ESP_LOGW(TAG, "Lập mạng lỗi (0x%02x), thử lại sau 1 giây", status);
            alarm_timer_schedule(bdb_commissioning_retry, EZB_BDB_MODE_NETWORK_FORMATION, 1000);
        }
    } break;

    case EZB_ZDO_SIGNAL_DEVICE_ANNCE: {
        const ezb_zdo_signal_device_annce_params_t *p = ezb_app_signal_get_params(app_signal);
        ESP_LOGI(TAG, "Thiết bị vào mạng / vào lại (địa chỉ 0x%04hx)", p->short_addr);
    } break;

    case EZB_NWK_SIGNAL_PERMIT_JOIN_STATUS: {
        uint8_t duration = *(uint8_t *)ezb_app_signal_get_params(app_signal);
        if (duration) {
            ESP_LOGI(TAG, "Mở ghép thiết bị trong %d giây", duration);
        } else {
            ESP_LOGI(TAG, "Đã đóng ghép thiết bị");
        }
    } break;

    default:
        ESP_LOGI(TAG, "Tín hiệu Zigbee: %s (0x%02x)", ezb_app_signal_to_string(signal_type), signal_type);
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

    ESP_RETURN_ON_ERROR(ezb_af_device_add_endpoint_desc(dev_desc, ep_desc), TAG, "Thêm endpoint lỗi");
    ESP_RETURN_ON_ERROR(ezb_af_device_desc_register(dev_desc), TAG, "Đăng ký thiết bị lỗi");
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

    ESP_ERROR_CHECK(esp_zigbee_init(&config));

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
    BaseType_t ok = xTaskCreate(zigbee_task, "zigbee_main", 6144, NULL, 5, NULL);
    return ok == pdPASS ? ESP_OK : ESP_ERR_NO_MEM;
}
