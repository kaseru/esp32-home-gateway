#include "esp_app_desc.h"
#include "esp_log.h"
#include "nvs_flash.h"

#include "app_console.h"
#include "auth.h"
#include "web_server.h"
#include "hw_mon.h"
#include "ota_mgr.h"
#include "zb_devices.h"
#include "wifi_mgr.h"
#include "zb_gateway.h"

static const char *TAG = "MAIN";

static void init_nvs(void)
{
    esp_err_t err = nvs_flash_init();
    if (err == ESP_ERR_NVS_NO_FREE_PAGES || err == ESP_ERR_NVS_NEW_VERSION_FOUND) {
        ESP_LOGW(TAG, "NVS corrupted or a different version, erasing and reinitializing");
        ESP_ERROR_CHECK(nvs_flash_erase());
        err = nvs_flash_init();
    }
    ESP_ERROR_CHECK(err);
}

void app_main(void)
{
    const esp_app_desc_t *app = esp_app_get_description();
    ESP_LOGI(TAG, "Zigbee Gateway version %s (build %s %s)", app->version, app->date, app->time);

    ota_mgr_boot_check();
    init_nvs();
    ESP_ERROR_CHECK(auth_init());
    ESP_ERROR_CHECK(zb_devices_init());
    hw_mon_start();
    ESP_ERROR_CHECK(wifi_mgr_start());
    ESP_ERROR_CHECK(web_server_start());
    ESP_ERROR_CHECK(app_console_start());

    /* While Zigbee runs, phones cannot join the setup WiFi, so wait until WiFi setup is done before starting it */
    wifi_mgr_wait_setup_done();
    ESP_ERROR_CHECK(zb_gateway_start());
}
