#include <stdio.h>

#include "sys_util.h"

const char *sys_reset_reason_str(esp_reset_reason_t r)
{
    switch (r) {
    case ESP_RST_POWERON: return "Cắm điện";
    case ESP_RST_SW: return "Khởi động lại bằng lệnh";
    case ESP_RST_PANIC: return "Lỗi crash";
    case ESP_RST_INT_WDT:
    case ESP_RST_TASK_WDT:
    case ESP_RST_WDT: return "Watchdog (treo)";
    case ESP_RST_BROWNOUT: return "Sụt nguồn";
    case ESP_RST_EXT: return "Nút reset";
    case ESP_RST_USB: return "Cổng USB";
    case ESP_RST_DEEPSLEEP: return "Thức dậy từ ngủ sâu";
    default: return "Khác";
    }
}

void sys_format_eui64(const uint8_t le[8], char *out, size_t out_len)
{
    snprintf(out, out_len, "%02x:%02x:%02x:%02x:%02x:%02x:%02x:%02x", le[7], le[6], le[5], le[4], le[3], le[2], le[1],
             le[0]);
}
