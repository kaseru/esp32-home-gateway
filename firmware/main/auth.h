#pragma once

#include <stdbool.h>
#include <stdint.h>

#include "esp_err.h"

#define AUTH_TOKEN_LEN     32 /* hex string */
#define AUTH_MIN_PASSWORD  8
#define AUTH_MAX_PASSWORD  64

esp_err_t auth_init(void);

/* Whether the admin password has been set. */
bool auth_has_password(void);

/* Set a new password (salted PBKDF2-SHA256 hash before saving) and clear all existing login sessions. */
esp_err_t auth_set_password(const char *password);

/* Check the password. Too many wrong attempts cause a temporary lockout: returns ESP_ERR_INVALID_STATE, *retry_after_s is the number of seconds to wait. */
esp_err_t auth_check_password(const char *password, uint32_t *retry_after_s);

/* Create a new login session, write the token (AUTH_TOKEN_LEN characters + '\0') to out. */
esp_err_t auth_session_create(char *out);
bool      auth_session_valid(const char *token);
void      auth_session_delete(const char *token);

/* Clear the password and all sessions (console command web_reset). */
esp_err_t auth_reset(void);
