/*
 * Debug console on the UART port. Type "help" for the list of commands.
 */

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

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
#include "zb_devices.h"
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
    printf("Uptime:     %lldd %02lld:%02lld:%02lld\n", uptime_s / 86400, (uptime_s / 3600) % 24, (uptime_s / 60) % 60,
           uptime_s % 60);
    printf("Free RAM:   %u bytes (lowest ever: %u bytes)\n", (unsigned)esp_get_free_heap_size(),
           (unsigned)esp_get_minimum_free_heap_size());
    printf("Largest block: %u bytes\n", (unsigned)heap_caps_get_largest_free_block(MALLOC_CAP_DEFAULT));
    esp_reset_reason_t reason = esp_reset_reason();
    printf("Reset reason: %s (%d)\n", sys_reset_reason_str(reason), reason);
    return 0;
}

static int cmd_reboot(int argc, char **argv)
{
    printf("Restarting...\n");
    esp_restart();
    return 0;
}

static int cmd_wifi(int argc, char **argv)
{
    wifi_mgr_status_t w;
    wifi_mgr_get_status(&w);
    printf("State:        %s\n", wifi_mgr_state_str(w.state));
    printf("Network:      %s\n", w.ssid[0] ? w.ssid : "(not set)");
    if (w.ip[0]) printf("IP:           %s  (http://%s.local)\n", w.ip, WIFI_MGR_HOSTNAME);
    if (w.state == WIFI_MGR_CONNECTED) printf("Signal:       %d dBm\n", w.rssi);
    if (w.error[0]) printf("Error:        %s\n", w.error);
    printf("Setup WiFi:   %s\n", w.ap_active ? w.ap_ssid : "off");
    return 0;
}

static int cmd_wifi_set(int argc, char **argv)
{
    if (argc < 2 || argc > 3) {
        printf("Usage: wifi_set <network name> [password]  (quote names that contain spaces)\n");
        return 1;
    }
    esp_err_t err = wifi_mgr_set_credentials(argv[1], argc == 3 ? argv[2] : "");
    printf(err == ESP_OK ? "Saved, connecting. Type \"wifi\" to see the result.\n" : "Error: %s\n", esp_err_to_name(err));
    return err == ESP_OK ? 0 : 1;
}

static int cmd_wifi_forget(int argc, char **argv)
{
    printf(wifi_mgr_in_setup_mode() ? "Home WiFi cleared.\n"
                                    : "Home WiFi cleared. The gateway restarts into setup mode (setup WiFi on, Zigbee paused).\n");
    wifi_mgr_forget();
    return 0;
}

static int cmd_web_reset(int argc, char **argv)
{
    auth_reset();
    printf("Web password cleared. Open the gateway's web page to set a new password.\n");
    return 0;
}

static int cmd_zb(int argc, char **argv)
{
    static zb_gateway_info_t z;
    zb_gateway_get_info(&z);
    static const char *states[] = {"paused (WiFi setup)", "starting", "running", "error"};
    char ext[24];
    sys_format_eui64(z.ext_pan_id, ext, sizeof(ext));
    printf("State:       %s\n", states[z.state]);
    printf("Channel:     %d\n", z.channel);
    printf("PAN ID:      0x%04X\n", z.pan_id);
    printf("Ext PAN ID:  %s\n", ext);
    printf("Permit join: %s", z.permit_left_s ? "" : "closed\n");
    if (z.permit_left_s) printf("%u seconds left\n", z.permit_left_s);
    printf("Just joined: %u devices\n", (unsigned)z.join_count);
    for (size_t i = 0; i < z.join_count; i++) {
        sys_format_eui64(z.joins[i].ieee, ext, sizeof(ext));
        printf("  0x%04X  %s\n", z.joins[i].short_addr, ext);
    }
    return 0;
}

static int cmd_zb_dev(int argc, char **argv)
{
    zb_device_t *devs = malloc(ZB_DEV_MAX * sizeof(zb_device_t));
    if (!devs) return 1;
    size_t  n   = zb_devices_snapshot(devs, ZB_DEV_MAX);
    int64_t now = esp_timer_get_time();
    printf("%u devices\n", (unsigned)n);
    for (size_t i = 0; i < n; i++) {
        const zb_device_t *d = &devs[i];
        char ieee[24];
        sys_format_eui64(d->ieee, ieee, sizeof(ieee));
        printf("0x%04X %s %-10s manuf=\"%s\" model=\"%s\" name=\"%s\" power=%d interviewed=%s(%d tries)", d->short_addr, ieee,
               zb_dev_type_str(d->type), d->manufacturer, d->model, d->name, d->power_source == 0xFF ? -1 : d->power_source,
               d->interviewed ? "yes" : "no", d->interview_tries);
        if (d->has_signal) printf(" lqi=%u", d->lqi);
        if (d->has_rssi) printf(" rssi=%d", d->rssi);
        if (d->parent != 0xFFFF) printf(" parent=0x%04X", d->parent);
        if (d->last_seen_us) printf(" seen %llds ago", (now - d->last_seen_us) / 1000000);
        printf("\n");
    }
    free(devs);
    return 0;
}

static int cmd_zb_map(int argc, char **argv)
{
    if (argc > 1 && strcmp(argv[1], "scan") == 0) {
        esp_err_t err = zb_devices_scan_map();
        printf(err == ESP_OK ? "Scanning, run zb_map in a few seconds to view\n" : "Error: %s\n", esp_err_to_name(err));
        return err == ESP_OK ? 0 : 1;
    }
    zb_link_t *links = malloc(ZB_LINK_MAX * sizeof(zb_link_t));
    if (!links) return 1;
    zb_map_info_t info;
    size_t        n = zb_devices_get_map(links, ZB_LINK_MAX, &info);
    printf("%s, %u routers, %u not responding, %u links\n", info.scanning ? "Scanning" : "Scanned", info.routers_total,
           info.routers_failed, (unsigned)n);
    static const char *rel[] = {"parent", "child", "sibling", "other"};
    for (size_t i = 0; i < n; i++) {
        printf("0x%04X hears 0x%04X: lqi=%3u (%s)\n", links[i].from, links[i].to, links[i].lqi,
               links[i].relation < 4 ? rel[links[i].relation] : "?");
    }
    free(links);
    return 0;
}

static int cmd_zb_permit(int argc, char **argv)
{
    int sec = argc > 1 ? atoi(argv[1]) : 180;
    if (sec < 0 || sec > 254) {
        printf("Usage: zb_permit [seconds 0-254], 0 to close pairing\n");
        return 1;
    }
    esp_err_t err = zb_gateway_permit_join((uint8_t)sec);
    printf(err == ESP_OK ? "OK\n" : "Error: %s\n", esp_err_to_name(err));
    return err == ESP_OK ? 0 : 1;
}

static void register_commands(void)
{
    const esp_console_cmd_t cmds[] = {
        {.command = "version", .help = "Firmware, ESP-IDF and Zigbee SDK versions", .func = cmd_version},
        {.command = "sys", .help = "System info: chip, MAC, uptime, RAM", .func = cmd_sys},
        {.command = "reboot", .help = "Restart the gateway", .func = cmd_reboot},
        {.command = "wifi", .help = "WiFi status", .func = cmd_wifi},
        {.command = "wifi_set", .help = "Set home WiFi: wifi_set <network name> [password]", .func = cmd_wifi_set},
        {.command = "wifi_forget", .help = "Forget home WiFi, turn the setup WiFi back on", .func = cmd_wifi_forget},
        {.command = "web_reset", .help = "Clear the web page password (if forgotten)", .func = cmd_web_reset},
        {.command = "zb", .help = "Zigbee network info", .func = cmd_zb},
        {.command = "zb_dev", .help = "Zigbee device list", .func = cmd_zb_dev},
        {.command = "zb_map", .help = "Signal map: zb_map (view), zb_map scan (rescan)", .func = cmd_zb_map},
        {.command = "zb_permit", .help = "Permit device pairing: zb_permit [seconds], 0 to close", .func = cmd_zb_permit},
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
