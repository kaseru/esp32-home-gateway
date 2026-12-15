#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "esp_err.h"

/* Endpoint của gateway. Dùng endpoint 1 vì thiết bị Tuya và phần lớn thiết bị khác mặc định báo cáo về endpoint 1 của coordinator. */
#define ZB_GATEWAY_EP_ID (1)

/* Số thiết bị con kết nối trực tiếp tối đa (không tính thiết bị nối qua router khác). */
#define ZB_GATEWAY_MAX_CHILDREN (32)

/* Zigbee lưu dữ liệu mạng trong phân vùng NVS này. */
#define ZB_GATEWAY_STORAGE_PARTITION "nvs"

#define ZB_GATEWAY_MANUFACTURER_NAME "\x05" "DG-lx"
#define ZB_GATEWAY_MODEL_IDENTIFIER  "\x0b" "C6-ZGW-0001"

/* Số thiết bị vừa vào mạng được nhớ (trong RAM, mất khi khởi động lại). */
#define ZB_GATEWAY_RECENT_JOINS (16)

typedef enum {
    ZB_GATEWAY_OFF = 0, /* chưa bật (đang ở chế độ cài WiFi) */
    ZB_GATEWAY_STARTING,
    ZB_GATEWAY_RUNNING,
    ZB_GATEWAY_ERROR,
} zb_gateway_state_t;

typedef struct {
    uint16_t short_addr;
    uint8_t  ieee[8]; /* little-endian, toàn 0 nếu chưa biết */
    int64_t  time_us; /* esp_timer_get_time() lúc vào mạng */
} zb_gateway_join_t;

typedef struct {
    zb_gateway_state_t state;
    uint8_t            channel;
    uint16_t           pan_id;
    uint8_t            ext_pan_id[8]; /* little-endian */
    uint16_t           short_addr;
    uint16_t           permit_left_s;
    uint16_t           permit_total_s;
    size_t             join_count;
    zb_gateway_join_t  joins[ZB_GATEWAY_RECENT_JOINS]; /* mới nhất trước */
} zb_gateway_info_t;

/* Hàm nhận sự kiện dạng JSON (gọi từ task Zigbee, phải xử lý nhanh). */
typedef void (*zb_gateway_event_cb_t)(const char *json);

/* Khởi động Zigbee stack ở vai trò Coordinator trong một task riêng. */
esp_err_t zb_gateway_start(void);

/* Đọc thông tin mạng hiện tại (an toàn khi gọi từ task khác, kể cả trước khi start). */
void zb_gateway_get_info(zb_gateway_info_t *out);

/* Mở ghép thiết bị trong `seconds` giây (tối đa 254), 0 để đóng. */
esp_err_t zb_gateway_permit_join(uint8_t seconds);

void zb_gateway_set_event_cb(zb_gateway_event_cb_t cb);

/* Gửi sự kiện JSON tới web (dùng nội bộ cho các module Zigbee). */
void zb_gateway_emit(const char *json);
