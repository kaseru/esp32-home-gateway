#pragma once

#include <stddef.h>
#include <stdint.h>

#include "esp_system.h"

/* Reason for the last reset, as readable text. */
const char *sys_reset_reason_str(esp_reset_reason_t r);

/* Format an 8-byte address (little-endian, as Zigbee stores it) as "aa:bb:...", most significant byte first. */
void sys_format_eui64(const uint8_t le[8], char *out, size_t out_len);
