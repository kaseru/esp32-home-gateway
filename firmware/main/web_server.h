#pragma once

#include "esp_err.h"

esp_err_t web_server_start(void);

/* Send a JSON event to every open browser (callable from any task). */
void web_server_broadcast(const char *json);
