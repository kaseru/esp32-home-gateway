#!/usr/bin/env python3
"""Đóng gói thư mục web/ thành một file C để nhúng vào firmware.

    python3 tools/pack_web.py <thư mục web> <file .c xuất ra>

HTML/CSS/JS được nén gzip (trình duyệt tự giải nén), font woff2 đã nén sẵn nên giữ nguyên.
Mỗi file có ETag theo nội dung để trình duyệt dùng lại bản đã tải.
"""

import gzip
import hashlib
import os
import sys

MIME = {
    ".html": "text/html; charset=utf-8",
    ".css": "text/css; charset=utf-8",
    ".js": "application/javascript; charset=utf-8",
    ".woff2": "font/woff2",
    ".svg": "image/svg+xml",
    ".ico": "image/x-icon",
}
SKIP = {".txt", ".md"}


def main():
    web_dir, out_path = sys.argv[1], sys.argv[2]
    files = []
    for root, _, names in os.walk(web_dir):
        for name in sorted(names):
            ext = os.path.splitext(name)[1]
            if ext in SKIP or ext not in MIME:
                continue
            full = os.path.join(root, name)
            rel = "/" + os.path.relpath(full, web_dir).replace(os.sep, "/")
            files.append((rel, full, ext))
    files.sort()

    out = ["/* File sinh tự động bởi tools/pack_web.py – không sửa tay. */",
           "#include <stddef.h>", "#include <stdbool.h>", "#include <stdint.h>", '#include "web_files.h"', ""]
    table = []
    for i, (rel, full, ext) in enumerate(files):
        raw = open(full, "rb").read()
        gz = ext != ".woff2"
        data = gzip.compress(raw, compresslevel=9, mtime=0) if gz else raw
        etag = '"' + hashlib.sha1(raw).hexdigest()[:16] + '"'
        out.append(f"static const uint8_t f{i}[{len(data)}] = {{")
        for j in range(0, len(data), 24):
            out.append("    " + ",".join(str(b) for b in data[j:j + 24]) + ",")
        out.append("};")
        etag_c = etag.replace('"', '\\"')
        table.append(f'    {{"{rel}", "{MIME[ext]}", f{i}, sizeof(f{i}), "{etag_c}", {"true" if gz else "false"}}},')
    out.append("")
    out.append("const web_file_t web_files[] = {")
    out.extend(table)
    out.append("};")
    out.append(f"const size_t web_files_count = {len(files)};")
    tmp = out_path + ".tmp"
    with open(tmp, "w") as f:
        f.write("\n".join(out) + "\n")
    os.replace(tmp, out_path)


if __name__ == "__main__":
    main()
