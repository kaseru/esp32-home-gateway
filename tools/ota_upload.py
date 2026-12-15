#!/usr/bin/env python3
"""Nạp firmware cho gateway qua WiFi (không cần cáp USB).

    python3 tools/ota_upload.py                      # nạp firmware/build/zigbee_gateway.bin lên zgw.local
    python3 tools/ota_upload.py --host 192.168.1.23  # chỉ định địa chỉ gateway
    python3 tools/ota_upload.py --file khac.bin

Mật khẩu trang quản lý lấy từ biến môi trường ZGW_PASSWORD, không có thì hỏi khi chạy.
Script không lưu mật khẩu hay cookie ra đĩa. Chỉ dùng thư viện chuẩn của Python.
"""
import argparse
import getpass
import http.client
import json
import os
import sys
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DEFAULT_BIN = os.path.join(ROOT, "firmware", "build", "zigbee_gateway.bin")


def request(host, method, path, body=None, cookie=None, ctype="application/json", timeout=10):
    conn = http.client.HTTPConnection(host, timeout=timeout)
    headers = {"X-Requested-With": "zgw-cli"}
    if cookie:
        headers["Cookie"] = cookie
    if body is not None:
        headers["Content-Type"] = ctype
    conn.request(method, path, body=body, headers=headers)
    res = conn.getresponse()
    raw = res.read()
    try:
        data = json.loads(raw or b"{}")
    except ValueError:
        data = {}
    return res.status, data, res.getheader("Set-Cookie")


def upload(host, path, cookie):
    size = os.path.getsize(path)
    conn = http.client.HTTPConnection(host, timeout=60)
    conn.putrequest("POST", "/api/ota")
    conn.putheader("X-Requested-With", "zgw-cli")
    conn.putheader("Cookie", cookie)
    conn.putheader("Content-Type", "application/octet-stream")
    conn.putheader("Content-Length", str(size))
    conn.endheaders()
    sent = 0
    t0 = time.time()
    with open(path, "rb") as f:
        while chunk := f.read(16384):
            conn.send(chunk)
            sent += len(chunk)
            print(f"\r  Đang tải lên {sent * 100 // size:3d}%  {sent / 1048576:.2f}/{size / 1048576:.2f} MB", end="", flush=True)
    print(f"\n  Đã gửi xong sau {time.time() - t0:.1f} giây, gateway đang kiểm tra file…")
    res = conn.getresponse()
    try:
        data = json.loads(res.read() or b"{}")
    except ValueError:
        data = {}
    return res.status, data


def main():
    ap = argparse.ArgumentParser(description="Nạp firmware cho Zigbee Gateway qua WiFi")
    ap.add_argument("--host", default="zgw.local", help="địa chỉ gateway (mặc định zgw.local)")
    ap.add_argument("--file", default=DEFAULT_BIN, help="file .bin (mặc định firmware/build/zigbee_gateway.bin)")
    a = ap.parse_args()

    if not os.path.isfile(a.file):
        sys.exit(f"Không thấy file {a.file}. Chạy idf.py build trước.")
    with open(a.file, "rb") as f:
        head = f.read(256)
    if len(head) < 256 or head[0] != 0xE9:
        sys.exit("File này không phải firmware ESP32.")
    new_ver = head[48:80].split(b"\0")[0].decode(errors="replace")

    password = os.environ.get("ZGW_PASSWORD") or getpass.getpass(f"Mật khẩu trang quản lý {a.host}: ")
    try:
        st, data, set_cookie = request(a.host, "POST", "/api/login", json.dumps({"password": password}))
    except OSError as e:
        sys.exit(f"Không kết nối được tới {a.host}: {e}")
    if st != 200 or not set_cookie:
        sys.exit(f"Đăng nhập không được: {data.get('error', f'HTTP {st}')}")
    cookie = set_cookie.split(";")[0]

    try:
        _, status, _ = request(a.host, "GET", "/api/status", cookie=cookie)
        old = status.get("firmware", {})
        print(f"Đang chạy: {old.get('version')} ({old.get('partition', '?')})  →  bản mới: {new_ver}")

        try:
            st, data = upload(a.host, a.file, cookie)
        except OSError as e:
            sys.exit(f"\nMất kết nối khi đang gửi ({e}). Gateway vẫn chạy bản cũ, thử lại; "
                     "nếu hay bị thì đặt mạch gần router WiFi hơn.")
        if st != 200:
            sys.exit(f"Chưa nạp được: {data.get('error', f'HTTP {st}')}")
        print("  Đã nạp, gateway đang khởi động lại…")

        time.sleep(5)
        for _ in range(40):
            try:
                st, status, _ = request(a.host, "GET", "/api/status", cookie=cookie, timeout=3)
            except OSError:
                time.sleep(1.5)
                continue
            if st == 200:
                fw = status.get("firmware", {})
                if fw.get("partition") and fw.get("partition") == old.get("partition"):
                    sys.exit("Bản mới không khởi động được, gateway đã quay về bản cũ. Xem log qua cổng USB.")
                print(f"Xong: gateway chạy {fw.get('version')} (build {fw.get('build')}, {fw.get('partition')}).")
                return
            time.sleep(1.5)
        sys.exit("Gateway chưa chạy lại sau 1 phút. Kiểm tra nguồn và WiFi của mạch.")
    finally:
        try:
            request(a.host, "POST", "/api/logout", body="", cookie=cookie, timeout=3)
        except OSError:
            pass


if __name__ == "__main__":
    main()
