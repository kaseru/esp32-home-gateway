#!/usr/bin/env python3
"""Flash firmware to the gateway over WiFi (no USB cable needed).

    python3 tools/ota_upload.py                      # flash firmware-rs/build/zigbee_gateway.bin to zgw.local
    python3 tools/ota_upload.py --host 192.168.1.23  # specify the gateway address
    python3 tools/ota_upload.py --file other.bin

The admin password is taken from the ZGW_PASSWORD environment variable, otherwise asked for at runtime.
The script does not save the password or cookies to disk. Uses only the Python standard library.
"""
import argparse
import getpass
import http.client
import json
import os
import sys
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DEFAULT_BIN = os.path.join(ROOT, "firmware-rs", "build", "zigbee_gateway.bin")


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
            print(f"\r  Uploading {sent * 100 // size:3d}%  {sent / 1048576:.2f}/{size / 1048576:.2f} MB", end="", flush=True)
    print(f"\n  Sent in {time.time() - t0:.1f} s, gateway is checking the file…")
    res = conn.getresponse()
    try:
        data = json.loads(res.read() or b"{}")
    except ValueError:
        data = {}
    return res.status, data


def main():
    ap = argparse.ArgumentParser(description="Flash firmware to the Zigbee Gateway over WiFi")
    ap.add_argument("--host", default="zgw.local", help="gateway address (default zgw.local)")
    ap.add_argument("--file", default=DEFAULT_BIN, help=".bin file (default firmware-rs/build/zigbee_gateway.bin)")
    a = ap.parse_args()

    if not os.path.isfile(a.file):
        sys.exit(f"File {a.file} not found. Run firmware-rs/tools/build.sh first.")
    with open(a.file, "rb") as f:
        head = f.read(256)
    if len(head) < 256 or head[0] != 0xE9:
        sys.exit("This file is not an ESP32 firmware.")
    new_ver = head[48:80].split(b"\0")[0].decode(errors="replace")

    password = os.environ.get("ZGW_PASSWORD") or getpass.getpass(f"Admin password for {a.host}: ")
    try:
        st, data, set_cookie = request(a.host, "POST", "/api/login", json.dumps({"password": password}))
    except OSError as e:
        sys.exit(f"Could not connect to {a.host}: {e}")
    if st != 200 or not set_cookie:
        sys.exit(f"Login failed: {data.get('error', f'HTTP {st}')}")
    cookie = set_cookie.split(";")[0]

    try:
        _, status, _ = request(a.host, "GET", "/api/status", cookie=cookie)
        old = status.get("firmware", {})
        print(f"Running: {old.get('version')} ({old.get('partition', '?')})  →  new version: {new_ver}")

        try:
            st, data = upload(a.host, a.file, cookie)
        except OSError as e:
            sys.exit(f"\nConnection lost while sending ({e}). The gateway is still running the old version, try again; "
                     "if it keeps happening, move the board closer to the WiFi router.")
        if st != 200:
            sys.exit(f"Update failed: {data.get('error', f'HTTP {st}')}")
        print("  Flashed, gateway is restarting…")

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
                    sys.exit("The new version failed to boot, the gateway rolled back to the old version. Check the log over USB.")
                print(f"Done: gateway is running {fw.get('version')} (build {fw.get('build')}, {fw.get('partition')}).")
                return
            time.sleep(1.5)
        sys.exit("The gateway did not come back after 1 minute. Check the board's power and WiFi.")
    finally:
        try:
            request(a.host, "POST", "/api/logout", body="", cookie=cookie, timeout=3)
        except OSError:
            pass


if __name__ == "__main__":
    main()
