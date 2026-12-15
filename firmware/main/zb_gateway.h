#pragma once

#include "esp_err.h"

/* Endpoint của gateway. Dùng endpoint 1 vì thiết bị Tuya và phần lớn thiết bị khác mặc định báo cáo về endpoint 1 của coordinator. */
#define ZB_GATEWAY_EP_ID (1)

/* Số thiết bị con kết nối trực tiếp tối đa (không tính thiết bị nối qua router khác). */
#define ZB_GATEWAY_MAX_CHILDREN (32)

/* Zigbee lưu dữ liệu mạng trong phân vùng NVS này. */
#define ZB_GATEWAY_STORAGE_PARTITION "nvs"

#define ZB_GATEWAY_MANUFACTURER_NAME "\x05" "DG-lx"
#define ZB_GATEWAY_MODEL_IDENTIFIER  "\x0b" "C6-ZGW-0001"

/* Khởi động Zigbee stack ở vai trò Coordinator trong một task riêng. */
esp_err_t zb_gateway_start(void);
