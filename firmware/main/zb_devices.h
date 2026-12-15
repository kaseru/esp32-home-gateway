#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "esp_err.h"

/* Danh sách thiết bị trong mạng và bản đồ sóng (ai nghe thấy ai, mạnh hay yếu). */

#define ZB_DEV_MAX  40  /* số thiết bị nhớ được */
#define ZB_LINK_MAX 200 /* số liên kết trong bản đồ sóng */
#define ZB_EP_MAX   4   /* số endpoint nhớ cho mỗi thiết bị (công tắc 3 nút dùng 3) */
#define ZB_EP_CL_MAX 12 /* số cluster nhớ cho mỗi endpoint (vào trước, ra sau) */

typedef enum {
    ZB_DEV_TYPE_UNKNOWN = 0,
    ZB_DEV_TYPE_ROUTER,     /* cắm điện, chuyển tiếp sóng cho thiết bị khác */
    ZB_DEV_TYPE_END_DEVICE, /* thường chạy pin, chỉ nói chuyện qua router cha */
} zb_dev_type_t;

/* Endpoint của thiết bị và các cluster của nó (hỏi bằng Active_EP_req + Simple_Desc_req) */
typedef struct {
    uint8_t  ep;
    uint8_t  n_in;  /* số cluster vào (server) trong cl[], đứng đầu */
    uint8_t  n_out; /* số cluster ra (client) trong cl[], đứng sau */
    uint16_t cl[ZB_EP_CL_MAX];
} zb_ep_t;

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
    /* Số đo cảm biến (chỉ trong RAM, cập nhật khi thiết bị báo về) */
    bool     has_temp, has_hum, has_batt_pct, has_batt_mv;
    int16_t  temp_c100;    /* nhiệt độ x100 (°C) */
    uint16_t hum_c100;     /* độ ẩm x100 (%) */
    uint8_t  batt_pct2;    /* pin còn lại, đơn vị 0,5 % (thuộc tính 0x0021) */
    uint8_t  batt_mv100;   /* điện áp pin, đơn vị 100 mV (thuộc tính 0x0020) */
    int64_t  sensor_us;    /* lúc nhận số đo gần nhất, 0 = chưa có */
    uint8_t  setup_step;   /* các bước bind/đọc cho cảm biến chạy pin, làm dần mỗi lần nó thức */
    int64_t  setup_sent_us;
    /* Endpoint và cluster (lưu trong flash, key riêng). Chỉ hỏi với thiết bị cắm điện. */
    bool     eps_done;
    uint8_t  ep_count;
    zb_ep_t  eps[ZB_EP_MAX];
    /* Thiết bị cắm điện: thiết lập (bind, cài báo cáo, đọc giá trị ban đầu) và trạng thái, chỉ trong RAM */
    uint8_t  ms_state;  /* 0 cần làm, 1 đang làm, 2 xong, 3 lỗi (thử lại sau) */
    int64_t  ms_us;
    uint8_t  onoff_known; /* bit i = đã biết trạng thái của eps[i] */
    uint8_t  onoff_on;    /* bit i = eps[i] đang bật */
    bool     offline;     /* không trả lời 3 lần đọc liên tiếp */
    uint8_t  miss;
    bool     read_pending;
    int64_t  read_sent_us;
    /* Số đo điện (ổ cắm có 0x0B04 / 0x0702), giá trị thô và hệ số thiết bị báo */
    bool     has_power, has_voltage, has_current, has_energy;
    int16_t  power_raw;   /* 0x0B04/0x050B */
    uint16_t voltage_raw; /* 0x0B04/0x0505 */
    uint16_t current_raw; /* 0x0B04/0x0508 */
    uint64_t energy_raw;  /* 0x0702/0x0000 */
    uint16_t p_mul, p_div, v_mul, v_div, i_mul, i_div;
    uint32_t e_mul, e_div;
    int64_t  meas_us; /* lúc nhận số đo điện gần nhất, 0 = chưa có */
} zb_device_t;

/* Gói ZCL nhận gần đây (để gỡ lỗi thiết bị lạ qua web) */
#define ZB_FRAME_LOG   32
#define ZB_FRAME_BYTES 24
typedef struct {
    int64_t  us;
    uint16_t src;
    uint8_t  src_ep;
    uint16_t cluster;
    uint8_t  cmd;
    uint8_t  fc;
    int8_t   rssi;
    uint8_t  lqi;
    uint16_t len; /* độ dài payload thật, chỉ chép tối đa ZB_FRAME_BYTES */
    uint8_t  data[ZB_FRAME_BYTES];
} zb_frame_t;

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

/* Thiết bị cắm điện (router hoặc nguồn điện lưới/DC). */
bool zb_dev_is_mains(const zb_device_t *d);

/* Endpoint có cluster vào (server) `cluster` không. */
bool zb_ep_has_in(const zb_ep_t *ep, uint16_t cluster);

typedef enum { ZB_ONOFF_OFF = 0, ZB_ONOFF_ON = 1, ZB_ONOFF_TOGGLE = 2 } zb_onoff_cmd_t;

/* Gửi lệnh bật/tắt/đảo tới một endpoint. Trả về ngay khi đã gửi; kết quả đẩy qua sự kiện
 * {"type":"onoff_result","ieee":..,"ep":..,"ok":..,"error":..}, không trả lời trong 3 giây thì báo lỗi. */
esp_err_t zb_devices_onoff(const uint8_t ieee[8], uint8_t ep, zb_onoff_cmd_t cmd);

/* Số đo điện đã quy đổi theo hệ số thiết bị báo (hoặc hệ số mặc định của TS011F). */
typedef struct {
    bool   has_power, has_voltage, has_current, has_energy;
    double power_w, voltage_v, current_a, energy_kwh;
} zb_meas_t;
void zb_dev_meas(const zb_device_t *d, zb_meas_t *out);

/* Chép các gói ZCL nhận gần đây, mới nhất trước. Trả về số gói. */
size_t zb_devices_get_frames(zb_frame_t *out, size_t max);
