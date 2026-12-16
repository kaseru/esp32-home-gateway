#include <stdio.h>

#include "sys_util.h"

const char *sys_reset_reason_str(esp_reset_reason_t r)
{
    switch (r) {
    case ESP_RST_POWERON: return "Power on";
    case ESP_RST_SW: return "Software restart";
    case ESP_RST_PANIC: return "Crash";
    case ESP_RST_INT_WDT:
    case ESP_RST_TASK_WDT:
    case ESP_RST_WDT: return "Watchdog";
    case ESP_RST_BROWNOUT: return "Brownout";
    case ESP_RST_EXT: return "Reset button";
    case ESP_RST_USB: return "USB";
    case ESP_RST_DEEPSLEEP: return "Wake from deep sleep";
    default: return "Other";
    }
}

void sys_format_eui64(const uint8_t le[8], char *out, size_t out_len)
{
    snprintf(out, out_len, "%02x:%02x:%02x:%02x:%02x:%02x:%02x:%02x", le[7], le[6], le[5], le[4], le[3], le[2], le[1],
             le[0]);
}
