#pragma once

#include <stdbool.h>
#include <stdint.h>

#include "esp_err.h"

#define AUTH_TOKEN_LEN     32 /* chuỗi hex */
#define AUTH_MIN_PASSWORD  8
#define AUTH_MAX_PASSWORD  64

esp_err_t auth_init(void);

/* Đã đặt mật khẩu quản trị chưa. */
bool auth_has_password(void);

/* Đặt mật khẩu mới (băm PBKDF2-SHA256 có salt trước khi lưu) và xóa mọi phiên đăng nhập cũ. */
esp_err_t auth_set_password(const char *password);

/* Kiểm mật khẩu. Sai nhiều lần thì khóa tạm: trả ESP_ERR_INVALID_STATE, *retry_after_s là số giây phải chờ. */
esp_err_t auth_check_password(const char *password, uint32_t *retry_after_s);

/* Tạo phiên đăng nhập mới, ghi token (AUTH_TOKEN_LEN ký tự + '\0') vào out. */
esp_err_t auth_session_create(char *out);
bool      auth_session_valid(const char *token);
void      auth_session_delete(const char *token);

/* Xóa mật khẩu và mọi phiên (lệnh web_reset trên console). */
esp_err_t auth_reset(void);
