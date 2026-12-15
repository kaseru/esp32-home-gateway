#pragma once

#include "esp_err.h"

esp_err_t web_server_start(void);

/* Gửi một sự kiện JSON tới mọi trình duyệt đang mở (gọi được từ task bất kỳ). */
void web_server_broadcast(const char *json);
