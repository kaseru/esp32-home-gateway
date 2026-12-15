#pragma once

#include "esp_err.h"

/* Mở console qua UART và đăng ký các lệnh gỡ lỗi. */
esp_err_t app_console_start(void);
