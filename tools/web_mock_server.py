#!/usr/bin/env python3
"""Server giả lập API của gateway để làm giao diện web trên máy tính, không cần nạp mạch.

Chạy:  python3 tools/web_mock_server.py --port 8080 --scenario fresh
Mở:    http://127.0.0.1:8080/

Kịch bản (--scenario):
  setup    chưa đặt mật khẩu, đang phát WiFi cài đặt (lần đầu bật gateway)
  login    đã cài đặt, trình duyệt chưa đăng nhập (mật khẩu: 12345678)
  fresh    đã đăng nhập, chưa có thiết bị
  joined   đã đăng nhập, có thiết bị vừa vào mạng, đang mở ghép
  wififail đã đăng nhập, WiFi không kết nối được
Thêm ?scenario=<tên> vào URL bất kỳ để đổi kịch bản ngay khi đang chạy.
"""

import argparse
import base64
import hashlib
import json
import os
import threading
import time
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlparse

WEB_DIR = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "web")
PASSWORD = "12345678"
LOCK = threading.Lock()
EVENTS = []  # (seq, json)
STATE = {}
BOOT = time.time()

NETWORKS = [
    {"ssid": "Nha-Minh-2.4G", "rssi": -48, "secure": True},
    {"ssid": "Nha-Minh-5G", "rssi": -61, "secure": True},
    {"ssid": "VNPT-Tang2", "rssi": -70, "secure": True},
    {"ssid": "Cafe Hàng Xóm (free)", "rssi": -79, "secure": False},
    {"ssid": "TP-LINK_EXTENDER_9F3A2C_TenRatDaiKhongCoDauCach", "rssi": -84, "secure": True},
]


def set_scenario(name):
    with LOCK:
        STATE.clear()
        STATE.update(
            scenario=name,
            password=None if name == "setup" else PASSWORD,
            sessions={"mock-session"},
            auto_auth=name not in ("setup", "login"),  # kịch bản đã đăng nhập: không cần cookie
            wifi={
                "state": "not_configured" if name == "setup" else ("failed" if name == "wififail" else "connected"),
                "ssid": "" if name == "setup" else "Nha-Minh-2.4G",
                "ip": "" if name in ("setup", "wififail") else "192.168.1.57",
                "rssi": -52,
                "hostname": "zgw",
                "error": "Sai mật khẩu WiFi" if name == "wififail" else "",
                "ap": {"active": name in ("setup", "wififail"), "ssid": "ZGW-5B74", "ip": "192.168.4.1"},
            },
            permit_until=time.time() + 151 if name == "joined" else 0,
            joins=[
                {"short_addr": 0x6A1F, "ieee": "a4:c1:38:9e:12:4b:7f:01", "t": time.time() - 40},
                {"short_addr": 0x3C02, "ieee": "a4:c1:38:0d:77:e2:10:9c", "t": time.time() - 380},
                {"short_addr": 0xE5B0, "ieee": "", "t": time.time() - 2900},
            ] if name == "joined" else [],
        )


def push_event(ev):
    with LOCK:
        EVENTS.append((len(EVENTS) + 1, json.dumps(ev)))


def status():
    s = STATE
    left = max(0, int(round(s["permit_until"] - time.time())))
    return {
        "firmware": {"version": "ecd719f", "build": "Dec 15 2026 19:40:12", "idf": "v5.5.1",
                     "zigbee": "v2.1.1-880a203a-a8d152dd"},
        "system": {"chip": "ESP32-C6 rev v0.2", "mac": "ac:eb:e6:da:5b:74", "uptime_s": int(time.time() - BOOT) + 93784,
                   "heap_free": 302112, "heap_min": 287440, "reset_reason": "Cắm điện"},
        "wifi": s["wifi"],
        "zigbee": {"state": "off" if s["wifi"]["ap"]["active"] else "running",  # chế độ cài đặt: Zigbee tạm tắt
                   "channel": 15, "pan_id": 0x327A, "ext_pan_id": "ac:eb:e6:ff:fe:da:5b:74",
                   "short_addr": 0, "permit_join_s": left, "permit_total_s": 180,
                   "recent_joins": [{"short_addr": j["short_addr"], "ieee": j["ieee"], "ago_s": int(time.time() - j["t"])}
                                    for j in s["joins"]]},
    }


class Handler(SimpleHTTPRequestHandler):
    def __init__(self, *a, **kw):
        super().__init__(*a, directory=WEB_DIR, **kw)

    def log_message(self, fmt, *args):
        pass

    def _session(self):
        if STATE["auto_auth"]:
            return "mock-session"
        for part in (self.headers.get("Cookie") or "").split(";"):
            k, _, v = part.strip().partition("=")
            if k == "zgw_sid" and v in STATE["sessions"]:
                return v
        return None

    def _json(self, code, data=None, cookie=None):
        body = json.dumps(data if data is not None else {}).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        if cookie:
            self.send_header("Set-Cookie", cookie)
        self.end_headers()
        self.wfile.write(body)

    def _body(self):
        n = int(self.headers.get("Content-Length") or 0)
        return json.loads(self.rfile.read(n) or b"{}")

    def do_GET(self):
        url = urlparse(self.path)
        q = parse_qs(url.query)
        if "scenario" in q:
            set_scenario(q["scenario"][0])
        if url.path == "/ws":
            return self._ws()
        if url.path == "/api/session":
            return self._json(200, {"setup_required": STATE["password"] is None, "authenticated": bool(self._session()),
                                    "ap_mode": STATE["wifi"]["ap"]["active"]})
        if url.path.startswith("/api/") and not self._session():
            return self._json(401, {"error": "Chưa đăng nhập"})
        if url.path == "/api/status":
            return self._json(200, status())
        if url.path == "/api/wifi/scan":
            time.sleep(1.2)
            return self._json(200, {"networks": NETWORKS})
        if url.path.startswith("/api/"):
            return self._json(404, {"error": "Không có API này"})
        self.path = url.path
        return super().do_GET()

    def do_POST(self):
        url = urlparse(self.path)
        body = self._body()
        time.sleep(0.3)
        if url.path == "/api/setup":
            if STATE["password"] is not None:
                return self._json(409, {"error": "Đã đặt mật khẩu"})
            STATE["password"] = body.get("password")
            STATE["sessions"].add("mock-session")
            return self._json(200, {}, "zgw_sid=mock-session; Path=/; HttpOnly; SameSite=Strict")
        if url.path == "/api/login":
            if body.get("password") != STATE["password"]:
                return self._json(401, {"error": "Mật khẩu chưa đúng"})
            STATE["sessions"].add("mock-session")
            return self._json(200, {}, "zgw_sid=mock-session; Path=/; HttpOnly; SameSite=Strict")
        if not self._session():
            return self._json(401, {"error": "Chưa đăng nhập"})
        if url.path == "/api/logout":
            STATE["sessions"].clear()
            STATE["auto_auth"] = False
            return self._json(200, {}, "zgw_sid=; Path=/; Max-Age=0")
        if url.path == "/api/password":
            if body.get("current") != STATE["password"]:
                return self._json(401, {"error": "Mật khẩu hiện tại chưa đúng"})
            STATE["password"] = body.get("new")
            return self._json(200)
        if url.path == "/api/wifi":
            ssid = body.get("ssid", "")
            w = STATE["wifi"]
            w.update(state="connecting", ssid=ssid, ip="", error="")

            def finish():
                time.sleep(3)
                if body.get("password") == "sai-mat-khau":
                    w.update(state="failed", error="Sai mật khẩu WiFi")
                else:
                    w.update(state="connected", ip="192.168.1.57", rssi=-50)
                push_event({"type": "wifi", "wifi": w})

            threading.Thread(target=finish, daemon=True).start()
            return self._json(202)
        if url.path == "/api/zigbee/permit":
            sec = int(body.get("seconds", 0))
            STATE["permit_until"] = time.time() + sec if sec else 0
            push_event({"type": "permit_join", "seconds": sec, "total": sec or 180})
            if sec:
                def join_later():
                    time.sleep(6)
                    if STATE["permit_until"] > time.time():
                        j = {"short_addr": 0x9D41, "ieee": "a4:c1:38:55:01:aa:3e:02", "t": time.time()}
                        STATE["joins"].insert(0, j)
                        push_event({"type": "device_joined", "short_addr": j["short_addr"], "ieee": j["ieee"]})
                threading.Thread(target=join_later, daemon=True).start()
            return self._json(200, {"permit_join_s": sec, "permit_total_s": sec or 180})
        if url.path == "/api/reboot":
            return self._json(202)
        return self._json(404, {"error": "Không có API này"})

    def _ws(self):
        key = self.headers.get("Sec-WebSocket-Key", "")
        accept = base64.b64encode(hashlib.sha1((key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode()).digest()).decode()
        self.send_response(101)
        self.send_header("Upgrade", "websocket")
        self.send_header("Connection", "Upgrade")
        self.send_header("Sec-WebSocket-Accept", accept)
        self.end_headers()
        seen = len(EVENTS)
        try:
            while True:
                time.sleep(0.3)
                with LOCK:
                    new = EVENTS[seen:]
                    seen = len(EVENTS)
                for _, msg in new:
                    data = msg.encode()
                    hdr = bytes([0x81, len(data)]) if len(data) < 126 else bytes([0x81, 126]) + len(data).to_bytes(2, "big")
                    self.wfile.write(hdr + data)
                    self.wfile.flush()
        except (BrokenPipeError, ConnectionResetError):
            pass


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--port", type=int, default=8080)
    ap.add_argument("--scenario", default="fresh", choices=["setup", "login", "fresh", "joined", "wififail"])
    args = ap.parse_args()
    set_scenario(args.scenario)
    srv = ThreadingHTTPServer(("127.0.0.1", args.port), Handler)
    srv.daemon_threads = True
    print(f"Mock gateway: http://127.0.0.1:{args.port}/ (kịch bản {args.scenario})", flush=True)
    srv.serve_forever()


if __name__ == "__main__":
    main()
