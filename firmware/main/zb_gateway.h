#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "esp_err.h"

/* Gateway endpoint. Endpoint 1 is used because Tuya and most other devices report to the coordinator's endpoint 1 by default. */
#define ZB_GATEWAY_EP_ID (1)

/* Maximum number of directly connected child devices (not counting devices connected through other routers). */
#define ZB_GATEWAY_MAX_CHILDREN (32)

/* Zigbee stores network data in this NVS partition. */
#define ZB_GATEWAY_STORAGE_PARTITION "nvs"

#define ZB_GATEWAY_MANUFACTURER_NAME "\x05" "DG-lx"
#define ZB_GATEWAY_MODEL_IDENTIFIER  "\x0b" "C6-ZGW-0001"

/* Number of recently joined devices remembered (in RAM, lost on restart). */
#define ZB_GATEWAY_RECENT_JOINS (16)

typedef enum {
    ZB_GATEWAY_OFF = 0, /* not started (in WiFi setup mode) */
    ZB_GATEWAY_STARTING,
    ZB_GATEWAY_RUNNING,
    ZB_GATEWAY_ERROR,
} zb_gateway_state_t;

typedef struct {
    uint16_t short_addr;
    uint8_t  ieee[8]; /* little-endian, all zeros if unknown */
    int64_t  time_us; /* esp_timer_get_time() at join time */
} zb_gateway_join_t;

typedef struct {
    zb_gateway_state_t state;
    uint8_t            channel;
    uint16_t           pan_id;
    uint8_t            ext_pan_id[8]; /* little-endian */
    uint16_t           short_addr;
    uint16_t           permit_left_s;
    uint16_t           permit_total_s;
    size_t             join_count;
    zb_gateway_join_t  joins[ZB_GATEWAY_RECENT_JOINS]; /* newest first */
} zb_gateway_info_t;

/* Callback receiving JSON events (called from the Zigbee task, must return quickly). */
typedef void (*zb_gateway_event_cb_t)(const char *json);

/* Start the Zigbee stack as Coordinator in its own task. */
esp_err_t zb_gateway_start(void);

/* Read the current network info (safe from other tasks, even before start). */
void zb_gateway_get_info(zb_gateway_info_t *out);

/* Open device pairing for `seconds` seconds (max 254), 0 to close. */
esp_err_t zb_gateway_permit_join(uint8_t seconds);

void zb_gateway_set_event_cb(zb_gateway_event_cb_t cb);

/* Send a JSON event to the web (internal use by the Zigbee modules). */
void zb_gateway_emit(const char *json);
