#pragma once

#include <stddef.h>
#include <stdint.h>

#include "esp_system.h"

/* Lý do khởi động gần nhất, bằng tiếng Việt. */
const char *sys_reset_reason_str(esp_reset_reason_t r);

/* Định dạng 8 byte địa chỉ (little-endian như Zigbee lưu) thành "aa:bb:...", byte cao trước. */
void sys_format_eui64(const uint8_t le[8], char *out, size_t out_len);
