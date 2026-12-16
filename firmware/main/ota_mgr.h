#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "esp_err.h"

/* Firmware update over the web (OTA), with automatic rollback if the new firmware does not run. */

/* Call early in app_main: if running a freshly updated image, schedule the "runs fine" confirmation after 60 seconds.
 * If the new image hangs / restarts before then, the bootloader rolls back to the old one. */
void ota_mgr_boot_check(void);

/* Receive a firmware image. Call begin, write repeatedly, then end (or abort on an error midway). */
esp_err_t ota_mgr_begin(size_t image_size, char *err, size_t err_len);
esp_err_t ota_mgr_write(const void *data, size_t len, char *err, size_t err_len);
esp_err_t ota_mgr_end(char *err, size_t err_len);
void      ota_mgr_abort(void);

/* Name of the running partition (ota_0 / ota_1) and status for display. */
const char *ota_mgr_running_label(void);
bool        ota_mgr_pending_verify(void);
