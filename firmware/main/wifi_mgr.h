#pragma once

#include <stdbool.h>
#include <stdint.h>

#include "esp_err.h"
#include "esp_wifi_types.h"

#define WIFI_MGR_HOSTNAME "zgw"

typedef enum {
    WIFI_MGR_NOT_CONFIGURED = 0, /* no home WiFi credentials yet */
    WIFI_MGR_CONNECTING,
    WIFI_MGR_CONNECTED,
    WIFI_MGR_FAILED, /* failed after many attempts, still retrying in the background */
} wifi_mgr_state_t;

typedef struct {
    wifi_mgr_state_t state;
    char             ssid[33];
    char             ip[16];
    int8_t           rssi;
    uint8_t          bssid[6];   /* connected access point (mesh WiFi has several with the same name) */
    uint8_t          channel;
    uint16_t         roams;      /* number of automatic switches to a stronger access point since boot */
    int64_t          connected_us; /* when connected (esp_timer), 0 = not yet */
    char             error[128];
    bool             ap_active;  /* setup WiFi is being broadcast */
    char             ap_ssid[16];
    char             ap_ip[16];
} wifi_mgr_status_t;

/* Callback notified when the WiFi state changes (called from the event task). */
typedef void (*wifi_mgr_change_cb_t)(void);

esp_err_t wifi_mgr_start(void);
void      wifi_mgr_get_status(wifi_mgr_status_t *out);
const char *wifi_mgr_state_str(wifi_mgr_state_t s);

/* Save the home WiFi credentials and connect right away. Empty password = open network. */
esp_err_t wifi_mgr_set_credentials(const char *ssid, const char *password);

/* Clear the home WiFi credentials. In normal mode, restart into setup mode. */
esp_err_t wifi_mgr_forget(void);

/* In setup mode: setup WiFi on, Zigbee not started yet. */
bool wifi_mgr_in_setup_mode(void);

/* Wait until setup mode is left (returns immediately in normal mode). */
void wifi_mgr_wait_setup_done(void);

/* Scan for networks (blocks ~2-3 seconds). Returns the network count, de-duplicated by name, sorted by signal. */
int wifi_mgr_scan(wifi_ap_record_t *out, int max);

void wifi_mgr_set_change_cb(wifi_mgr_change_cb_t cb);
