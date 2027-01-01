#!/usr/bin/env python3
"""Mock server for the gateway API, for working on the web UI on a computer without flashing the board.

Run:   python3 tools/web_mock_server.py --port 8080 --scenario fresh
Open:  http://127.0.0.1:8080/

Scenarios (--scenario):
  setup    no password set yet, setup WiFi active (gateway powered on for the first time)
  login    set up, browser not logged in (password: 12345678)
  fresh    logged in, no devices yet
  joined   logged in, 3 devices (1 not interviewed), pairing open
  mesh     logged in, 12-device network: routers, battery devices, weak signal, signal map, 3 Wi-Fi boards
  wififail logged in, WiFi cannot connect
  nozigbee logged in, gateway on an ESP32-S3 (no Zigbee radio), 3 Wi-Fi boards
Add ?scenario=<name> to any URL to switch scenario while running.

Wi-Fi devices (docs/WIFI_DEVICE_PROTOCOL.md): "Add Wi-Fi device" lists 2 fake boards asking to join a few seconds
after the window opens; accepting one adds it to the device list.

External API (docs/API.md) for other controllers: every scenario has one key, printed at start:
  curl -H "Authorization: Bearer $KEY" http://127.0.0.1:8080/api/v1/things
"""

import argparse
import base64
import hashlib
import json
import os
import random
import re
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
MOCK_KEY = "zgw_" + "0123456789abcdef" * 4

NETWORKS = [
    {"ssid": "MyHome-2.4G", "rssi": -48, "secure": True},
    {"ssid": "MyHome-5G", "rssi": -61, "secure": True},
    {"ssid": "VNPT-Floor2", "rssi": -70, "secure": True},
    # Non-ASCII SSID on purpose: exercises UTF-8 network names in the WiFi list
    {"ssid": "Cafe Hàng Xóm (free)", "rssi": -79, "secure": False},
    {"ssid": "TP-LINK_EXTENDER_9F3A2C_VeryLongNameWithoutAnySpaces", "rssi": -84, "secure": True},
]


def set_scenario(name):
    with LOCK:
        STATE.clear()
        STATE.update(
            scenario=name,
            password=None if name == "setup" else PASSWORD,
            sessions={"mock-session"},
            auto_auth=name not in ("setup", "login"),  # logged-in scenarios: no cookie needed
            wifi={
                "state": "not_configured" if name == "setup" else ("failed" if name == "wififail" else "connected"),
                "ssid": "" if name == "setup" else "MyHome-2.4G",
                "ip": "" if name in ("setup", "wififail") else "192.168.1.57",
                "rssi": -52, "bssid": "a8:02:db:24:45:03", "channel": 3, "roams": 1, "connected_s": 5420,
                "hostname": "hgw",
                "error": "Wrong WiFi password" if name == "wififail" else "",
                "ap": {"active": name in ("setup", "wififail"), "ssid": "ZGW-5B74", "ip": "192.168.4.1"},
            },
            permit_until=time.time() + 151 if name == "joined" else 0,
            permit_via=None,
            permit_asked=0,
            permit_on=[],
            wpair_until=0,  # "Add Wi-Fi device" window end (time.time())
            wpair_t=0,      # when it opened: fake boards start asking a few seconds later
            wcands=[_wcand("34:85:18:7a:c2:10", "C3-RELAY2", ["switch", "switch", "contact"], "192.168.1.84"),
                    _wcand("34:85:18:7a:9e:44", "C3-SENSOR", ["water", "climate"], "192.168.1.91")],
            move=None,  # safe channel move: {"phase", "from", "to", "t", "devices": [{"ieee", "state"}], "note"}
            joins=[
                {"short_addr": 0x6A1F, "ieee": "a4:c1:38:9e:12:4b:7f:01", "t": time.time() - 40},
                {"short_addr": 0x3C02, "ieee": "a4:c1:38:0d:77:e2:10:9c", "t": time.time() - 380},
                {"short_addr": 0xE5B0, "ieee": "", "t": time.time() - 2900},
            ] if name == "joined" else [],
            devices=[d for d in mesh_devices("mesh") if d.get("wifi")] if name == "nozigbee" else mesh_devices(name),
            map_scanned=time.time() - 600 if name in ("mesh", "joined") else 0,
            fw={"version": "ecd719f", "build": "Dec 15 2026 19:40:12", "partition": "ota_0"},
            led={"mode": "status" if name == "mesh" else "boot", "level": "medium", "activity": name == "mesh",
                 "rx_color": "#00c8ff", "tx_color": "#b400ff"},
            keys=[{"id": hashlib.sha256(MOCK_KEY.encode()).hexdigest()[:8], "label": "Hall panel (mock)", "key": MOCK_KEY,
                   "created": time.time() - 86400, "used": 0}],
        )


# ---------- External API (same rules as firmware-rs/src/api.rs and crates/zgw-core/src/api.rs) ----------
ALARM_KINDS = ("contact", "water", "smoke", "motion", "gas", "co", "vibration", "other")
COMMANDS = {"switch": ["on", "off", "toggle"], "cover": ["open", "close", "stop", "position"],
            "fan": ["on", "off", "toggle", "low", "medium", "high", "auto"]}
FAN_SPEED = {"off": 0, "low": 35, "medium": 60, "high": 100, "auto": 35}


def thing_id(ieee, ep):
    return f"{ieee.replace(':', '')}-{ep}"


def wifi_things(d):
    out = []
    for e in d["wifi"]["eps"]:
        k = e["kind"]
        st = ({"on": e["on"]} if k == "switch" else
              {"temperature": e["temperature"], "humidity": e["humidity"]} if k == "climate" else
              {"pm25": e["pm25"], "pm1": e["pm1"], "pm10": e["pm10"]} if k == "dust" else
              {"on": e["on"], "mode": e["mode"], "speed": e["speed"]} if k == "fan" else
              {} if k == "ir" else
              {"active": e["active"], "tamper": e["tamper"], "battery_low": e["battery_low"]})
        out.append({"id": thing_id(d["ieee"], e["ep"]), "ieee": d["ieee"], "ep": e["ep"], "name": d["name"] or d["model"] or "Wi-Fi device",
                    "model": d["model"], "kind": k, "commands": COMMANDS.get(k, []), "online": not d["offline"],
                    "battery": None, "state": st})
    return out


def with_hw(t):
    """Things as GET /api/v1/things returns them: with the hardware status, which events leave out."""
    d = next(d for d in STATE["devices"] if d["ieee"] == t["ieee"])
    return dict(t, hardware=d["wifi"]["hw"] if d.get("wifi") else d.get("hw"))


def device_things(d):
    if d.get("wifi"):
        return wifi_things(d)
    eps = d.get("endpoints") or []
    out = {}

    def add(ep, kind):
        out.setdefault(ep, kind)

    for e in eps:
        if 0x0102 in e["in"]:
            add(e["ep"], "cover")
        elif 0x0006 in e["in"]:
            add(e["ep"], "switch")
    fallback = eps[0]["ep"] if eps else 1
    first = lambda cl: next((e["ep"] for e in eps if cl in e["in"]), None)
    if d.get("alarm"):
        add(first(0x0500) or fallback, d["alarm"]["kind"])
    s = d.get("sensor") or {}
    if s.get("temperature") is not None or s.get("humidity") is not None:
        add(first(0x0402) or first(0x0405) or fallback, "climate")
    if d.get("remote"):
        add(fallback, "button")
    first_switch = next((ep for ep, k in sorted(out.items()) if k == "switch"), None)
    things = []
    for ep, kind in sorted(out.items()):
        st = {}
        if kind == "switch":
            st["on"] = next((e.get("on") for e in eps if e["ep"] == ep), None)
            if ep == first_switch and d.get("power"):
                st.update({k: d["power"].get(k) for k in ("power", "voltage", "current", "energy")})
        elif kind == "cover":
            st["position"] = d["cover"]["open_pct"] if d.get("cover") else None
        elif kind in ALARM_KINDS:
            a = d["alarm"]
            st.update(active=a["active"] if a["known"] else None, tamper=a["tamper"], battery_low=a["battery_low"])
        elif kind == "climate":
            st.update(temperature=s.get("temperature"), humidity=s.get("humidity"))
        elif kind == "button":
            last = d["remote"].get("last")
            st["last"] = {"button": last["button"], "press": last["press"]} if last else None
        things.append({"id": thing_id(d["ieee"], ep), "ieee": d["ieee"], "ep": ep, "name": d["name"] or d["model"] or "Device",
                       "model": d["model"], "kind": kind, "commands": COMMANDS.get(kind, []), "online": not d["offline"],
                       "battery": s.get("battery"), "state": st})
    return things


def all_things():
    return [t for d in STATE["devices"] for t in device_things(d)]


def onoff_later(dev, ep, state):
    """Device answers an on/off command (no answer when offline: error after 3 s, like the firmware)."""
    def answer():
        zb = not dev.get("wifi")
        if zb:
            push_event({"type": "traffic", "src": 0, "dst": dev["short_addr"]})
        time.sleep(3 if dev["offline"] else 0.4 if zb else 0.15)
        ok = not dev["offline"]
        if zb:
            push_event({"type": "delivery", "dst": dev["short_addr"], "ok": ok})
        if ok:
            if zb:
                push_event({"type": "traffic", "src": dev["short_addr"], "dst": 0})
            ep["on"] = (not ep["on"]) if state == "toggle" else state == "on"
            if not zb:
                wifi_switch_ep(dev, ep["ep"])["on"] = ep["on"]
            if dev.get("power"):
                dev["power"]["power"] = 61.0 if ep["on"] else 0
        push_event({"type": "onoff_result", "ieee": dev["ieee"], "ep": ep["ep"], "ok": ok,
                    "error": "" if ok else "Device did not respond"})
        if ok:
            push_event({"type": "devices"})

    threading.Thread(target=answer, daemon=True).start()


def measure_later(dev, e, on):
    """Dust sensor that rests: starts up (3 s here), then sends live values."""
    def run():
        e["measure"] = "warmup" if on else "idle"
        push_event({"type": "onoff_result", "ieee": dev["ieee"], "ep": e["ep"], "ok": True, "error": ""})
        push_event({"type": "devices"})
        if on:
            time.sleep(3)
            if e["measure"] == "warmup":
                e["measure"] = "live"
                e["pm25"] += 7
                push_event({"type": "devices"})

    threading.Thread(target=run, daemon=True).start()


def fan_later(dev, e, cmd):
    def run():
        time.sleep(0.3)
        mode = {"on": "medium", "toggle": "off" if e["on"] else "medium"}.get(cmd, cmd)
        e.update(mode=mode, on=mode != "off", speed=FAN_SPEED[mode])
        push_event({"type": "onoff_result", "ieee": dev["ieee"], "ep": e["ep"], "ok": True, "error": ""})
        push_event({"type": "devices"})

    threading.Thread(target=run, daemon=True).start()


def ir_later(dev, e, cmd):
    def run():
        time.sleep(0.3)
        print(f"IR {cmd}", flush=True)
        push_event({"type": "onoff_result", "ieee": dev["ieee"], "ep": e["ep"], "ok": True, "error": ""})

    threading.Thread(target=run, daemon=True).start()


def wifi_fan(dev, ep):
    return next((e for e in (dev.get("wifi") or {}).get("eps", []) if e["ep"] == ep and e["kind"] == "fan"), None)


def rejoin_later(dev):
    """Pick parent again: the sensor wakes up after a few seconds, rejoins, and takes the closest router (or stays)."""
    def run():
        j = dev["rejoin"]
        for phase, wait in (("sent", 5), ("joined", 4), ("done", 4)):
            time.sleep(wait)
            if dev["rejoin"] is not j:
                return  # stopped
            j.update(phase=phase, phase_s=0)
            if phase == "sent":
                j["tries"] = 1
                push_event({"type": "traffic", "src": 0, "dst": dev["short_addr"]})
            if phase == "done":
                routers = [d["short_addr"] for d in STATE["devices"] if d["type"] == "router" and not d["offline"]]
                j["to"] = next((r for r in routers if r != j["from"]), j["from"])
                dev["parent"] = j["to"]
            push_event({"type": "rejoin", "ieee": dev["ieee"], "phase": phase})

    threading.Thread(target=run, daemon=True).start()


def cover_later(dev, act, pos):
    """The gateway sends the command; an offline shutter never acknowledges it (lost after a few seconds)."""
    c = dev["cover"]

    def move():
        push_event({"type": "traffic", "src": 0, "dst": dev["short_addr"]})
        time.sleep(3 if dev["offline"] else 0.3)
        push_event({"type": "delivery", "dst": dev["short_addr"], "ok": not dev["offline"]})
        if dev["offline"]:
            return
        time.sleep(1.2)
        if act != "stop":
            c["open_pct"] = {"open": 100, "close": 0}.get(act, pos)
            c["updated_s"] = 0
            push_event({"type": "devices"})

    threading.Thread(target=move, daemon=True).start()


def _dev(sa, ieee, name, manuf, model, typ, power, lqi, parent, rssi=None, seen=30, interviewed=True, tries=1, sensor=None,
         endpoints=None, offline=False, meter=None, remote=None, alarm=None, cover=None, hw=None, saved=None):
    return {"ieee": ieee, "short_addr": sa, "name": name, "manufacturer": manuf if interviewed else "",
            "model": model if interviewed else "", "type": typ, "power_source": power, "interviewed": interviewed,
            "interview_tries": tries, "last_seen_s": seen, "lqi": lqi, "rssi": rssi, "parent": parent, "sensor": sensor,
            "endpoints": endpoints, "offline": offline, "power": meter, "remote": remote, "alarm": alarm, "cover": cover,
            "rejoin": None, "hidden": 0, "position": None, "hw": hw, "saved": saved}


# Alarm sensor (IAS zone): kind, state; active None = no report yet
HAZARDS = ("water", "smoke", "gas", "co")


def _alarm(kind, active=None, changed=-1, tamper=False, battery_low=False, actions=None):
    return {"kind": kind, "hazard": kind in HAZARDS, "known": active is not None, "active": active, "tamper": tamper,
            "battery_low": battery_low, "trouble": False, "changed_s": changed, "actions": actions or []}


# Wireless buttons (TS004x scene switches): buttons, press kinds offered, last press, actions assigned to them
def _remote(buttons, last=None, actions=None):
    return {"buttons": buttons, "presses": ["single", "double", "hold"], "last": last, "actions": actions or []}


# Endpoints and clusters as reported by the firmware (Active_EP + Simple_Desc). TS011F: On/Off + metering; TS0003: 3-gang On/Off.
def _plug_eps(on):
    return [{"ep": 1, "in": [0x0000, 0x0003, 0x0004, 0x0005, 0x0006, 0x0702, 0x0B04, 0xE000, 0xE001], "out": [0x0019, 0x000A], "on": on}]


def _gang_eps(states):
    return [{"ep": i + 1, "in": [0x0000, 0x0003, 0x0004, 0x0005, 0x0006] if i == 0 else [0x0004, 0x0005, 0x0006], "out": [0x0019] if i == 0 else [],
             "on": st} for i, st in enumerate(states)]


# Wi-Fi board, same shape as /api/devices in the firmware (web.rs wdev_json): relays as On/Off endpoints
def _wifi_ieee(mac):
    b = mac.split(":")
    return ":".join(b[:3] + ["ff", "fe"] + b[3:])


def _wep(ep, kind, **st):
    e = {"ep": ep, "kind": kind, "name": "", "hazard": kind in HAZARDS, "on": None, "active": None, "tamper": False,
         "battery_low": False, "temperature": None, "humidity": None, "pm25": None, "pm1": None, "pm10": None, "measure": None, "mode": None, "speed": None}
    e.update(st)
    return e


def _wifi(mac, name, model, eps, ip, seen=8, offline=False, hw=None):
    return {"ieee": _wifi_ieee(mac), "short_addr": None, "name": name, "hidden": 0, "position": None, "manufacturer": "",
            "model": model, "type": "wifi", "power_source": 1, "interviewed": True, "interview_tries": 0,
            "last_seen_s": seen, "lqi": None, "rssi": None, "parent": None, "sensor": None,
            "endpoints": [{"ep": e["ep"], "name": e["name"], "in": [6], "out": [], "on": e["on"]} for e in eps if e["kind"] == "switch"],
            "offline": offline, "power": None, "remote": None, "alarm": None, "cover": None, "rejoin": None,
            "wifi": {"mac": mac, "ip": None if offline else ip, "fw": "0.1.0", "eps": eps, "hw": hw}}


def _whw(temp, rssi, up, reset="Power on"):
    return {"temp_c": temp, "rssi": rssi, "uptime_s": up, "heap_free": 148000, "heap_total": 292000, "reset_reason": reset}


def _wcand(mac, model, kinds, ip):
    return {"mac": mac, "ieee": _wifi_ieee(mac), "model": model, "fw": "0.1.0", "ip": ip, "ago_s": 1, "paired": False,
            "eps": [{"ep": i + 1, "kind": k} for i, k in enumerate(kinds)]}


def wifi_switch_ep(dev, ep):
    # The Wi-Fi endpoint list and the On/Off endpoint copy must stay in step
    return next(e for e in dev["wifi"]["eps"] if e["ep"] == ep)


def mesh_devices(name):
    """Sample data: a ~15-device Tuya network, 3 routers, with weak-signal and not-yet-interviewed devices."""
    if name == "joined":
        return [
            _dev(0x6A1F, "a4:c1:38:9e:12:4b:7f:01", "", "_TZ3000_okaz9tjs", "TS011F", "router", 1, 168, 0, -58, 12),
            _dev(0x3C02, "a4:c1:38:0d:77:e2:10:9c", "Front door sensor", "_TZ3000_26fmupbb", "TS0203", "end_device", 3, 96, 0x6A1F, None, 380),
            _dev(0xE5B0, "a4:c1:38:55:01:aa:3e:02", "", "", "", "unknown", -1, None, None, None, -1, False, 2),
        ]
    if name != "mesh":
        return []
    R1, R2, R3 = 0x1A2B, 0x4C11, 0x7D02
    return [
        _dev(R1, "a4:c1:38:11:22:33:44:01", "Living room plug", "_TZ3000_okaz9tjs", "TS011F", "router", 1, 182, 0, -54, 4,
             endpoints=_plug_eps(True), meter={"power": 61.0, "voltage": 228.4, "current": 0.268, "energy": 12.47, "updated_s": 8},
             hw={"temp_c": 41, "updated_s": 70}),
        _dev(R2, "a4:c1:38:11:22:33:44:02", "Kitchen 3-gang switch", "_TZ3000_wkr3jqmr", "TS0003", "router", 1, 141, 0, -63, 9,
             endpoints=_gang_eps([True, False, None])),
        _dev(R3, "a4:c1:38:11:22:33:44:03", "Upstairs bedroom plug by the window", "_TZ3000_cphmq0q7", "TS011F", "router", 1, 74, R1, None, 210,
             endpoints=_plug_eps(False), offline=True, meter={"power": 0, "voltage": 226.1, "current": 0, "energy": 3.08, "updated_s": 240}),
        _dev(0x220C, "a4:c1:38:11:22:33:44:0f", "Stairs switch", "_TZ3000_ji4araar", "TS0001", "router", 1, 126, R2, None, 30,
             endpoints=_gang_eps([False])),
        _dev(0x2201, "a4:c1:38:11:22:33:44:04", "Front door sensor", "_TZ3000_26fmupbb", "TS0203", "end_device", 3, 160, 0, -60, 300,
             sensor={"battery": 64, "voltage": 2.8, "updated_s": 300}, alarm=_alarm("contact", True, 300)),
        _dev(0x2202, "a4:c1:38:11:22:33:44:05", "Hallway motion", "_TZ3000_mcxw5ehu", "TS0202", "end_device", 3, 128, R1, None, 95,
             alarm=_alarm("motion", False, 95, battery_low=True)),
        _dev(0x2211, "a4:c1:38:11:22:33:44:13", "Kitchen sink leak sensor", "_TZ3000_k4ej3ww2", "TS0207", "end_device", 3, 150, R2, None, 25,
             alarm=_alarm("water", True, 25, actions=[{"button": 1, "press": "alarm", "target": "a4:c1:38:11:22:33:44:01", "ep": 1, "cmd": "off"}])),
        # Not heard since the gateway restarted: only the values it kept
        _dev(0x2214, "a4:c1:38:11:22:33:44:16", "Back window sensor", "_TZ3000_au1rjicn", "TS0203", "end_device", 3, None, None, None, -1,
             alarm=_alarm("contact"), saved={"active": False, "battery": 80}),
        _dev(0x2212, "a4:c1:38:11:22:33:44:14", "Bathroom leak sensor", "_TZ3000_upgcbody", "TS0207", "end_device", 3, 140, R1, None, 600,
             alarm=_alarm("water", False, 86000, tamper=True)),
        _dev(0x2213, "a4:c1:38:11:22:33:44:15", "Garage roller door", "_TZ3000_vd43bbfq", "TS130F", "router", 1, 170, 0, -55, 10,
             endpoints=[{"ep": 1, "in": [0x0000, 0x0003, 0x0004, 0x0005, 0x0006, 0x0102, 0xe001], "out": [0x0019], "on": None}],
             cover={"ep": 1, "open_pct": 40, "updated_s": 10}),
        _dev(0x2203, "a4:c1:38:11:22:33:44:06", "Bedroom temp/humidity", "_TZ3000_xr3htd96", "TS0201", "end_device", 3, 41, R3, None, 1260,
             sensor={"temperature": 27.84, "humidity": 71.3, "battery": 12, "voltage": 2.4, "updated_s": 1260}),
        _dev(0x220A, "a4:c1:38:11:22:33:44:0d", "Living room temp/humidity", "_TZ3000_xr3htd96", "TS0201", "end_device", 3, 132, R1, None, 95,
             sensor={"temperature": 24.5, "humidity": 58.06, "battery": 87, "voltage": 3.0, "updated_s": 95}),
        _dev(0x220B, "a4:c1:38:11:22:33:44:0e", "Attic temp/humidity", "_TZ3000_xr3htd96", "TS0201", "end_device", 3, 110, R2, None, -1,
             saved={"temperature": 21.22, "humidity": 58.1, "battery": 90}),
        _dev(0x2204, "a4:c1:38:11:22:33:44:07", "", "_TZE200_cwbvmsar", "TS0601", "end_device", 3, 103, R2, None, 610),
        _dev(0x2205, "a4:c1:38:11:22:33:44:08", "Living room curtain", "_TZE200_zah67ekd", "TS0601", "router", 1, 150, 0, -59, 15),
        _dev(0x2206, "a4:c1:38:11:22:33:44:09", "Kitchen ceiling light", "_TZ3210_mja6r5ix", "TS0505B", "router", 1, 133, R2, None, 40),
        _dev(0x2207, "a4:c1:38:11:22:33:44:0a", "Balcony watering valve", "_TZE200_sh1btabb", "TS0601", "end_device", 3, 55, R3, None, 3500),
        _dev(0x2208, "a4:c1:38:11:22:33:44:0b", "", "", "", "end_device", -1, 88, R2, None, 70, False, 3),
        _dev(0x2209, "a4:c1:38:11:22:33:44:0c", "Bedside button", "_TZ3000_ja5osu5g", "TS0041", "end_device", 3, 118, R3, None, 7200,
             remote=_remote(1, actions=[{"button": 1, "press": "single", "target": "a4:c1:38:11:22:33:44:03", "ep": 1, "cmd": "toggle"}])),
        _dev(0x2210, "a4:c1:38:11:22:33:44:12", "Hallway 3-button switch", "_TZ3000_sj7jbgks", "TS0043", "end_device", 3, 205, R1, None, 140,
             sensor={"battery": 100, "voltage": 3.0, "updated_s": 140},
             remote=_remote(3, last={"button": 2, "press": "double", "ago_s": 140}, actions=[
                 {"button": 1, "press": "single", "target": "a4:c1:38:11:22:33:44:01", "ep": 1, "cmd": "toggle"},
                 {"button": 2, "press": "double", "target": "a4:c1:38:11:22:33:44:02", "ep": 2, "cmd": "on"},
                 {"button": 3, "press": "hold", "target": "a4:c1:38:11:22:33:44:02", "ep": 3, "cmd": "off"}])),
        # Distant router: not in the gateway's neighbor table, nobody claims it as a child, only heard by other routers
        dict(_dev(0x5E10, "a4:c1:38:11:22:33:44:10", "Garage plug", "_TZ3000_okaz9tjs", "TS011F", "router", 1, 97, None, None, 20,
                  endpoints=_plug_eps(True)), _hear=[(R2, 97), (0x2206, 72)]),
        # Device with an unknown route (its parent is a router that did not answer the last scan)
        _dev(0x220D, "a4:c1:38:11:22:33:44:11", "Storage room smoke sensor", "_TZ3000_ntcy3xu1", "TS0205", "end_device", 3, None, None, None, 900,
             alarm=_alarm("smoke")),
        # Wi-Fi boards
        _wifi("34:85:18:6b:01:2c", "Garden gate", "C3-RELAY2",
              [_wep(1, "switch", on=True, name="Đèn cổng"), _wep(2, "switch", on=False), _wep(3, "contact", active=True, name="Cửa cổng chính")], "192.168.1.73",
              hw=_whw(48.5, -58, 266400)),
        _wifi("34:85:18:6b:44:90", "Pump room", "C3-PUMP",
              [_wep(1, "switch", on=False), _wep(2, "water", active=False), _wep(3, "climate", temperature=27.3, humidity=68.0)],
              "192.168.1.77", seen=21, hw=_whw(77.2, -79, 340, "Brownout")),
        _wifi("34:85:18:6b:7f:05", "Garage door", "C3-RELAY1", [_wep(1, "switch", on=False), _wep(2, "contact", active=False)],
              "192.168.1.80", seen=412, offline=True),
        _wifi("34:85:18:6b:91:3a", "Air monitor", "C3-DUST", [_wep(1, "dust", pm25=18.0, pm1=11.0, pm10=24.0, measure="live")], "192.168.1.81", hw=_whw(41.0, -52, 266400)),
        _wifi("34:85:18:6b:91:3c", "Air purifier", "C3-PURIFIER",
              [_wep(1, "fan", on=True, mode="auto", speed=35), _wep(2, "dust", pm25=12.0, pm1=8.0, pm10=15.0, measure="idle"), _wep(3, "ir")], "192.168.1.83"),
        _wifi("34:85:18:6b:91:3b", "Workshop", "C3-AIR",
              [_wep(1, "switch", on=True), _wep(2, "dust", pm25=139.0, pm1=95.0, pm10=164.0, measure="idle"), _wep(3, "dust", pm25=172.0), _wep(4, "dust")], "192.168.1.82"),
    ]


def mesh_links(devs):
    links = []
    routers = {d["short_addr"] for d in devs if d["type"] == "router"}
    for d in devs:
        if d["parent"] is None or d["lqi"] is None:
            continue
        rel_child = 1
        links.append({"from": d["parent"], "to": d["short_addr"], "lqi": d["lqi"], "relation": rel_child})
        if d["short_addr"] in routers:
            links.append({"from": d["short_addr"], "to": d["parent"], "lqi": min(255, d["lqi"] + 8), "relation": 0})
    for d in devs:
        for addr, lqi in d.get("_hear", []):
            links.append({"from": d["short_addr"], "to": addr, "lqi": lqi, "relation": 2})
    # routers that hear each other
    rs = sorted(r for r in routers if not any(d["short_addr"] == r and d.get("_hear") for d in devs))
    for i in range(len(rs)):
        for j in range(i + 1, len(rs)):
            if (rs[i] + rs[j]) % 3 == 0:
                links.append({"from": rs[i], "to": rs[j], "lqi": 60 + (rs[i] * 7 + rs[j]) % 120, "relation": 2})
    return links


def push_event(ev):
    with LOCK:
        EVENTS.append((len(EVENTS) + 1, json.dumps(ev)))


def traffic_loop():
    """Mesh scenario: devices report and the gateway polls now and then, like a live network (signal map animation)."""
    while True:
        time.sleep(random.uniform(0.4, 1.6))
        with LOCK:
            devs = STATE.get("devices", []) if STATE.get("scenario") == "mesh" else []
        if not devs:
            continue
        d = random.choice(devs)
        sa = d["short_addr"]
        if random.random() < 0.7:
            if not d["offline"]:  # an offline device says nothing
                push_event({"type": "traffic", "src": sa, "dst": 0})
        else:
            # The gateway polls it: acknowledged, or lost when it is offline (the firmware reports that after retries)
            push_event({"type": "traffic", "src": 0, "dst": sa})
            threading.Timer(0.3 if not d["offline"] else 2.5,
                            push_event, [{"type": "delivery", "dst": sa, "ok": not d["offline"]}]).start()


def move_json(s):
    m = s.get("move")
    if not m:
        return None
    ago = int(time.time() - m["t"])
    return {"phase": m["phase"], "from": m["from"], "to": m["to"], "started_s": ago, "phase_s": ago,
            "devices": m["devices"], "note": m.get("note"), "repair": m.get("repair", False),
            "move_in_s": 420 if m["phase"] == "notify" and all(d["state"] != "waiting" for d in m["devices"]) else None}


# ?move=<phase> previews each state of the channel move card
MOVE_PREVIEW = {
    "notify": ("notify", ["told", "waiting", "ignored"], None),
    "confirm": ("notify", ["told", "told", "ignored"], None),
    "stuck": ("verify", ["waiting"], None),
    "verify": ("verify", ["back", "waiting", "waiting"], None),
    "done": ("done", ["back", "back", "back"], None),
    "missing": ("done", ["back", "missing", "back"], "Some battery devices did not come back; pair them again"),
    "rolled": ("rolled_back", ["missing", "missing", "missing"], "No battery device came back, so the network went back to the old channel"),
}


def sleepers():
    return [d["ieee"] for d in STATE["devices"] if d["type"] == "end_device"]


def status():
    s = STATE
    left = max(0, int(round(s["permit_until"] - time.time())))
    v = {
        "firmware": {"version": s["fw"]["version"], "project": "zigbee_gateway", "build": s["fw"]["build"],
                     "idf": "v5.5.1", "zigbee": "v2.1.1-880a203a-a8d152dd", "build_id": "3f9a1c0e7b2d4a61",
                     "partition": s["fw"]["partition"], "pending_verify": False},
        "system": {"chip": "ESP32-C6 rev v0.2", "mac": "ac:eb:e6:da:5b:74", "uptime_s": int(time.time() - BOOT) + 93784,
                   "heap_free": 198700, "heap_min": 186396, "reset_reason": "Power on",
                   "heap_total": 354872, "heap_largest": 180224, "cpu_pct": 3.4 if s["scenario"] != "mesh" else 12.6,
                   "temp_c": 41.5 if s["scenario"] != "mesh" else 63.2,
                   "tasks": [{"name": "wifi", "pct": 1.9}, {"name": "zigbee_main", "pct": 0.8}, {"name": "httpd", "pct": 0.4}],
                   "flash_size": 16777216, "app_size": 1549296, "app_partition_size": 4194304, "nvs_used": 118, "nvs_total": 4032},
        "wifi": s["wifi"],
        "zigbee": {"state": "off" if s["wifi"]["ap"]["active"] else "running",  # setup mode: Zigbee paused
                   "channel": 15, "pan_id": 0x327A, "ext_pan_id": "ac:eb:e6:ff:fe:da:5b:74",
                   "short_addr": 0, "permit_join_s": left, "permit_total_s": 180,
                   "permit_via": s["permit_via"] if left else None,
                   "permit_asked": s["permit_asked"], "permit_on": s["permit_on"], "permit_gateway": False,
                   "recent_joins": [{"short_addr": j["short_addr"], "ieee": j["ieee"], "ago_s": int(time.time() - j["t"])}
                                    for j in s["joins"]],
                   "channel_check": {"ago_s": 1260, "channel": 15, "wifi_networks": 9, "moved_to": None, "suggested": 25,
                                     "wifi_dbm": [{"channel": 15, "dbm": -42.3}, {"channel": 20, "dbm": -78.6},
                                                  {"channel": 25, "dbm": None}, {"channel": 11, "dbm": -88.1}]},
                   "channel_move": move_json(s), "tx_power_dbm": s.get("tx_power", 20)},
        "led": s["led"],
        "wifi_devices": {"devices": sum(1 for d in s["devices"] if d.get("wifi")),
                         "devices_offline": sum(1 for d in s["devices"] if d.get("wifi") and d["offline"]),
                         "pair_left_s": max(0, int(round(s["wpair_until"] - time.time())))},
    }
    if s["scenario"] == "nozigbee":
        v["system"].update(chip="ESP32-S3 rev v0.2", flash_size=4194304, app_partition_size=1966080)
        v["firmware"]["zigbee"] = ""
        v["zigbee"].update(state="unsupported", channel=0, pan_id=0, ext_pan_id="00:00:00:00:00:00:00:00", channel_check=None,
                           tx_power_dbm=None)
        v["led"] = None  # as on boards without an RGB LED
    return v


def system():
    """GET /api/v1/system: status() minus the parts only the Status page uses (same as api.rs h_system)."""
    v = status()
    v.pop("led", None)
    for k in ("ap", "error"):
        v["wifi"].pop(k, None)
    z = v["zigbee"]
    for k in ("recent_joins", "channel_check", "channel_move", "permit_via", "permit_asked", "permit_on", "permit_gateway", "permit_total_s"):
        z.pop(k, None)
    zb = [d for d in STATE["devices"] if not d.get("wifi")]
    z["devices"] = len(zb)
    z["devices_offline"] = sum(1 for d in zb if d.get("offline"))
    v["wifi_devices"].pop("pair_left_s", None)
    return v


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

    def _cookie_session(self):
        for part in (self.headers.get("Cookie") or "").split(";"):
            k, _, v = part.strip().partition("=")
            if k == "zgw_sid" and v in STATE["sessions"]:
                return v
        return None

    def _api_caller(self):
        """External API: key id, "web" for a browser with a session cookie, None = refused (401)."""
        auth = self.headers.get("Authorization") or ""
        key = auth[7:].strip() if auth.lower().startswith("bearer ") else parse_qs(urlparse(self.path).query).get("key", [None])[0]
        if key is not None:
            k = next((k for k in STATE["keys"] if k["key"] == key), None)
            if k:
                k["used"] = time.time()
            return k["id"] if k else None
        return "web" if self._cookie_session() else None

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
        if "move" in q and q["move"][0] in MOVE_PREVIEW:
            phase, states, note = MOVE_PREVIEW[q["move"][0]]
            ieees = sleepers()
            STATE["move"] = {"phase": phase, "from": 15, "to": 25, "t": time.time() - 300, "note": note,
                             "devices": [{"ieee": i, "state": states[k % len(states)]} for k, i in enumerate(ieees)]}
        if url.path == "/ws":
            return self._ws()
        if url.path.startswith("/api/v1/"):
            if not self._api_caller():
                return self._json(401, {"error": "Missing or invalid API key"})
            if url.path == "/api/v1/events":
                return self._ws(api=True)
            if url.path == "/api/v1/things":
                return self._json(200, {"things": [with_hw(t) for t in all_things()]})
            if url.path == "/api/v1/system":
                return self._json(200, system())
            if url.path.startswith("/api/v1/things/"):
                t = next((t for t in all_things() if t["id"] == url.path.split("/")[4]), None)
                return self._json(200, with_hw(t)) if t else self._json(404, {"error": "Thing not found"})
            return self._json(404, {"error": "API not found"})
        if url.path == "/api/session":
            return self._json(200, {"setup_required": STATE["password"] is None, "authenticated": bool(self._session()),
                                    "ap_mode": STATE["wifi"]["ap"]["active"]})
        if url.path.startswith("/api/") and not self._session():
            return self._json(401, {"error": "Not logged in"})
        if url.path == "/api/status":
            return self._json(200, status())
        if url.path == "/api/devices":
            return self._json(200, {"devices": STATE["devices"]})
        if url.path == "/api/wdev":
            now = time.time()
            left = max(0, int(round(STATE["wpair_until"] - now)))
            paired = {d["ieee"] for d in STATE["devices"]}
            cands = [dict(c, paired=c["ieee"] in paired) for c in STATE["wcands"]] if left and now - STATE["wpair_t"] > 4 else []
            return self._json(200, {"pair_left_s": left, "pair_total_s": 120, "candidates": cands})
        if url.path == "/api/keys":
            now = time.time()
            return self._json(200, {"max": 4, "keys": [{"id": k["id"], "label": k["label"], "created_ago_s": int(now - k["created"]),
                                                        "used_ago_s": int(now - k["used"]) if k["used"] else -1,
                                                        "connected": STATE.get("api_streams", {}).get(k["id"], 0)}
                                                       for k in STATE["keys"]]})
        if url.path == "/api/zigbee/map":
            scanning = STATE["map_scanned"] > time.time()
            ago = -1 if not STATE["map_scanned"] else max(0, int(time.time() - STATE["map_scanned"]))
            return self._json(200, {"scanning": scanning, "scanned_ago_s": -1 if scanning else ago,
                                    "routers_total": sum(d["type"] == "router" for d in STATE["devices"]),
                                    "routers_failed": 1 if STATE["scenario"] == "mesh" else 0,
                                    "failed": [0x7D02] if STATE["scenario"] == "mesh" else [],
                                    "links": [] if scanning else mesh_links(STATE["devices"])})
        if url.path == "/api/mock/press":
            # Mock only: simulate a press on a remote, e.g. /api/mock/press?ieee=...&button=2&press=single
            q = parse_qs(url.query)
            dev = next((d for d in STATE["devices"] if d["ieee"] == q.get("ieee", [""])[0] and d.get("remote")), None)
            if not dev:
                return self._json(404, {"error": "Device not found"})
            b, p = int(q.get("button", ["1"])[0]), q.get("press", ["single"])[0]
            dev["remote"]["last"] = {"button": b, "press": p, "ago_s": 0}
            push_event({"type": "button", "ieee": dev["ieee"], "button": b, "press": p})
            push_event({"type": "devices"})
            return self._json(200)
        if url.path == "/api/mock/zone":
            # Mock only: flip an alarm sensor, e.g. /api/mock/zone?ieee=...&alarm=1
            q = parse_qs(url.query)
            dev = next((d for d in STATE["devices"] if d["ieee"] == q.get("ieee", [""])[0] and d.get("alarm")), None)
            if not dev:
                return self._json(404, {"error": "Device not found"})
            on = q.get("alarm", ["1"])[0] == "1"
            dev["alarm"].update(known=True, active=on, changed_s=0)
            push_event({"type": "zone", "ieee": dev["ieee"], "kind": dev["alarm"]["kind"], "alarm": on,
                        "tamper": dev["alarm"]["tamper"], "battery_low": dev["alarm"]["battery_low"]})
            push_event({"type": "devices"})
            return self._json(200)
        if url.path == "/api/wifi/scan":
            time.sleep(1.2)
            return self._json(200, {"networks": NETWORKS})
        if url.path.startswith("/api/"):
            return self._json(404, {"error": "API not found"})
        self.path = url.path
        return super().do_GET()

    def _ota(self):
        """Receive a .bin file like the real firmware: check the header, read slowly to show the progress bar."""
        if not self._session():
            return self._json(401, {"error": "Not logged in"})
        if not self.headers.get("X-Requested-With"):
            return self._json(403, {"error": "Missing X-Requested-With header"})
        left = int(self.headers.get("Content-Length") or 0)
        head = b""
        while left:
            chunk = self.rfile.read(min(left, 32768))
            if not chunk:
                return
            if len(head) < 256:
                head += chunk[:256 - len(head)]
            left -= len(chunk)
            time.sleep(0.05)
        if len(head) < 256 or head[0] != 0xE9:
            return self._json(400, {"error": "Not an ESP32 firmware file (app .bin)"})
        if head[80:112].split(b"\0")[0] != b"zigbee_gateway":
            return self._json(400, {"error": "File is not Home Gateway firmware"})
        time.sleep(1)
        fw = STATE["fw"]
        fw["version"] = head[48:80].split(b"\0")[0].decode(errors="replace")
        fw["build"] = (head[128:144].split(b"\0")[0] + b" " + head[112:128].split(b"\0")[0]).decode(errors="replace")
        fw["partition"] = "ota_1" if fw["partition"] == "ota_0" else "ota_0"
        return self._json(200)

    def do_POST(self):
        url = urlparse(self.path)
        if url.path == "/api/ota":
            return self._ota()
        body = self._body()
        time.sleep(0.3)
        if url.path == "/api/setup":
            if STATE["password"] is not None:
                return self._json(409, {"error": "Password already set"})
            STATE["password"] = body.get("password")
            STATE["sessions"].add("mock-session")
            return self._json(200, {}, "zgw_sid=mock-session; Path=/; HttpOnly; SameSite=Strict")
        if url.path == "/api/login":
            if body.get("password") != STATE["password"]:
                return self._json(401, {"error": "Wrong password"})
            STATE["sessions"].add("mock-session")
            return self._json(200, {}, "zgw_sid=mock-session; Path=/; HttpOnly; SameSite=Strict")
        if url.path.startswith("/api/v1/"):
            return self._api_command(url.path, body)
        if not self._session():
            return self._json(401, {"error": "Not logged in"})
        if url.path == "/api/keys":
            label = (body.get("label") or "").strip()
            if not label or len(label.encode()) > 31:
                return self._json(400, {"error": "Name must be 1–31 bytes"})
            if len(STATE["keys"]) >= 4:
                return self._json(409, {"error": "At most 4 API keys, delete one first"})
            key = "zgw_" + os.urandom(32).hex()
            kid = hashlib.sha256(key.encode()).hexdigest()[:8]
            STATE["keys"].append({"id": kid, "label": label, "key": key, "created": time.time(), "used": 0})
            print(f"New API key {label}: {key}", flush=True)
            return self._json(200, {"id": kid, "key": key})
        if url.path == "/api/keys/delete":
            n = len(STATE["keys"])
            STATE["keys"] = [k for k in STATE["keys"] if k["id"] != body.get("id")]
            return self._json(200) if len(STATE["keys"]) < n else self._json(404, {"error": "Key not found"})
        if url.path == "/api/logout":
            STATE["sessions"].clear()
            STATE["auto_auth"] = False
            return self._json(200, {}, "zgw_sid=; Path=/; Max-Age=0")
        if url.path == "/api/password":
            if body.get("current") != STATE["password"]:
                return self._json(401, {"error": "Current password is wrong"})
            STATE["password"] = body.get("new")
            return self._json(200)
        if url.path == "/api/wifi":
            ssid = body.get("ssid", "")
            w = STATE["wifi"]
            w.update(state="connecting", ssid=ssid, ip="", error="")

            def finish():
                time.sleep(3)
                if body.get("password") == "wrong-password":
                    w.update(state="failed", error="Wrong WiFi password")
                else:
                    w.update(state="connected", ip="192.168.1.57", rssi=-50)
                push_event({"type": "wifi", "wifi": w})

            threading.Thread(target=finish, daemon=True).start()
            return self._json(202)
        if url.path == "/api/zigbee/permit":
            if STATE["scenario"] == "nozigbee":
                return self._json(409, {"error": "This board has no Zigbee radio, it can only add Wi-Fi devices"})
            sec = int(body.get("seconds", 0))
            via = body.get("via") if sec else None
            if via not in (None, 0) and not any(d["short_addr"] == via and d["type"] == "router" for d in STATE["devices"]):
                return self._json(400, {"error": "Only the gateway or a mains-powered device can accept new devices"})
            STATE["permit_until"] = time.time() + sec if sec else 0
            STATE["permit_via"] = via
            routers = [d["short_addr"] for d in STATE["devices"] if d["type"] == "router"] if via is None else [via] if via else []
            STATE["permit_asked"], STATE["permit_on"] = len(routers) if sec else 0, []

            def push_permit():
                push_event({"type": "permit_join", "seconds": max(0, int(round(STATE["permit_until"] - time.time()))),
                            "total": sec or 180, "via": via, "asked": STATE["permit_asked"], "on": STATE["permit_on"]})

            push_permit()
            if sec:
                def confirm():  # the routers confirm one after another
                    for a in routers:
                        time.sleep(1)
                        if STATE["permit_until"] > time.time():
                            STATE["permit_on"] = STATE["permit_on"] + [a]
                            push_permit()
                threading.Thread(target=confirm, daemon=True).start()

                def join_later():
                    time.sleep(6)
                    if STATE["permit_until"] > time.time():
                        j = {"short_addr": 0x9D41, "ieee": "a4:c1:38:55:01:aa:3e:02", "t": time.time()}
                        STATE["joins"].insert(0, j)
                        push_event({"type": "device_joined", "short_addr": j["short_addr"], "ieee": j["ieee"]})
                threading.Thread(target=join_later, daemon=True).start()
            return self._json(200, {"permit_join_s": sec, "permit_total_s": sec or 180, "permit_via": via,
                                    "permit_asked": STATE["permit_asked"], "permit_on": STATE["permit_on"]})
        if url.path == "/api/zigbee/power":
            dbm = body.get("dbm")
            if not isinstance(dbm, int) or not -15 <= dbm <= 20:
                return self._json(400, {"error": "Transmit power must be -15 to 20 dBm"})
            STATE["tx_power"] = dbm
            return self._json(200, {"tx_power_dbm": dbm})
        if url.path == "/api/zigbee/channel":
            m = STATE.get("move")
            active = m and m["phase"] in ("notify", "moving", "verify")
            if body.get("now"):
                if not m or m["phase"] != "notify":
                    return self._json(409, {"error": "No channel move is waiting for battery devices"})
                m.update(phase="verify", repair=True)
                for d in m["devices"]:
                    d["state"] = "waiting"
                return self._json(202, {"channel_move": move_json(STATE)})
            if body.get("back"):
                if not m or m["phase"] != "verify":
                    return self._json(409, {"error": "No channel move is waiting for devices"})
                if any(d["state"] == "back" for d in m["devices"]):
                    return self._json(409, {"error": "Some devices are already on the new channel; going back would lose them"})
                m.update(phase="rolled_back", note="Moved back to the old channel on request")
                return self._json(202, {"channel_move": move_json(STATE)})
            if body.get("cancel"):
                if not active:
                    return self._json(409, {"error": "No channel move in progress"})
                if any(d["state"] != "waiting" for d in m["devices"]):
                    return self._json(409, {"error": "Devices were already told to switch; the move can no longer be stopped"})
                m.update(phase="cancelled", note="Cancelled before any device was told to switch")
                return self._json(200, {"channel_move": move_json(STATE)})
            ch = body.get("channel")
            if not isinstance(ch, int) or not 11 <= ch <= 26:
                return self._json(400, {"error": "Channel must be 11 to 26"})
            if active:
                return self._json(409, {"error": "A channel move is already in progress"})
            if ch == 15:
                return self._json(400, {"error": "The network is already on that channel"})
            STATE["move"] = {"phase": "notify", "from": 15, "to": ch, "t": time.time(), "note": None,
                             "devices": [{"ieee": i, "state": "waiting"} for i in sleepers()]}
            return self._json(202, {"channel_move": move_json(STATE)})
        if url.path == "/api/wdev/pair":
            sec = body.get("seconds")
            if not isinstance(sec, int) or not 0 <= sec <= 120:
                return self._json(400, {"error": "Pairing time must be 0 to 120 seconds"})
            STATE["wpair_until"] = time.time() + sec if sec else 0
            STATE["wpair_t"] = time.time()
            if sec:
                threading.Timer(4.5, lambda: push_event({"type": "wdev_pair"})).start()
            push_event({"type": "wdev_pair"})
            return self._json(200, {"pair_left_s": sec})
        if url.path == "/api/wdev/accept":
            c = next((c for c in STATE["wcands"] if c["mac"] == body.get("mac")), None)
            if not c or STATE["wpair_until"] < time.time():
                return self._json(404, {"error": "The device stopped asking to join, put it in pairing mode again"})
            STATE["wcands"].remove(c)
            STATE["devices"] = [d for d in STATE["devices"] if d["ieee"] != c["ieee"]]
            eps = [_wep(e["ep"], e["kind"], **({"on": False} if e["kind"] == "switch" else {})) for e in c["eps"]]
            STATE["devices"].append(_wifi(c["mac"], "", c["model"], eps, c["ip"], seen=0))
            push_event({"type": "devices"})
            push_event({"type": "wdev_pair"})
            return self._json(200)
        if url.path == "/api/wdev/remove":
            n = len(STATE["devices"])
            STATE["devices"] = [d for d in STATE["devices"] if not (d.get("wifi") and d["ieee"] == body.get("ieee"))]
            if len(STATE["devices"]) == n:
                return self._json(404, {"error": "Device not found"})
            push_event({"type": "devices"})
            return self._json(200)
        if url.path == "/api/devices/rejoin":
            for d in STATE["devices"]:
                if d["ieee"] == body.get("ieee"):
                    if d["type"] != "end_device":
                        return self._json(400, {"error": "Only battery devices have a parent; mains-powered devices already talk to every neighbor"})
                    j = d.get("rejoin")
                    active = j and j["phase"] in ("waiting", "sent", "joined")
                    if body.get("cancel"):
                        if not active or j["phase"] == "joined":
                            return self._json(409, {"error": "Nothing to stop: the device already joined again"})
                        d["rejoin"] = None
                        push_event({"type": "devices"})
                        return self._json(200)
                    if not active:
                        d["rejoin"] = {"phase": "waiting", "from": d["parent"], "to": None, "tries": 0, "started_s": 0,
                                       "phase_s": 0, "error": None}
                        rejoin_later(d)
                    return self._json(202, {"rejoin": d["rejoin"]})
            return self._json(404, {"error": "Device not found"})
        if url.path == "/api/devices/name":
            name = body.get("name", "").strip()
            if len(name.encode()) > 31:
                return self._json(400, {"error": "Name too long (max 31 bytes)"})
            for d in STATE["devices"]:
                if d["ieee"] == body.get("ieee"):
                    d["name"] = name
                    push_event({"type": "devices"})
                    return self._json(200)
            return self._json(404, {"error": "Device not found"})
        if url.path == "/api/devices/widgets" and isinstance(body.get("order"), list):
            order = body["order"]
            for d in STATE["devices"]:
                d["position"] = order.index(d["ieee"]) if d["ieee"] in order else None
            push_event({"type": "devices"})
            return self._json(200)
        if url.path == "/api/devices/widgets":
            hidden = body.get("hidden")
            if not isinstance(hidden, int) or not 0 <= hidden <= 0xFFFF:
                return self._json(400, {"error": "Missing device or widgets"})
            for d in STATE["devices"]:
                if d["ieee"] == body.get("ieee"):
                    d["hidden"] = hidden
                    push_event({"type": "devices"})
                    return self._json(200)
            return self._json(404, {"error": "Device not found"})
        if url.path == "/api/devices/onoff":
            dev = next((d for d in STATE["devices"] if d["ieee"] == body.get("ieee")), None)
            ep = next((e for e in (dev or {}).get("endpoints") or [] if e["ep"] == body.get("ep")), None)
            if not dev:
                return self._json(404, {"error": "Device not found"})
            dust = next((e for e in (dev.get("wifi") or {}).get("eps", []) if e["ep"] == body.get("ep") and e.get("measure")), None)
            if dust and not dev["offline"]:
                measure_later(dev, dust, body.get("state") == "on")
                return self._json(202)
            ir = next((e for e in (dev.get("wifi") or {}).get("eps", []) if e["ep"] == body.get("ep") and e["kind"] == "ir"), None)
            if ir and not dev["offline"] and str(body.get("state")).startswith("ir-"):
                ir_later(dev, ir, body["state"])
                return self._json(202)
            fan = wifi_fan(dev, body.get("ep"))
            if fan and not dev["offline"] and body.get("state") in COMMANDS["fan"]:
                fan_later(dev, fan, body["state"])
                return self._json(202)
            if not ep or 0x0006 not in ep["in"] or body.get("state") not in ("on", "off", "toggle"):
                return self._json(400, {"error": "This endpoint cannot be switched on/off"})
            if dev.get("wifi") and dev["offline"]:
                return self._json(503, {"error": "The device is offline"})
            onoff_later(dev, ep, body["state"])
            return self._json(202)
        if url.path == "/api/devices/cover":
            dev = next((d for d in STATE["devices"] if d["ieee"] == body.get("ieee")), None)
            act, pos = body.get("action"), body.get("position")
            if act not in ("open", "close", "stop", "position") or (act == "position" and not (isinstance(pos, int) and 0 <= pos <= 100)):
                return self._json(400, {"error": "Missing device, endpoint or action (open, close, stop, position 0–100)"})
            if not dev:
                return self._json(404, {"error": "Device not found"})
            c = dev.get("cover")
            if not c or c["ep"] != body.get("ep"):
                return self._json(400, {"error": "This endpoint is not a roller shutter or curtain"})
            cover_later(dev, act, pos)
            return self._json(202)
        if url.path == "/api/remote/action":
            dev = next((d for d in STATE["devices"] if d["ieee"] == body.get("remote")), None)
            owner = dev and (dev.get("remote") or dev.get("alarm"))  # remotes and alarm sensors can trigger actions
            if not owner:
                return self._json(404, {"error": "Device not found"})
            if body.get("press") not in ("single", "double", "hold", "on", "off", "toggle", "alarm", "clear") or not isinstance(body.get("button"), int):
                return self._json(400, {"error": "Missing remote, button or press kind"})
            tgt = body.get("target")
            acts = [a for a in owner["actions"] if not (a["button"] == body["button"] and a["press"] == body["press"])]
            if tgt:
                td = next((d for d in STATE["devices"] if d["ieee"] == tgt.get("ieee")), None)
                if not td:
                    return self._json(404, {"error": "Target device not found"})
                cl = 0x0102 if tgt.get("cmd") in ("open", "close", "stop") else 0x0006
                if not any(e["ep"] == tgt.get("ep") and cl in e["in"] for e in td.get("endpoints") or []):
                    return self._json(400, {"error": "This endpoint cannot do that command"})
                acts.append({"button": body["button"], "press": body["press"], "target": tgt["ieee"], "ep": tgt["ep"], "cmd": tgt.get("cmd")})
            owner["actions"] = acts
            push_event({"type": "devices"})
            return self._json(200)
        if url.path == "/api/zigbee/map/scan":
            STATE["map_scanned"] = time.time() + 4  # scanning for 4 seconds
            push_event({"type": "map"})
            return self._json(202)
        if url.path == "/api/reboot":
            return self._json(202)
        if url.path == "/api/led":
            led = dict(STATE["led"])
            if "mode" in body:
                led["mode"] = body["mode"]
            for k in ("level", "activity", "rx_color", "tx_color"):
                if k in body:
                    led[k] = body[k]
            if (led["mode"] not in ("off", "boot", "status") or led["level"] not in ("low", "medium", "high")
                    or not isinstance(led["activity"], bool)
                    or not all(re.fullmatch(r"#[0-9a-fA-F]{6}", str(led[k])) for k in ("rx_color", "tx_color"))):
                return self._json(400, {"error": "Invalid LED setting"})
            STATE["led"] = led
            return self._json(200, {"led": led})
        return self._json(404, {"error": "API not found"})

    def _api_command(self, path, body):
        caller = self._api_caller()
        if not caller:
            return self._json(401, {"error": "Missing or invalid API key"})
        if caller == "web" and not self.headers.get("X-Requested-With"):
            return self._json(403, {"error": "Missing X-Requested-With header"})
        parts = path.split("/")  # ['', 'api', 'v1', 'things', id, 'command']
        if len(parts) != 6 or parts[3] != "things" or parts[5] != "command":
            return self._json(404, {"error": "Unknown URL, use /api/v1/things/<id>/command"})
        t = next((t for t in all_things() if t["id"] == parts[4]), None)
        if not t:
            return self._json(404, {"error": "Thing not found"})
        cmd = body.get("cmd")
        if cmd not in t["commands"]:
            return self._json(400, {"error": "This thing only reports, it takes no commands" if not t["commands"] else
                                    "Unknown command for this thing", "commands": t["commands"]})
        dev = next(d for d in STATE["devices"] if d["ieee"] == t["ieee"])
        if dev.get("wifi") and dev["offline"]:
            return self._json(503, {"error": "The device is offline"})
        if t["kind"] == "fan":
            fan_later(dev, wifi_fan(dev, t["ep"]), cmd)
        elif t["kind"] == "switch":
            onoff_later(dev, next(e for e in dev["endpoints"] if e["ep"] == t["ep"]), cmd)
        else:
            pos = body.get("position")
            if cmd == "position" and not (isinstance(pos, int) and 0 <= pos <= 100):
                return self._json(400, {"error": "position must be 0 (closed) to 100 (open)"})
            cover_later(dev, cmd, pos)
        print(f"API command {cmd} to {t['id']} (key {caller})", flush=True)
        return self._json(202, {"id": t["id"], "cmd": cmd})

    def _ws_send(self, msg):
        data = msg.encode()
        if len(data) < 126:
            hdr = bytes([0x81, len(data)])
        elif len(data) < 65536:
            hdr = bytes([0x81, 126]) + len(data).to_bytes(2, "big")
        else:
            hdr = bytes([0x81, 127]) + len(data).to_bytes(8, "big")
        self.wfile.write(hdr + data)
        self.wfile.flush()

    def _ws(self, api=False):
        key = self.headers.get("Sec-WebSocket-Key", "")
        accept = base64.b64encode(hashlib.sha1((key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode()).digest()).decode()
        self.send_response(101)
        self.send_header("Upgrade", "websocket")
        self.send_header("Connection", "Upgrade")
        self.send_header("Sec-WebSocket-Accept", accept)
        self.end_headers()
        seen = len(EVENTS)
        if api:
            return self._api_stream(seen)
        try:
            while True:
                time.sleep(0.3)
                with LOCK:
                    new = EVENTS[seen:]
                    seen = len(EVENTS)
                for _, msg in new:
                    self._ws_send(msg)
        except (BrokenPipeError, ConnectionResetError):
            pass

    def _api_stream(self, seen):
        """External API event stream: snapshot, then only what changed (like firmware-rs/src/api.rs)."""
        caller = self._api_caller()
        streams = STATE.setdefault("api_streams", {})
        streams[caller] = streams.get(caller, 0) + 1
        last = {t["id"]: t for t in all_things()}
        try:
            self._ws_send(json.dumps({"type": "snapshot", "things": list(last.values())}))
            while True:
                time.sleep(0.3)
                if caller != "web" and not any(k["id"] == caller for k in STATE["keys"]):
                    return  # key deleted: close
                with LOCK:
                    new = EVENTS[seen:]
                    seen = len(EVENTS)
                for _, msg in new:
                    ev = json.loads(msg)
                    if ev["type"] == "onoff_result":
                        self._ws_send(json.dumps({"type": "command_result", "id": thing_id(ev["ieee"], ev["ep"]),
                                                  "ok": ev["ok"], "error": ev["error"]}))
                    elif ev["type"] == "button":
                        d = next((d for d in STATE["devices"] if d["ieee"] == ev["ieee"]), None)
                        t = next((t for t in device_things(d) if t["kind"] == "button"), None) if d else None
                        self._ws_send(json.dumps({"type": "button", "id": t["id"] if t else thing_id(ev["ieee"], 1),
                                                  "button": ev["button"], "press": ev["press"]}))
                if not new:
                    continue
                now = {t["id"]: t for t in all_things()}
                for i, t in now.items():
                    if i not in last:
                        self._ws_send(json.dumps({"type": "added", "thing": t}))
                    elif last[i] != t:
                        self._ws_send(json.dumps({"type": "state", "thing": t}))
                for i in last:
                    if i not in now:
                        self._ws_send(json.dumps({"type": "removed", "id": i}))
                last = now
        except (BrokenPipeError, ConnectionResetError):
            pass
        finally:
            streams[caller] -= 1


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--port", type=int, default=8080)
    ap.add_argument("--scenario", default="fresh", choices=["setup", "login", "fresh", "joined", "mesh", "wififail", "nozigbee"])
    args = ap.parse_args()
    set_scenario(args.scenario)
    threading.Thread(target=traffic_loop, daemon=True).start()
    srv = ThreadingHTTPServer(("127.0.0.1", args.port), Handler)
    srv.daemon_threads = True
    print(f"Mock gateway: http://127.0.0.1:{args.port}/ (scenario {args.scenario})", flush=True)
    print(f"API key for /api/v1: {MOCK_KEY}", flush=True)
    srv.serve_forever()


if __name__ == "__main__":
    main()
