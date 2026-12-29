#!/usr/bin/env python3
"""Plays a Wi-Fi device (an ESP32 board with relays and inputs) talking to the gateway, as described in
docs/WIFI_DEVICE_PROTOCOL.md. Reference implementation for board firmware, and a test tool.

Run:   python3 tools/fake_wifi_device.py                      # finds the gateway by broadcast
       python3 tools/fake_wifi_device.py --host hgw.local --eps switch,switch,contact
       python3 tools/fake_wifi_device.py --dry-run            # no network: print the packets it would send

Then press "Add Wi-Fi device" on the gateway web and accept the board.
Keys: 1–9 flip that endpoint (relay on/off, input active/inactive; like pressing the board's button or opening a door),
      s = send state now, h = say hello again, f = forget the key (like a factory reset), q = quit.
The key is kept in ~/.cache/zgw-fake-<mac>.json so the board stays paired across runs.
"""

import argparse
import hashlib
import hmac
import json
import os
import random
import select
import socket
import sys
import time

PORT = 47800
HELLO_S = 2.0
HEARTBEAT_S = 30.0
RESEND_S = 0.3
RESENDS = 3
ORPHAN_HELLOS = 5
LOST_AFTER = 3  # messages without an answer: the gateway is gone, say hello again


def tag(key, body):
    return hmac.new(key, body.encode(), hashlib.sha256).hexdigest()[:32]


def seal(body, key):
    return body if key is None else f"{body}\n{tag(key, body)}"


def open_(data):
    text = data.decode()
    if "\n" in text:
        body, t = text.rsplit("\n", 1)
        return body, t.strip()
    return text.strip(), None


class Board:
    def __init__(self, a):
        self.mac = a.mac.lower().replace(":", "")
        self.model, self.fw = a.model, "fake-1.0"
        self.eps = [{"ep": i + 1, "kind": k} for i, k in enumerate(a.eps.split(","))]
        self.state = {e["ep"]: {"ep": e["ep"], **self.initial(e["kind"])} for e in self.eps}
        self.store = os.path.expanduser(f"~/.cache/zgw-fake-{self.mac}.json")
        self.key = self.load_key()
        self.dry = a.dry_run
        self.fixed_host = a.host
        self.gw = None if a.host is None else (socket.gethostbyname(a.host) if not self.dry else a.host, PORT)
        self.sock = None
        if not self.dry:
            self.sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
            self.sock.setsockopt(socket.SOL_SOCKET, socket.SO_BROADCAST, 1)
            self.sock.bind(("0.0.0.0", 0))
        self.t0 = time.time()
        self.start_session()
        self.hellos = 0
        self.pending = None  # (n, datagram, resends_left, next_at) of a state waiting for its ack
        self.unanswered = 0
        self.last_cmd = 0
        self.next_hello = 0.0
        self.next_heartbeat = time.time() + HEARTBEAT_S

    @staticmethod
    def initial(kind):
        if kind == "switch":
            return {"on": False}
        if kind == "climate":
            return {"temperature": 24.5, "humidity": 60.0}
        if kind == "dust":
            return {"pm25": 18.0, "pm1": 11.0, "pm10": 24.0}
        return {"active": False}

    def load_key(self):
        try:
            with open(self.store) as f:
                return bytes.fromhex(json.load(f)["key"])
        except (OSError, ValueError, KeyError):
            return None

    def save_key(self):
        os.makedirs(os.path.dirname(self.store), exist_ok=True)
        if self.key is None:
            try:
                os.remove(self.store)
            except OSError:
                pass
            return
        with open(self.store, "w") as f:
            json.dump({"key": self.key.hex()}, f)

    def start_session(self):
        self.s = random.getrandbits(32)
        self.tx = 0
        self.rx = 0
        self.connected = False

    def next_n(self):
        self.tx += 1
        return self.tx

    def dest(self):
        return self.gw or ("255.255.255.255", PORT)

    def send(self, msg):
        body = json.dumps(msg, separators=(",", ":"))
        d = seal(body, self.key)
        print(f"→ {d}")
        if not self.dry:
            self.sock.sendto(d.encode(), self.dest())
        return d

    # ----- messages -----
    def hello(self):
        self.hellos += 1
        self.send({"t": "hello", "dev": self.mac, "s": self.s, "n": self.next_n(), "model": self.model, "fw": self.fw, "eps": self.eps})
        self.next_hello = time.time() + HELLO_S

    def hw(self):
        return {"temp": round(random.uniform(45, 50), 1), "rssi": random.randint(-65, -55), "up": int(time.time() - self.t0),
                "heap": 150000, "heap_total": 290000, "reset": "Power on"}

    def send_state(self, eps=None):
        if not self.connected:
            return
        st = [self.state[e] for e in (eps or self.state)]
        n = self.next_n()
        m = {"t": "state", "dev": self.mac, "s": self.s, "n": n, "st": st}
        if eps is None:
            m["hw"] = self.hw()
        d = self.send(m)
        self.pending = (n, d, RESENDS, time.time() + RESEND_S)

    def on_packet(self, data, src):
        try:
            body, t = open_(data)
            m = json.loads(body)
        except (UnicodeDecodeError, ValueError):
            return
        if m.get("t") == "rehello":
            print("← rehello: the gateway has no session with us")
            self.start_session()
            self.hello()
            return
        if m.get("s") != self.s or not isinstance(m.get("n"), int) or m["n"] <= self.rx or t is None:
            print(f"✗ dropped (other session, replay or no tag): {body}")
            return
        new_key = m.get("t") == "welcome" and "key" in m and (self.key is None or self.hellos >= ORPHAN_HELLOS)
        key = bytes.fromhex(m["key"]) if new_key else self.key
        if key is None or not hmac.compare_digest(tag(key, body), t):
            print(f"✗ dropped (bad tag): {body}")
            return
        print(f"← {body}")
        self.rx = m["n"]
        self.hellos = 0
        self.unanswered = 0
        if self.fixed_host is None:
            self.gw = src  # answer where the gateway is
        if new_key:
            self.key = key
            self.save_key()
            print("✓ paired, key saved")
        t_ = m["t"]
        if t_ == "welcome":
            self.connected = True
            self.send_state()
        elif t_ == "ack":
            if self.pending and self.pending[0] == m.get("ack"):
                self.pending = None
        elif t_ == "cmd":
            ep, c = m.get("ep"), m.get("c", 0)
            st = self.state.get(ep)
            ok = st is not None and "on" in st and m.get("cmd") in ("on", "off", "toggle")
            if ok and c > self.last_cmd:
                self.last_cmd = c
                st["on"] = {"on": True, "off": False}.get(m["cmd"], not st["on"])
                print(f"★ relay {ep} is now {'ON' if st['on'] else 'off'}")
            res = {"t": "result", "dev": self.mac, "s": self.s, "n": self.next_n(), "c": c, "ok": ok}
            if not ok:
                res["error"] = "No such relay"
            self.send(res)
            if ok:
                self.send_state([ep])
        elif t_ == "bye":
            print("✓ removed from the gateway, key forgotten")
            self.key = None
            self.save_key()
            self.start_session()

    def tick(self):
        now = time.time()
        if not self.connected and now >= self.next_hello:
            if self.hellos >= LOST_AFTER and self.fixed_host is None:
                self.gw = None  # back to broadcast
            self.hello()
        if self.pending and now >= self.pending[3]:
            n, d, left, _ = self.pending
            if left > 0:
                print(f"→ (resend) {d}")
                if not self.dry:
                    self.sock.sendto(d.encode(), self.dest())
                self.pending = (n, d, left - 1, now + RESEND_S)
            else:
                self.pending = None
                self.unanswered += 1
                if self.unanswered >= LOST_AFTER:
                    print("✗ the gateway stopped answering, saying hello again")
                    self.start_session()
        if self.connected and now >= self.next_heartbeat:
            self.next_heartbeat = now + HEARTBEAT_S
            self.send_state()

    def key_press(self, ch):
        if ch.isdigit() and int(ch) in self.state:
            st = self.state[int(ch)]
            for k in ("on", "active"):
                if k in st:
                    st[k] = not st[k]
                    print(f"★ endpoint {ch}: {k} = {st[k]}")
            if "temperature" in st:
                st["temperature"] = round(st["temperature"] + 0.5, 1)
                print(f"★ endpoint {ch}: temperature = {st['temperature']}")
            self.send_state([int(ch)])
        elif ch == "s":
            self.send_state()
        elif ch == "h":
            self.start_session()
            self.hello()
        elif ch == "f":
            self.key = None
            self.save_key()
            self.start_session()
            print("key forgotten: press Add Wi-Fi device on the gateway to pair again")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--host", help="gateway address (default: find it by broadcast)")
    ap.add_argument("--mac", default="02:fa:6e:00:00:01", help="WiFi MAC of the fake board")
    ap.add_argument("--model", default="FAKE-C3")
    ap.add_argument("--eps", default="switch,switch,contact", help="endpoint kinds: switch, contact, water, motion, smoke, climate…")
    ap.add_argument("--dry-run", action="store_true", help="no network: print the packets it would send")
    a = ap.parse_args()
    b = Board(a)
    print(f"Board {b.mac}, endpoints {[e['kind'] for e in b.eps]}, {'paired' if b.key else 'not paired'}")
    if a.dry_run:
        b.hello()
        b.connected = True
        b.key_press("1")
        print("(dry run: nothing sent)")
        return
    tty = sys.stdin.isatty()
    if tty:
        import termios
        import tty as tty_mod
        old = termios.tcgetattr(sys.stdin)
        tty_mod.setcbreak(sys.stdin.fileno())
    try:
        while True:
            r, _, _ = select.select([b.sock, sys.stdin] if tty else [b.sock], [], [], 0.05)
            if b.sock in r:
                data, src = b.sock.recvfrom(1024)
                b.on_packet(data, src)
            if sys.stdin in r:
                ch = sys.stdin.read(1)
                if ch in ("q", ""):
                    break
                b.key_press(ch)
            b.tick()
    except KeyboardInterrupt:
        pass
    finally:
        if tty:
            termios.tcsetattr(sys.stdin, termios.TCSADRAIN, old)


if __name__ == "__main__":
    main()
