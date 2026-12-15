#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

/* Một file giao diện web đã nhúng vào firmware (sinh bởi tools/pack_web.py). */
typedef struct {
    const char    *path;  /* đường dẫn URL, vd "/app.js" */
    const char    *mime;
    const uint8_t *data;
    size_t         len;
    const char    *etag;
    bool           gzip;  /* dữ liệu đã nén gzip */
} web_file_t;

extern const web_file_t web_files[];
extern const size_t     web_files_count;
