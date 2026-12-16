#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "esp_err.h"

/* Devices in the network and the signal map (who hears whom, strong or weak). */

#define ZB_DEV_MAX  40  /* number of devices remembered */
#define ZB_LINK_MAX 200 /* number of links in the signal map */
#define ZB_EP_MAX   4   /* endpoints remembered per device (a 3-gang switch uses 3) */
#define ZB_EP_CL_MAX 12 /* clusters remembered per endpoint (input first, then output) */

typedef enum {
    ZB_DEV_TYPE_UNKNOWN = 0,
    ZB_DEV_TYPE_ROUTER,     /* mains powered, relays traffic for other devices */
    ZB_DEV_TYPE_END_DEVICE, /* usually battery powered, talks only through its parent router */
} zb_dev_type_t;

/* A device endpoint and its clusters (queried with Active_EP_req + Simple_Desc_req) */
typedef struct {
    uint8_t  ep;
    uint8_t  n_in;  /* number of input (server) clusters in cl[], placed first */
    uint8_t  n_out; /* number of output (client) clusters in cl[], placed after */
    uint16_t cl[ZB_EP_CL_MAX];
} zb_ep_t;

typedef struct {
    /* Stored in flash */
    uint8_t  ieee[8]; /* little-endian */
    uint16_t short_addr;
    char     name[32];         /* user-assigned name, empty if not set */
    char     manufacturer[33]; /* vd "_TZ3000_xxxx" */
    char     model[33];        /* vd "TS011F" */
    uint8_t  power_source;     /* Basic attribute 0x0007, 0xFF = unknown */
    uint8_t  type;             /* zb_dev_type_t */
    bool     interviewed;      /* manufacturer + model have been read */
    /* RAM only */
    int64_t  last_seen_us; /* 0 = not heard since boot */
    uint8_t  lqi;          /* signal quality (0–255) of the device's link into the network: to the gateway if direct, otherwise to the parent router */
    int8_t   rssi;
    bool     has_signal; /* lqi is valid */
    bool     has_rssi;   /* rssi is valid (only when the device is connected directly to the gateway) */
    uint16_t parent; /* parent router address, 0xFFFF = unknown */
    uint8_t  interview_tries;
    int64_t  interview_sent_us;
    /* Sensor readings (RAM only, updated when the device reports) */
    bool     has_temp, has_hum, has_batt_pct, has_batt_mv;
    int16_t  temp_c100;    /* temperature x100 (°C) */
    uint16_t hum_c100;     /* humidity x100 (%) */
    uint8_t  batt_pct2;    /* remaining battery, in 0.5 % units (attribute 0x0021) */
    uint8_t  batt_mv100;   /* battery voltage, in 100 mV units (attribute 0x0020) */
    int64_t  sensor_us;    /* time of the latest reading, 0 = none yet */
    uint8_t  setup_step;   /* bind/read steps for battery sensors, done gradually each time it wakes */
    int64_t  setup_sent_us;
    /* Endpoints and clusters (stored in flash under a separate key). Only queried for mains-powered devices. */
    bool     eps_done;
    uint8_t  ep_count;
    zb_ep_t  eps[ZB_EP_MAX];
    /* Mains-powered devices: setup (bind, configure reporting, read initial values) and state, RAM only */
    uint8_t  ms_state;  /* 0 pending, 1 in progress, 2 done, 3 failed (retry later) */
    int64_t  ms_us;
    uint8_t  onoff_known; /* bit i = state of eps[i] is known */
    uint8_t  onoff_on;    /* bit i = eps[i] is on */
    bool     offline;     /* did not answer 3 consecutive reads */
    uint8_t  miss;
    bool     read_pending;
    int64_t  read_sent_us;
    /* Electrical measurements (plugs with 0x0B04 / 0x0702), raw values and device-reported factors */
    bool     has_power, has_voltage, has_current, has_energy;
    int16_t  power_raw;   /* 0x0B04/0x050B */
    uint16_t voltage_raw; /* 0x0B04/0x0505 */
    uint16_t current_raw; /* 0x0B04/0x0508 */
    uint64_t energy_raw;  /* 0x0702/0x0000 */
    uint16_t p_mul, p_div, v_mul, v_div, i_mul, i_div;
    uint32_t e_mul, e_div;
    int64_t  meas_us; /* time of the latest electrical reading, 0 = none yet */
} zb_device_t;

/* Recently received ZCL frames (for debugging unknown devices via the web) */
#define ZB_FRAME_LOG   32
#define ZB_FRAME_BYTES 24
typedef struct {
    int64_t  us;
    uint16_t src;
    uint8_t  src_ep;
    uint16_t cluster;
    uint8_t  cmd;
    uint8_t  fc;
    int8_t   rssi;
    uint8_t  lqi;
    uint16_t len; /* actual payload length, at most ZB_FRAME_BYTES are copied */
    uint8_t  data[ZB_FRAME_BYTES];
} zb_frame_t;

typedef struct {
    uint16_t from;     /* measuring device (router/coordinator) */
    uint16_t to;       /* device it hears */
    uint8_t  lqi;      /* 0–255, higher is better */
    uint8_t  relation; /* 0 parent, 1 child, 2 sibling, 3 other */
} zb_link_t;

typedef struct {
    bool    scanning;
    int64_t scanned_us; /* time the last scan finished, 0 = never scanned */
    uint8_t routers_total;
    uint8_t routers_failed; /* routers that did not respond */
} zb_map_info_t;

/* Call before starting Zigbee: loads the saved list. */
esp_err_t zb_devices_init(void);

/* Call in the Zigbee task once the network is up: registers the frame handler, schedules the first map scan. */
void zb_devices_on_network_ready(void);

/* Call in the Zigbee task when a device joins / rejoins. */
void zb_devices_on_announce(uint16_t short_addr, const uint8_t ieee[8]);

/* Copy the device list (safe from other tasks). Returns the number of devices. */
size_t zb_devices_snapshot(zb_device_t *out, size_t max);

esp_err_t zb_devices_rename(const uint8_t ieee[8], const char *name);

/* Start a signal map scan (runs in the background for a few to several tens of seconds). */
esp_err_t zb_devices_scan_map(void);

/* Copy the latest signal map. Returns the number of links. */
size_t zb_devices_get_map(zb_link_t *out, size_t max, zb_map_info_t *info);

const char *zb_dev_type_str(uint8_t type);

/* Mains-powered device (router, or mains/DC power source). */
bool zb_dev_is_mains(const zb_device_t *d);

/* Whether the endpoint has input (server) cluster `cluster`. */
bool zb_ep_has_in(const zb_ep_t *ep, uint16_t cluster);

typedef enum { ZB_ONOFF_OFF = 0, ZB_ONOFF_ON = 1, ZB_ONOFF_TOGGLE = 2 } zb_onoff_cmd_t;

/* Send an on/off/toggle command to an endpoint. Returns as soon as it is sent; the result is pushed as the event
 * {"type":"onoff_result","ieee":..,"ep":..,"ok":..,"error":..}, with an error if there is no answer within 3 seconds. */
esp_err_t zb_devices_onoff(const uint8_t ieee[8], uint8_t ep, zb_onoff_cmd_t cmd);

/* Electrical measurements scaled by the device-reported factors (or the TS011F defaults). */
typedef struct {
    bool   has_power, has_voltage, has_current, has_energy;
    double power_w, voltage_v, current_a, energy_kwh;
} zb_meas_t;
void zb_dev_meas(const zb_device_t *d, zb_meas_t *out);

/* Copy recently received ZCL frames, newest first. Returns the number of frames. */
size_t zb_devices_get_frames(zb_frame_t *out, size_t max);
