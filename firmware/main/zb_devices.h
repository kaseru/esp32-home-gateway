#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "esp_err.h"

/* Danh sách thiết bị trong mạng và bản đồ sóng (ai nghe thấy ai, mạnh hay yếu). */

#define ZB_DEV_MAX  40  /* số thiết bị nhớ được */
#define ZB_LINK_MAX 200 /* số liên kết trong bản đồ sóng */

typedef enum {
    ZB_DEV_TYPE_UNKNOWN = 0,
    ZB_DEV_TYPE_ROUTER,     /* cắm điện, chuyển tiếp sóng cho thiết bị khác */
    ZB_DEV_TYPE_END_DEVICE, /* thường chạy pin, chỉ nói chuyện qua router cha */
} zb_dev_type_t;

typedef struct {
    /* Lưu trong flash */
    uint8_t  ieee[8]; /* little-endian */
    uint16_t short_addr;
    char     name[32];         /* tên anh đặt, rỗng nếu chưa đặt */
    char     manufacturer[33]; /* vd "_TZ3000_xxxx" */
    char     model[33];        /* vd "TS011F" */
    uint8_t  power_source;     /* thuộc tính Basic 0x0007, 0xFF = chưa biết */
    uint8_t  type;             /* zb_dev_type_t */
    bool     interviewed;      /* đã đọc được hãng + model */
    /* Chỉ trong RAM */
    int64_t  last_seen_us; /* 0 = chưa nghe thấy từ lúc khởi động */
    uint8_t  lqi;          /* chất lượng sóng (0–255) của liên kết từ thiết bị vào mạng: tới gateway nếu nối thẳng, tới router cha nếu không */
    int8_t   rssi;
    bool     has_signal; /* lqi hợp lệ */
    bool     has_rssi;   /* rssi hợp lệ (chỉ có khi thiết bị nối thẳng vào gateway) */
    uint16_t parent; /* địa chỉ router cha, 0xFFFF = không biết */
    uint8_t  interview_tries;
    int64_t  interview_sent_us;
} zb_device_t;

typedef struct {
    uint16_t from;     /* thiết bị đo (router/coordinator) */
    uint16_t to;       /* thiết bị nó nghe thấy */
    uint8_t  lqi;      /* 0–255, càng cao càng tốt */
    uint8_t  relation; /* 0 cha, 1 con, 2 anh em, 3 khác */
} zb_link_t;

typedef struct {
    bool    scanning;
    int64_t scanned_us; /* lúc quét xong lần gần nhất, 0 = chưa quét */
    uint8_t routers_total;
    uint8_t routers_failed; /* router không trả lời */
} zb_map_info_t;

/* Gọi trước khi bật Zigbee: đọc danh sách đã lưu. */
esp_err_t zb_devices_init(void);

/* Gọi trong task Zigbee khi mạng đã chạy: đăng ký bắt gói tin, hẹn quét bản đồ lần đầu. */
void zb_devices_on_network_ready(void);

/* Gọi trong task Zigbee khi thiết bị vào mạng / vào lại. */
void zb_devices_on_announce(uint16_t short_addr, const uint8_t ieee[8]);

/* Chép danh sách thiết bị (an toàn từ task khác). Trả về số thiết bị. */
size_t zb_devices_snapshot(zb_device_t *out, size_t max);

esp_err_t zb_devices_rename(const uint8_t ieee[8], const char *name);

/* Bắt đầu quét bản đồ sóng (chạy ngầm vài giây tới vài chục giây). */
esp_err_t zb_devices_scan_map(void);

/* Chép bản đồ sóng gần nhất. Trả về số liên kết. */
size_t zb_devices_get_map(zb_link_t *out, size_t max, zb_map_info_t *info);

const char *zb_dev_type_str(uint8_t type);
