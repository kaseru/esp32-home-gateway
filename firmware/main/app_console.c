/*
 * Console gỡ lỗi qua cổng UART. Gõ "help" để xem danh sách lệnh.
 */

#include <stdio.h>
#include <stdlib.h>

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
#include "auth.h"
#include "sys_util.h"
#include "wifi_mgr.h"
#include "zb_gateway.h"

static int cmd_version(int argc, char **argv)
{
    const esp_app_desc_t *app = esp_app_get_description();
    printf("Firmware: %s %s\n", app->project_name, app->version);
    printf("Build:    %s %s\n", app->date, app->time);
    printf("ESP-IDF:  %s\n", esp_get_idf_version());
    printf("Zigbee:   %s\n", esp_zigbee_get_version_string());
    return 0;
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
    printf("Lý do khởi động: %s (%d)\n", sys_reset_reason_str(reason), reason);
    return 0;
}

static int cmd_reboot(int argc, char **argv)
{
    printf("Khởi động lại...\n");
    esp_restart();
    return 0;
}

static int cmd_wifi(int argc, char **argv)
{
    wifi_mgr_status_t w;
    wifi_mgr_get_status(&w);
    printf("Trạng thái:   %s\n", wifi_mgr_state_str(w.state));
    printf("Mạng:         %s\n", w.ssid[0] ? w.ssid : "(chưa cài)");
    if (w.ip[0]) printf("IP:           %s  (http://%s.local)\n", w.ip, WIFI_MGR_HOSTNAME);
    if (w.state == WIFI_MGR_CONNECTED) printf("Tín hiệu:     %d dBm\n", w.rssi);
    if (w.error[0]) printf("Lỗi:          %s\n", w.error);
    printf("WiFi cài đặt: %s\n", w.ap_active ? w.ap_ssid : "tắt");
    return 0;
}

static int cmd_wifi_set(int argc, char **argv)
{
    if (argc < 2 || argc > 3) {
        printf("Cách dùng: wifi_set <tên mạng> [mật khẩu]  (tên có dấu cách thì đặt trong ngoặc kép)\n");
        return 1;
    }
    esp_err_t err = wifi_mgr_set_credentials(argv[1], argc == 3 ? argv[2] : "");
    printf(err == ESP_OK ? "Đã lưu, đang kết nối. Gõ \"wifi\" để xem kết quả.\n" : "Lỗi: %s\n", esp_err_to_name(err));
    return err == ESP_OK ? 0 : 1;
}

static int cmd_wifi_forget(int argc, char **argv)
{
    printf(wifi_mgr_in_setup_mode() ? "Đã xóa WiFi nhà.\n"
                                    : "Đã xóa WiFi nhà. Gateway khởi động lại vào chế độ cài đặt (WiFi cài đặt bật, Zigbee tạm tắt).\n");
    wifi_mgr_forget();
    return 0;
}

static int cmd_web_reset(int argc, char **argv)
{
    auth_reset();
    printf("Đã xóa mật khẩu web. Mở trang web của gateway để đặt mật khẩu mới.\n");
    return 0;
}

static int cmd_zb(int argc, char **argv)
{
    static zb_gateway_info_t z;
    zb_gateway_get_info(&z);
    static const char *states[] = {"tạm tắt (đang cài WiFi)", "đang khởi động", "đang chạy", "lỗi"};
    char ext[24];
    sys_format_eui64(z.ext_pan_id, ext, sizeof(ext));
    printf("Trạng thái:  %s\n", states[z.state]);
    printf("Kênh:        %d\n", z.channel);
    printf("PAN ID:      0x%04X\n", z.pan_id);
    printf("Ext PAN ID:  %s\n", ext);
    printf("Mở ghép:     %s", z.permit_left_s ? "" : "đang đóng\n");
    if (z.permit_left_s) printf("còn %u giây\n", z.permit_left_s);
    printf("Vừa vào mạng: %u thiết bị\n", (unsigned)z.join_count);
    for (size_t i = 0; i < z.join_count; i++) {
        sys_format_eui64(z.joins[i].ieee, ext, sizeof(ext));
        printf("  0x%04X  %s\n", z.joins[i].short_addr, ext);
    }
    return 0;
}

static int cmd_zb_permit(int argc, char **argv)
{
    int sec = argc > 1 ? atoi(argv[1]) : 180;
    if (sec < 0 || sec > 254) {
        printf("Cách dùng: zb_permit [giây 0-254], 0 để đóng ghép\n");
        return 1;
    }
    esp_err_t err = zb_gateway_permit_join((uint8_t)sec);
    printf(err == ESP_OK ? "OK\n" : "Lỗi: %s\n", esp_err_to_name(err));
    return err == ESP_OK ? 0 : 1;
}

static void register_commands(void)
{
    const esp_console_cmd_t cmds[] = {
        {.command = "version", .help = "Phiên bản firmware, ESP-IDF, Zigbee SDK", .func = cmd_version},
        {.command = "sys", .help = "Thông tin hệ thống: chip, MAC, thời gian chạy, RAM", .func = cmd_sys},
        {.command = "reboot", .help = "Khởi động lại gateway", .func = cmd_reboot},
        {.command = "wifi", .help = "Trạng thái WiFi", .func = cmd_wifi},
        {.command = "wifi_set", .help = "Đặt WiFi nhà: wifi_set <tên mạng> [mật khẩu]", .func = cmd_wifi_set},
        {.command = "wifi_forget", .help = "Xóa WiFi nhà, bật lại WiFi cài đặt", .func = cmd_wifi_forget},
        {.command = "web_reset", .help = "Xóa mật khẩu trang web (khi quên mật khẩu)", .func = cmd_web_reset},
        {.command = "zb", .help = "Thông tin mạng Zigbee", .func = cmd_zb},
        {.command = "zb_permit", .help = "Mở ghép thiết bị: zb_permit [giây], 0 để đóng", .func = cmd_zb_permit},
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
