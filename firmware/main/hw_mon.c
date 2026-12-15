/*
 * Đo % CPU và nhiệt độ chip mỗi 5 giây.
 * - CPU: FreeRTOS ghi thời gian chạy của từng task (CONFIG_FREERTOS_GENERATE_RUN_TIME_STATS). Phần thời gian task IDLE
 *   chạy trong 5 giây là lúc CPU rảnh; CPU bận = 100 % trừ phần đó.
 * - Nhiệt độ: cảm biến nhiệt bên trong ESP32-C6 (đo nhiệt độ lõi chip, thường cao hơn nhiệt độ phòng 10–20 °C).
 */
#include <stdlib.h>
#include <string.h>

#include "driver/temperature_sensor.h"
#include "esp_check.h"
#include "esp_log.h"
#include "freertos/FreeRTOS.h"
#include "freertos/semphr.h"
#include "freertos/task.h"

#include "hw_mon.h"

static const char *TAG = "HW_MON";

#define SAMPLE_MS 5000
#define MAX_TASKS 40

typedef struct {
    TaskHandle_t h;
    uint32_t     rt;
} prev_t;

static SemaphoreHandle_t            s_lock;
static hw_mon_stats_t               s_stats = {.cpu_pct = -1, .temp_c = -273};
static temperature_sensor_handle_t  s_tsens;
static prev_t                       s_prev[MAX_TASKS];
static int                          s_prev_n;

static uint32_t prev_runtime(TaskHandle_t h, bool *found)
{
    for (int i = 0; i < s_prev_n; i++) {
        if (s_prev[i].h == h) {
            *found = true;
            return s_prev[i].rt;
        }
    }
    *found = false;
    return 0;
}

static void sample(void)
{
    UBaseType_t   n     = uxTaskGetNumberOfTasks();
    TaskStatus_t *tasks = calloc(n + 4, sizeof(TaskStatus_t));
    if (!tasks) {
        return;
    }
    n = uxTaskGetSystemState(tasks, n + 4, NULL);

    /* Thời gian từng task chạy trong khoảng vừa qua */
    uint32_t delta[MAX_TASKS] = {0};
    uint64_t total = 0, idle = 0;
    bool     have_prev = s_prev_n > 0;
    for (UBaseType_t i = 0; i < n && i < MAX_TASKS; i++) {
        bool     found;
        uint32_t before = prev_runtime(tasks[i].xHandle, &found);
        delta[i]        = found ? tasks[i].ulRunTimeCounter - before : 0;
        total += delta[i];
        if (!strncmp(tasks[i].pcTaskName, "IDLE", 4)) {
            idle += delta[i];
        }
    }

    hw_mon_stats_t st = {.cpu_pct = -1, .temp_c = -273};
    if (have_prev && total) {
        st.cpu_pct = 100.0f * (float)(total - idle) / (float)total;
        /* Các task ăn CPU nhiều nhất (bỏ IDLE) */
        for (int k = 0; k < HW_MON_TOP_TASKS; k++) {
            int best = -1;
            for (UBaseType_t i = 0; i < n && i < MAX_TASKS; i++) {
                if (delta[i] && strncmp(tasks[i].pcTaskName, "IDLE", 4) && (best < 0 || delta[i] > delta[best])) {
                    best = i;
                }
            }
            if (best < 0) {
                break;
            }
            strlcpy(st.top[k].name, tasks[best].pcTaskName, sizeof(st.top[k].name));
            st.top[k].pct = 100.0f * (float)delta[best] / (float)total;
            st.top_count  = k + 1;
            delta[best]   = 0;
        }
    }
    s_prev_n = 0;
    for (UBaseType_t i = 0; i < n && i < MAX_TASKS; i++) {
        s_prev[s_prev_n++] = (prev_t){tasks[i].xHandle, tasks[i].ulRunTimeCounter};
    }
    free(tasks);

    float t;
    if (s_tsens && temperature_sensor_get_celsius(s_tsens, &t) == ESP_OK) {
        st.temp_c = t;
    }
    xSemaphoreTake(s_lock, portMAX_DELAY);
    if (st.cpu_pct < 0) {
        st.cpu_pct = s_stats.cpu_pct; /* lần đầu chưa có số trước để so */
    }
    s_stats = st;
    xSemaphoreGive(s_lock);
}

static void hw_mon_task(void *arg)
{
    for (;;) {
        sample();
        vTaskDelay(pdMS_TO_TICKS(SAMPLE_MS));
    }
}

esp_err_t hw_mon_start(void)
{
    s_lock = xSemaphoreCreateMutex();
    ESP_RETURN_ON_FALSE(s_lock, ESP_ERR_NO_MEM, TAG, "Không tạo được mutex");
    temperature_sensor_config_t cfg = TEMPERATURE_SENSOR_CONFIG_DEFAULT(-10, 80);
    if (temperature_sensor_install(&cfg, &s_tsens) != ESP_OK || temperature_sensor_enable(s_tsens) != ESP_OK) {
        ESP_LOGW(TAG, "Không bật được cảm biến nhiệt độ chip");
        s_tsens = NULL;
    }
    BaseType_t ok = xTaskCreate(hw_mon_task, "hw_mon", 3072, NULL, 2, NULL);
    return ok == pdPASS ? ESP_OK : ESP_ERR_NO_MEM;
}

void hw_mon_get(hw_mon_stats_t *out)
{
    xSemaphoreTake(s_lock, portMAX_DELAY);
    *out = s_stats;
    xSemaphoreGive(s_lock);
}
