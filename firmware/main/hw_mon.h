#pragma once

#include <stdint.h>

#include "esp_err.h"

/* Hub hardware monitoring: CPU % (measured from IDLE task time), chip temperature, top CPU-consuming tasks. */

#define HW_MON_TOP_TASKS 6

typedef struct {
    float cpu_pct; /* average over the last 5 seconds, < 0 if not measured yet */
    float temp_c;  /* internal chip temperature, < -100 if it could not be read */
    struct {
        char  name[16];
        float pct;
    } top[HW_MON_TOP_TASKS];
    int top_count;
} hw_mon_stats_t;

esp_err_t hw_mon_start(void);
void      hw_mon_get(hw_mon_stats_t *out);
