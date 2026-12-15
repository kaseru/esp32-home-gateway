#pragma once

#include <stdbool.h>
#include <stdint.h>

#include "esp_err.h"
#include "esp_wifi_types.h"

#define WIFI_MGR_HOSTNAME "zgw"

typedef enum {
    WIFI_MGR_NOT_CONFIGURED = 0, /* chưa có thông tin WiFi nhà */
    WIFI_MGR_CONNECTING,
    WIFI_MGR_CONNECTED,
    WIFI_MGR_FAILED, /* thử nhiều lần không vào được, vẫn tiếp tục thử ngầm */
} wifi_mgr_state_t;

typedef struct {
    wifi_mgr_state_t state;
    char             ssid[33];
    char             ip[16];
    int8_t           rssi;
    uint8_t          bssid[6];   /* điểm phát đang nối (WiFi mesh có nhiều điểm cùng tên) */
    uint8_t          channel;
    uint16_t         roams;      /* số lần tự chuyển sang điểm phát mạnh hơn từ lúc khởi động */
    int64_t          connected_us; /* lúc vào mạng (esp_timer), 0 = chưa */
    char             error[128];
    bool             ap_active;  /* đang phát WiFi cài đặt */
    char             ap_ssid[16];
    char             ap_ip[16];
} wifi_mgr_status_t;

/* Hàm nhận thông báo khi trạng thái WiFi đổi (gọi từ task sự kiện). */
typedef void (*wifi_mgr_change_cb_t)(void);

esp_err_t wifi_mgr_start(void);
void      wifi_mgr_get_status(wifi_mgr_status_t *out);
const char *wifi_mgr_state_str(wifi_mgr_state_t s);

/* Lưu thông tin WiFi nhà và kết nối ngay. password rỗng = mạng mở. */
esp_err_t wifi_mgr_set_credentials(const char *ssid, const char *password);

/* Xóa thông tin WiFi nhà. Đang ở chế độ thường thì khởi động lại vào chế độ cài đặt. */
esp_err_t wifi_mgr_forget(void);

/* Đang ở chế độ cài đặt: WiFi cài đặt bật, Zigbee chưa được bật. */
bool wifi_mgr_in_setup_mode(void);

/* Chờ tới khi rời chế độ cài đặt (trả về ngay nếu đang ở chế độ thường). */
void wifi_mgr_wait_setup_done(void);

/* Quét mạng (chặn ~2-3 giây). Trả về số mạng, đã bỏ trùng tên, xếp theo tín hiệu. */
int wifi_mgr_scan(wifi_ap_record_t *out, int max);

void wifi_mgr_set_change_cb(wifi_mgr_change_cb_t cb);
