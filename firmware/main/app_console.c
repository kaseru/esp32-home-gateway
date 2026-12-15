/*
 * Console gỡ lỗi qua cổng UART. Gõ "help" để xem danh sách lệnh.
 */

#include <stdio.h>

#include "esp_app_desc.h"
#include "esp_chip_info.h"
#include "esp_console.h"
#include "esp_heap_caps.h"
#include "esp_idf_version.h"
#include "esp_mac.h"
#include "esp_system.h"
#include "esp_timer.h"
#include "esp_zigbee_version.h"

#include "app_console.h"

static int cmd_version(int argc, char **argv)
{
    const esp_app_desc_t *app = esp_app_get_description();
    printf("Firmware: %s %s\n", app->project_name, app->version);
    printf("Build:    %s %s\n", app->date, app->time);
    printf("ESP-IDF:  %s\n", esp_get_idf_version());
    printf("Zigbee:   %s\n", esp_zigbee_get_version_string());
    return 0;
}

static const char *reset_reason_str(esp_reset_reason_t r)
{
    switch (r) {
    case ESP_RST_POWERON: return "cắm điện";
    case ESP_RST_SW: return "khởi động lại bằng lệnh";
    case ESP_RST_PANIC: return "lỗi crash";
    case ESP_RST_INT_WDT:
    case ESP_RST_TASK_WDT:
    case ESP_RST_WDT: return "watchdog (treo)";
    case ESP_RST_BROWNOUT: return "sụt nguồn";
    case ESP_RST_EXT: return "nút reset";
    default: return "khác";
    }
}

static int cmd_sys(int argc, char **argv)
{
    esp_chip_info_t chip;
    esp_chip_info(&chip);
    uint8_t mac[6];
    esp_read_mac(mac, ESP_MAC_BASE);
    int64_t uptime_s = esp_timer_get_time() / 1000000;

    printf("Chip:       ESP32-C6 rev v%d.%d\n", chip.revision / 100, chip.revision % 100);
    printf("MAC:        %02x:%02x:%02x:%02x:%02x:%02x\n", mac[0], mac[1], mac[2], mac[3], mac[4], mac[5]);
    printf("Chạy được:  %lldd %02lld:%02lld:%02lld\n", uptime_s / 86400, (uptime_s / 3600) % 24, (uptime_s / 60) % 60,
           uptime_s % 60);
    printf("RAM trống:  %u byte (thấp nhất từng có: %u byte)\n", (unsigned)esp_get_free_heap_size(),
           (unsigned)esp_get_minimum_free_heap_size());
    printf("Khối lớn nhất: %u byte\n", (unsigned)heap_caps_get_largest_free_block(MALLOC_CAP_DEFAULT));
    esp_reset_reason_t reason = esp_reset_reason();
    printf("Lý do khởi động: %s (%d)\n", reset_reason_str(reason), reason);
    return 0;
}

static int cmd_reboot(int argc, char **argv)
{
    printf("Khởi động lại...\n");
    esp_restart();
    return 0;
}

static void register_commands(void)
{
    const esp_console_cmd_t cmds[] = {
        {.command = "version", .help = "Phiên bản firmware, ESP-IDF, Zigbee SDK", .func = cmd_version},
        {.command = "sys", .help = "Thông tin hệ thống: chip, MAC, thời gian chạy, RAM", .func = cmd_sys},
        {.command = "reboot", .help = "Khởi động lại gateway", .func = cmd_reboot},
    };
    for (size_t i = 0; i < sizeof(cmds) / sizeof(cmds[0]); i++) {
        ESP_ERROR_CHECK(esp_console_cmd_register(&cmds[i]));
    }
}

esp_err_t app_console_start(void)
{
    esp_console_repl_t       *repl     = NULL;
    esp_console_repl_config_t repl_cfg = ESP_CONSOLE_REPL_CONFIG_DEFAULT();
    repl_cfg.prompt                    = "zgw>";
    repl_cfg.max_cmdline_length        = 256;

    esp_console_dev_uart_config_t uart_cfg = ESP_CONSOLE_DEV_UART_CONFIG_DEFAULT();
    ESP_ERROR_CHECK(esp_console_new_repl_uart(&uart_cfg, &repl_cfg, &repl));

    ESP_ERROR_CHECK(esp_console_register_help_command());
    register_commands();

    return esp_console_start_repl(repl);
}
