#pragma once

#include <stdint.h>

#include "esp_err.h"

/* Theo dõi phần cứng của hub: % CPU (đo theo thời gian task IDLE), nhiệt độ chip, task ăn CPU nhiều nhất. */

#define HW_MON_TOP_TASKS 6

typedef struct {
    float cpu_pct; /* trung bình 5 giây gần nhất, < 0 nếu chưa đo */
    float temp_c;  /* nhiệt độ bên trong chip, < -100 nếu không đọc được */
    struct {
        char  name[16];
        float pct;
    } top[HW_MON_TOP_TASKS];
    int top_count;
} hw_mon_stats_t;

esp_err_t hw_mon_start(void);
void      hw_mon_get(hw_mon_stats_t *out);
