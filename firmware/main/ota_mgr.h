#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "esp_err.h"

/* Cập nhật firmware qua web (OTA) và tự quay về bản cũ nếu bản mới không chạy được. */

/* Gọi sớm trong app_main: nếu đang chạy bản vừa cập nhật thì hẹn xác nhận "chạy tốt" sau 60 giây.
 * Bản mới treo / khởi động lại trước mốc đó thì bootloader tự quay về bản cũ. */
void ota_mgr_boot_check(void);

/* Nhận một bản firmware. Gọi begin, write nhiều lần, rồi end (hoặc abort nếu lỗi giữa chừng). */
esp_err_t ota_mgr_begin(size_t image_size, char *err, size_t err_len);
esp_err_t ota_mgr_write(const void *data, size_t len, char *err, size_t err_len);
esp_err_t ota_mgr_end(char *err, size_t err_len);
void      ota_mgr_abort(void);

/* Tên phân vùng đang chạy (ota_0 / ota_1) và trạng thái để hiển thị. */
const char *ota_mgr_running_label(void);
bool        ota_mgr_pending_verify(void);
