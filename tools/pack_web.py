#!/usr/bin/env python3
"""Đóng gói thư mục web/ thành một file C để nhúng vào firmware.

    python3 tools/pack_web.py <thư mục web> <file .c xuất ra>
    python3 tools/pack_web.py <thư mục web> --rust <thư mục xuất>   (bản Rust: web_files.rs + file .bin)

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


def collect(web_dir):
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
    return files


def pack(full, ext):
    raw = open(full, "rb").read()
    gz = ext != ".woff2"
    data = gzip.compress(raw, compresslevel=9, mtime=0) if gz else raw
    etag = '"' + hashlib.sha1(raw).hexdigest()[:16] + '"'
    return data, etag, gz


def write_rust(files, out_dir):
    os.makedirs(out_dir, exist_ok=True)
    out = ["// File sinh tự động bởi tools/pack_web.py – không sửa tay.", "pub static WEB_FILES: &[WebFile] = &["]
    for i, (rel, full, ext) in enumerate(files):
        data, etag, gz = pack(full, ext)
        bin_path = os.path.abspath(os.path.join(out_dir, f"web_f{i}.bin"))
        with open(bin_path, "wb") as f:
            f.write(data)
        etag_r = etag.replace('"', '\\"')
        out.append(f'    WebFile {{ path: "{rel}", mime: "{MIME[ext]}", data: include_bytes!("{bin_path}"), '
                   f'etag: "{etag_r}", gzip: {"true" if gz else "false"} }},')
    out.append("];")
    with open(os.path.join(out_dir, "web_files.rs"), "w") as f:
        f.write("\n".join(out) + "\n")


def main():
    web_dir = sys.argv[1]
    files = collect(web_dir)
    if sys.argv[2] == "--rust":
        write_rust(files, sys.argv[3])
        return
    out_path = sys.argv[2]

    out = ["/* File sinh tự động bởi tools/pack_web.py – không sửa tay. */",
           "#include <stddef.h>", "#include <stdbool.h>", "#include <stdint.h>", '#include "web_files.h"', ""]
    table = []
    for i, (rel, full, ext) in enumerate(files):
        data, etag, gz = pack(full, ext)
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
