//! Web server: embedded UI (web/), JSON API and WebSocket event push. API and JSON are unchanged from the C build.
//!
//! Security:
//!  - Every API except /api/session, /api/setup (only while no password is set) and /api/login requires a session cookie.
//!  - Every POST requires the X-Requested-With header: foreign web pages cannot send it on their own (blocks CSRF).

use std::io::Write;

use esp_idf_svc::sys;
use log::{info, warn};
use serde_json::{json, Map, Value};
use zgw_core::eui64;
use zgw_core::relay::Via;
use zgw_core::remote::{self, Cmd, Press, Rule};

use crate::httpd::{self, Req, GET, POST};
use crate::util::{ago_s, now_us};
use crate::zigbee::{self, Cover, OnOff};
use crate::{auth, devices, hw_mon, ota, wifi};

const TAG: &str = "WEB";
const COOKIE: &str = "zgw_sid";
const MAX_BODY: usize = 512;

pub struct WebFile {
    pub path: &'static str,
    pub mime: &'static str,
    pub data: &'static [u8],
    pub etag: &'static str,
    pub gzip: bool,
}

include!(concat!(env!("OUT_DIR"), "/web_files.rs"));

type R = sys::esp_err_t;

// ---------- Helpers ----------
fn status_line(status: u16) -> &'static str {
    match status {
        200 => "200 OK",
        202 => "202 Accepted",
        400 => "400 Bad Request",
        401 => "401 Unauthorized",
        403 => "403 Forbidden",
        404 => "404 Not Found",
        405 => "405 Method Not Allowed",
        409 => "409 Conflict",
        429 => "429 Too Many Requests",
        503 => "503 Service Unavailable",
        _ => "500 Internal Server Error",
    }
}

fn json_head(r: &mut Req, status: u16) {
    r.set_status(status_line(status));
    r.set_type("application/json");
    r.set_header("Cache-Control", "no-store");
}

pub(crate) fn send_json(r: &mut Req, status: u16, v: &Value) -> R {
    json_head(r, status);
    let mut b = httpd::Body::new(r);
    match serde_json::to_writer(&mut b, v) {
        Ok(()) => b.finish(),
        Err(_) => sys::ESP_FAIL, // connection lost
    }
}

/// A JSON object sent piece by piece: list items are made one at a time and each is freed once written. A list kept
/// whole as `Value`s takes about 30 times its size on the wire, which the gateway has no memory for.
struct JsonOut<'a> {
    b: httpd::Body<'a>,
    res: std::io::Result<()>,
    sep: &'static str,
}

impl<'a> JsonOut<'a> {
    fn new(r: &'a mut Req) -> Self {
        json_head(r, 200);
        JsonOut { b: httpd::Body::new(r), res: Ok(()), sep: "{" }
    }

    fn write(&mut self, f: impl FnOnce(&mut httpd::Body<'a>) -> std::io::Result<()>) {
        if self.res.is_ok() {
            self.res = f(&mut self.b);
        }
    }

    fn key(&mut self, key: &str) {
        let sep = std::mem::replace(&mut self.sep, ",");
        self.write(|b| write!(b, "{sep}\"{key}\":"));
    }

    fn field(&mut self, key: &str, v: impl Into<Value>) {
        self.key(key);
        let v = v.into();
        self.write(|b| serde_json::to_writer(b, &v).map_err(Into::into));
    }

    fn each(&mut self, key: &str, each: impl FnOnce(&mut dyn FnMut(Value))) {
        self.key(key);
        let mut sep = "[";
        each(&mut |v| {
            let sep = std::mem::replace(&mut sep, ",");
            self.write(|b| {
                b.write_all(sep.as_bytes())?;
                serde_json::to_writer(b, &v).map_err(Into::into)
            });
        });
        self.write(|b| b.write_all(if sep == "[" { b"[]" } else { b"]" }));
    }

    fn list(&mut self, key: &str, items: impl IntoIterator<Item = Value>) {
        self.each(key, |put| items.into_iter().for_each(put));
    }

    fn finish(mut self) -> R {
        self.write(|b| b.write_all(b"}"));
        match self.res {
            Ok(()) => self.b.finish(),
            Err(_) => sys::ESP_FAIL, // connection lost
        }
    }
}

/// Send {key: [items…]}; `each` hands over the items one at a time.
pub(crate) fn send_list(r: &mut Req, key: &str, each: impl FnOnce(&mut dyn FnMut(Value))) -> R {
    let mut o = JsonOut::new(r);
    o.each(key, each);
    o.finish()
}

pub(crate) fn ok(r: &mut Req, status: u16) -> R {
    send_json(r, status, &json!({}))
}

pub(crate) fn err(r: &mut Req, status: u16, msg: &str) -> R {
    send_json(r, status, &json!({ "error": msg }))
}

fn token(r: &mut Req) -> Option<String> {
    r.cookie(COOKIE)
}

pub(crate) fn authed(r: &mut Req) -> bool {
    token(r).is_some_and(|t| auth::session_valid(&t))
}

/// Read a JSON body (≤ MAX_BODY bytes). Err: the error response has already been sent.
fn read_json(r: &mut Req) -> Result<Value, R> {
    read_body(r, true)
}

/// `csrf`: require the X-Requested-With header (browser calls). API key calls skip it: a foreign web page cannot
/// add the Authorization header on its own.
pub(crate) fn read_body(r: &mut Req, csrf: bool) -> Result<Value, R> {
    if csrf && !r.has_header("X-Requested-With") {
        return Err(err(r, 403, "Missing X-Requested-With header"));
    }
    let len = r.content_len();
    if len > MAX_BODY {
        return Err(err(r, 400, "Request body too large"));
    }
    let mut buf = vec![0u8; len];
    let mut got = 0;
    while got < len {
        let n = r.recv(&mut buf[got..]);
        if n <= 0 {
            return Err(err(r, 400, "Could not read request body"));
        }
        got += n as usize;
    }
    if len == 0 {
        return Ok(json!({}));
    }
    serde_json::from_slice(&buf).map_err(|_| err(r, 400, "Request body is not JSON"))
}

pub(crate) fn jstr<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}

fn set_session_cookie(r: &mut Req, token: Option<&str>) {
    let c = match token {
        Some(t) => format!("{COOKIE}={t}; Path=/; Max-Age=2592000; HttpOnly; SameSite=Strict"),
        None => format!("{COOKIE}=; Path=/; Max-Age=0; HttpOnly; SameSite=Strict"),
    };
    r.set_header("Set-Cookie", &c);
}

macro_rules! require_auth {
    ($r:expr) => {
        if !authed($r) {
            return err($r, 401, "Not logged in");
        }
    };
}

macro_rules! body {
    ($r:expr) => {
        match read_json($r) {
            Ok(v) => v,
            Err(_) => return sys::ESP_OK,
        }
    };
}

/// Round to 1 decimal place like the C build.
fn r1(x: f64) -> f64 {
    (x * 10.0 + if x < 0.0 { -0.5 } else { 0.5 }).trunc() / 10.0
}

// ---------- Status JSON ----------
pub fn wifi_json() -> Value {
    let w = wifi::status();
    let connected = w.state == wifi::State::Connected;
    json!({
        "state": w.state.as_str(),
        "ssid": w.ssid,
        "ip": w.ip,
        "rssi": w.rssi,
        "bssid": if connected { crate::util::mac_str(&w.bssid) } else { String::new() },
        "channel": if connected { w.channel } else { 0 },
        "roams": w.roams,
        "connected_s": if connected && w.connected_us != 0 { ago_s(w.connected_us) } else { -1 },
        "hostname": wifi::HOSTNAME,
        "error": w.error,
        "ap": { "active": w.ap_active, "ssid": w.ap_ssid, "ip": wifi::AP_IP },
    })
}

fn zigbee_json() -> Value {
    let z = zigbee::info();
    let joins: Vec<Value> = z
        .joins
        .iter()
        .map(|j| {
            json!({
                "short_addr": j.short_addr,
                "ieee": if eui64::is_zero(&j.ieee) { String::new() } else { eui64::format(&j.ieee) },
                "ago_s": ago_s(j.time_us),
            })
        })
        .collect();
    json!({
        "state": z.state.as_str(),
        "channel": z.channel,
        "pan_id": z.pan_id,
        "ext_pan_id": eui64::format(&z.ext_pan_id),
        "short_addr": z.short_addr,
        "permit_join_s": z.permit_left_s,
        "permit_total_s": z.permit_total_s,
        "permit_via": z.permit_via,
        "permit_asked": z.permit_asked,
        "permit_on": z.permit_on,
        "permit_gateway": z.permit_gateway,
        "recent_joins": joins,
        "tx_power_dbm": zigbee::tx_power(),
        "channel_check": channel_check_json(),
        "channel_move": channel_move_json(),
    })
}

fn channel_check_json() -> Value {
    let c = crate::chan::last();
    if c.at_us == 0 {
        return Value::Null;
    }
    json!({
        "ago_s": ago_s(c.at_us),
        "channel": c.channel,
        "wifi_networks": c.networks,
        "wifi_dbm": c.load_dbm.iter().map(|(ch, l)| json!({ "channel": ch, "dbm": l })).collect::<Vec<_>>(),
        "moved_to": c.moved_to,
        "suggested": c.suggested,
    })
}

// ---------- API ----------
fn h_session(r: &mut Req) -> R {
    let a = authed(r);
    send_json(
        r,
        200,
        &json!({ "setup_required": !auth::has_password(), "authenticated": a, "ap_mode": wifi::status().ap_active }),
    )
}

fn login_ok(r: &mut Req) -> R {
    let t = auth::session_create();
    set_session_cookie(r, Some(&t));
    ok(r, 200)
}

fn h_setup(r: &mut Req) -> R {
    let v = body!(r);
    if auth::has_password() {
        return err(r, 409, "Gateway already has a password, please log in");
    }
    let Some(pw) = jstr(&v, "password").filter(|p| auth::valid_len(p)) else {
        return err(r, 400, "Password must be 8–64 characters");
    };
    if auth::set_password(pw).is_err() {
        return err(r, 500, "Could not save the password");
    }
    login_ok(r)
}

fn h_login(r: &mut Req) -> R {
    let v = body!(r);
    match auth::check_password(jstr(&v, "password")) {
        Ok(()) => login_ok(r),
        Err(auth::CheckErr::Locked(s)) => {
            send_json(r, 429, &json!({ "error": "Too many wrong attempts, wait a moment and try again", "retry_after": s }))
        }
        Err(auth::CheckErr::Wrong) => err(r, 401, "Wrong password"),
    }
}

fn h_logout(r: &mut Req) -> R {
    let _ = body!(r);
    if let Some(t) = token(r) {
        auth::session_delete(&t);
    }
    set_session_cookie(r, None);
    ok(r, 200)
}

fn h_password(r: &mut Req) -> R {
    require_auth!(r);
    let v = body!(r);
    match auth::check_password(jstr(&v, "current")) {
        Err(auth::CheckErr::Locked(_)) => return err(r, 429, "Too many wrong attempts, wait a moment and try again"),
        Err(auth::CheckErr::Wrong) => return err(r, 401, "Current password is wrong"),
        Ok(()) => {}
    }
    let Some(pw) = jstr(&v, "new").filter(|p| auth::valid_len(p)) else {
        return err(r, 400, "New password must be 8–64 characters");
    };
    if auth::set_password(pw).is_err() {
        // removes all old sessions
        return err(r, 500, "Could not save the password");
    }
    login_ok(r) // keep the changing browser logged in
}

fn h_status(r: &mut Req) -> R {
    require_auth!(r);
    send_json(r, 200, &status_value())
}

/// Everything the Status page shows (also the base of the API's `GET /api/v1/system`).
pub fn status_value() -> Value {
    let app = crate::util::app_info();
    let fw = json!({
        "version": app.version,
        "project": app.project,
        "build": format!("{} {}", app.date, app.time),
        "idf": crate::util::idf_version(),
        "zigbee": zigbee::version(),
        "build_id": crate::util::elf_sha(),
        "partition": ota::running_label(),
        "pending_verify": ota::pending_verify(),
    });

    let hw = hw_mon::get();
    let heap = crate::util::heap();
    let mut sys_o = json!({
        "chip": crate::util::chip_desc(),
        "mac": crate::util::mac_str(&crate::util::read_mac(sys::esp_mac_type_t_ESP_MAC_BASE)),
        "uptime_s": now_us() / 1_000_000,
        "heap_free": heap.free,
        "heap_min": heap.min,
        "reset_reason": crate::util::reset_reason().1,
        "heap_total": heap.total,
        "heap_largest": heap.largest,
        "cpu_pct": hw.cpu_pct.map(|c| r1(c as f64)),
        "temp_c": hw.temp_c.map(|t| r1(t as f64)),
        "tasks": hw.top.iter().map(|(n, p)| json!({ "name": n, "pct": r1(*p as f64) })).collect::<Vec<_>>(),
        "flash_size": crate::util::flash_size(),
        "app_partition_size": ota::running_partition().size,
    });
    let m = sys_o.as_object_mut().unwrap();
    if let Some(s) = ota::app_size() {
        m.insert("app_size".into(), s.into());
    }
    if let Some((used, total)) = crate::nvs::stats() {
        m.insert("nvs_used".into(), used.into());
        m.insert("nvs_total".into(), total.into());
    }
    let (wn, woff) = crate::wdev::counts();
    json!({
        "firmware": fw,
        "system": sys_o,
        "wifi": wifi_json(),
        "zigbee": zigbee_json(),
        "led": led_json(),
        "wifi_devices": { "devices": wn, "devices_offline": woff, "pair_left_s": crate::wdev::pairing().0 },
    })
}

fn h_wifi_scan(r: &mut Req) -> R {
    require_auth!(r);
    let Some(list) = wifi::scan() else { return err(r, 503, "WiFi is busy, try again in a few seconds") };
    let nets: Vec<Value> =
        list.iter().map(|a| json!({ "ssid": a.ssid, "rssi": a.rssi, "secure": a.secure })).collect();
    send_json(r, 200, &json!({ "networks": nets }))
}

fn h_wifi_set(r: &mut Req) -> R {
    require_auth!(r);
    let v = body!(r);
    let res = match jstr(&v, "ssid").filter(|s| !s.is_empty()) {
        Some(ssid) => wifi::set_credentials(ssid, jstr(&v, "password").unwrap_or("")),
        None => Err(wifi::SetErr::Invalid),
    };
    match res {
        Ok(()) => ok(r, 202),
        Err(wifi::SetErr::Invalid) => err(r, 400, "Invalid WiFi network name or password"),
        Err(wifi::SetErr::Save) => err(r, 500, "Could not save WiFi settings"),
    }
}

fn h_permit(r: &mut Req) -> R {
    require_auth!(r);
    let v = body!(r);
    let sec = v.get("seconds").and_then(Value::as_f64).map(|s| s as i64).unwrap_or(-1);
    if !(0..=254).contains(&sec) {
        return err(r, 400, "Pairing time must be 0 to 254 seconds");
    }
    // "via": short address of the device to pair through (0 = the gateway itself); missing or null = whole network
    let via = match v.get("via") {
        None | Some(Value::Null) => None,
        Some(x) => match x.as_u64().filter(|&a| a <= 0xFFF7) {
            Some(a) => Some(a as u16),
            None => return err(r, 400, "Invalid device to pair through"),
        },
    };
    if let Some(a) = via.filter(|&a| a != 0) {
        let ok = devices::snapshot().iter().any(|d| d.short_addr == a && d.dev_type == zgw_core::device::DevType::Router);
        if !ok {
            return err(r, 400, "Only the gateway or a mains-powered device can accept new devices");
        }
    }
    match zigbee::permit_join(sec as u8, via) {
        Err(zigbee::PermitErr::NotRunning) if zigbee::info().state == zigbee::State::Unsupported => {
            err(r, 409, "This board has no Zigbee radio, it can only add Wi-Fi devices")
        }
        Err(zigbee::PermitErr::NotRunning) => err(r, 503, "Zigbee is not ready"),
        Err(_) => err(r, 500, "Zigbee did not accept the command"),
        Ok(()) => {
            let z = zigbee::info();
            send_json(
                r,
                200,
                &json!({ "permit_join_s": z.permit_left_s, "permit_total_s": z.permit_total_s, "permit_via": z.permit_via, "permit_asked": z.permit_asked, "permit_on": z.permit_on }),
            )
        }
    }
}

/// Diagnostics: routers heard by an active scan. ?all=1 scans channels 11–26 (~2.5 s off the network), otherwise only
/// the current channel.
fn h_beacons(r: &mut Req) -> R {
    require_auth!(r);
    let all = r.uri().contains("all=1");
    let mask = if all { 0x07FF_F800 } else { 1u32 << zigbee::info().channel };
    let Some(list) = zigbee::beacons(mask) else { return err(r, 503, "Zigbee is busy, try again") };
    let ours = zigbee::ext_pan_id();
    let items: Vec<Value> = list
        .iter()
        .map(|b| {
            json!({
                "short_addr": b.short_addr,
                "pan_id": b.pan_id,
                "ours": b.ext_pan_id == ours,
                "channel": b.channel,
                "rssi": b.rssi,
                "permit_join": b.permit_join,
            })
        })
        .collect();
    send_json(r, 200, &json!({ "beacons": items }))
}

/// Move the network to another channel by hand: {"channel": 11..26}.
fn h_channel(r: &mut Req) -> R {
    require_auth!(r);
    let v = body!(r);
    if v.get("cancel").and_then(Value::as_bool) == Some(true) {
        return match crate::chan::cancel_move() {
            Ok(()) => send_json(r, 200, &json!({ "channel_move": channel_move_json() })),
            Err(crate::chan::CancelErr::NotActive) => err(r, 409, "No channel move in progress"),
            Err(crate::chan::CancelErr::TooLate) => {
                err(r, 409, "Devices were already told to switch; the move can no longer be stopped")
            }
        };
    }
    if v.get("now").and_then(Value::as_bool) == Some(true) {
        if !crate::chan::move_now() {
            return err(r, 409, "No channel move is waiting for battery devices");
        }
        return send_json(r, 202, &json!({ "channel_move": channel_move_json() }));
    }
    if v.get("back").and_then(Value::as_bool) == Some(true) {
        return match crate::chan::go_back() {
            Ok(()) => send_json(r, 202, &json!({ "channel_move": channel_move_json() })),
            Err(crate::chan::BackErr::NotWaiting) => err(r, 409, "No channel move is waiting for devices"),
            Err(crate::chan::BackErr::SomeBack) => {
                err(r, 409, "Some devices are already on the new channel; going back would lose them")
            }
        };
    }
    let ch = v.get("channel").and_then(Value::as_u64).unwrap_or(0);
    if !(11..=26).contains(&ch) {
        return err(r, 400, "Channel must be 11 to 26");
    }
    use crate::chan::StartErr;
    match crate::chan::start_move(ch as u8) {
        Ok(()) => send_json(r, 202, &json!({ "channel_move": channel_move_json() })),
        Err(StartErr::NotRunning) => err(r, 503, "Zigbee is not ready"),
        Err(StartErr::Busy) => err(r, 409, "A channel move is already in progress"),
        Err(StartErr::SameChannel) => err(r, 400, "The network is already on that channel"),
    }
}

/// Radio transmit power: {"dbm": -15..20, "save": true}. With "save": false it lasts until the next restart.
fn h_power(r: &mut Req) -> R {
    require_auth!(r);
    let v = body!(r);
    let dbm = v.get("dbm").and_then(Value::as_i64).and_then(|p| i8::try_from(p).ok());
    let Some(dbm) = dbm.filter(|p| zigbee::TX_POWER_RANGE.contains(p)) else {
        return err(r, 400, "Transmit power must be -15 to 20 dBm");
    };
    let save = v.get("save").and_then(Value::as_bool).unwrap_or(true);
    match zigbee::set_tx_power(dbm, save) {
        Ok(()) => send_json(r, 200, &json!({ "tx_power_dbm": zigbee::tx_power() })),
        Err(zigbee::PowerErr::NotRunning) => err(r, 503, "Zigbee is not ready"),
        Err(zigbee::PowerErr::Busy) => err(r, 503, "Zigbee is busy, try again in a few seconds"),
        Err(zigbee::PowerErr::NotSaved) => err(r, 500, "The transmit power changed but could not be saved"),
    }
}

/// Safe channel move in progress or last finished (null = none since start).
fn channel_move_json() -> Value {
    use crate::chan::Phase;
    let Some(m) = crate::chan::current_move() else { return Value::Null };
    let devs = m
        .devs
        .iter()
        .map(|d| {
            let state = match m.phase {
                Phase::Notify | Phase::Moving if d.ignored => "ignored",
                Phase::Notify | Phase::Moving if d.told_us != 0 => "told",
                Phase::Notify | Phase::Moving | Phase::Cancelled => "waiting",
                _ if d.back => "back",
                Phase::Verify => "waiting",
                _ => "missing",
            };
            json!({ "ieee": eui64::format(&d.ieee), "state": state })
        })
        .collect::<Vec<_>>();
    json!({
        "phase": m.phase.as_str(),
        "from": m.from,
        "to": m.to,
        "started_s": ago_s(m.started_us),
        "phase_s": ago_s(m.phase_us),
        "devices": devs,
        "move_in_s": m.move_in_s(),
        "repair": m.repair,
        "note": m.note,
    })
}

// ---------- Devices and signal map ----------
fn device_json(d: &zgw_core::device::Device, rules: &[Rule]) -> Value {
    let mut j = Map::new();
    j.insert("ieee".into(), eui64::format(&d.ieee).into());
    j.insert("short_addr".into(), d.short_addr.into());
    j.insert("name".into(), d.name.clone().into());
    j.insert("hidden".into(), d.hidden.into());
    j.insert("position".into(), d.wpos.into());
    j.insert("manufacturer".into(), d.manufacturer.clone().into());
    j.insert("model".into(), d.model.clone().into());
    j.insert("type".into(), d.dev_type.as_str().into());
    j.insert("power_source".into(), if d.power_source == 0xFF { (-1).into() } else { d.power_source.into() });
    j.insert("interviewed".into(), d.interviewed.into());
    j.insert("interview_tries".into(), d.interview_tries.into());
    j.insert("last_seen_s".into(), if d.last_seen_us != 0 { ago_s(d.last_seen_us) } else { -1 }.into());
    j.insert("lqi".into(), d.lqi.into());
    j.insert("rssi".into(), d.rssi.into());
    j.insert("parent".into(), (d.parent != zgw_core::device::NO_ADDR).then_some(d.parent).into());
    j.insert(
        "sensor".into(),
        if d.sensor_us != 0 {
            let mut s = Map::new();
            if let Some(t) = d.temp_c100 {
                s.insert("temperature".into(), (t as f64 / 100.0).into());
            }
            if let Some(h) = d.hum_c100 {
                s.insert("humidity".into(), (h as f64 / 100.0).into());
            }
            if let Some(b) = d.battery_pct() {
                s.insert("battery".into(), b.into());
            }
            if let Some(v) = d.batt_mv100 {
                s.insert("voltage".into(), (v as f64 / 10.0).into());
            }
            s.insert("updated_s".into(), ago_s(d.sensor_us).into());
            Value::Object(s)
        } else {
            Value::Null
        },
    );
    j.insert("saved".into(), saved_json(d));
    // Endpoints, clusters and on/off state (switches, plugs)
    j.insert(
        "endpoints".into(),
        if d.eps_done {
            Value::Array(
                d.eps
                    .iter()
                    .enumerate()
                    .map(|(k, e)| {
                        let mut ej = Map::new();
                        ej.insert("ep".into(), e.ep.into());
                        ej.insert("in".into(), e.inputs().to_vec().into());
                        ej.insert("out".into(), e.outputs().to_vec().into());
                        if e.is_switch() {
                            ej.insert("on".into(), d.onoff(k).into());
                        }
                        Value::Object(ej)
                    })
                    .collect(),
            )
        } else {
            Value::Null
        },
    );
    j.insert("offline".into(), d.offline.into());
    j.insert("hw".into(), zigbee_hw_json(d));
    j.insert(
        "power".into(),
        if d.meas_us != 0 {
            let m = d.meas();
            let mut p = Map::new();
            if let Some(x) = m.power_w {
                p.insert("power".into(), r1(x).into());
            }
            if let Some(x) = m.voltage_v {
                p.insert("voltage".into(), r1(x).into());
            }
            if let Some(x) = m.current_a {
                p.insert("current".into(), ((x * 1000.0 + 0.5).trunc() / 1000.0).into());
            }
            if let Some(x) = m.energy_kwh {
                p.insert("energy".into(), ((x * 100.0 + 0.5).trunc() / 100.0).into());
            }
            p.insert("updated_s".into(), ago_s(d.meas_us).into());
            Value::Object(p)
        } else {
            Value::Null
        },
    );
    j.insert("remote".into(), if d.is_remote() { remote_json(d, rules) } else { Value::Null });
    // Alarm sensor (door contact, water leak, smoke…): kind and state
    j.insert(
        "alarm".into(),
        match d.ias_kind() {
            Some(k) => {
                let st = d.zone_status.map(zgw_core::ias::decode_status);
                json!({
                    "kind": k.as_str(),
                    "hazard": k.is_hazard(),
                    "known": st.is_some(),
                    "active": st.map(|x| x.alarm),
                    "tamper": st.is_some_and(|x| x.tamper),
                    "battery_low": st.is_some_and(|x| x.battery_low),
                    "trouble": st.is_some_and(|x| x.trouble),
                    "changed_s": if d.zone_us != 0 { ago_s(d.zone_us) } else { -1 },
                    "actions": rule_json(rules.iter().filter(|r| r.remote == d.ieee)),
                })
            }
            None => Value::Null,
        },
    );
    // Roller shutter / curtain: position as % open (ZCL reports % closed)
    j.insert(
        "cover".into(),
        match d.eps.iter().find(|e| e.has_in(zgw_core::device::CL_COVER)) {
            Some(e) => json!({
                "ep": e.ep,
                "open_pct": d.cover_open_pct(),
                "updated_s": if d.cover_us != 0 { ago_s(d.cover_us) } else { -1 },
            }),
            None => Value::Null,
        },
    );
    Value::Object(j)
}

/// Values from before the restart that the device has not reported again yet; null when there are none.
fn saved_json(d: &zgw_core::device::Device) -> Value {
    let (l, mut m) = (&d.saved, Map::new());
    if let Some(t) = l.temp_c100.filter(|_| d.temp_c100.is_none()) {
        m.insert("temperature".into(), (t as f64 / 100.0).into());
    }
    if let Some(h) = l.hum_c100.filter(|_| d.hum_c100.is_none()) {
        m.insert("humidity".into(), (h as f64 / 100.0).into());
    }
    if let Some(p) = l.batt_pct2.filter(|_| d.batt_pct2.is_none()) {
        m.insert("battery".into(), (p / 2).min(100).into());
    }
    if let Some(v) = l.batt_mv100.filter(|_| d.batt_mv100.is_none()) {
        m.insert("voltage".into(), (v as f64 / 10.0).into());
    }
    if let Some(z) = l.zone_status.filter(|_| d.zone_status.is_none()) {
        m.insert("active".into(), zgw_core::ias::decode_status(z).alarm.into());
    }
    if m.is_empty() { Value::Null } else { Value::Object(m) }
}

/// Wireless buttons: number of buttons, press kinds to offer, last press, assigned actions.
fn remote_json(d: &zgw_core::device::Device, rules: &[Rule]) -> Value {
    let mine: Vec<&Rule> = rules.iter().filter(|r| r.remote == d.ieee).collect();
    let tuya = remote::model_buttons(&d.model).is_some();
    // Press kinds: those a Tuya scene switch sends, plus any seen since boot or used by an action
    let presses: Vec<&str> = remote::PRESS_BUTTON
        .into_iter()
        .filter(|&p| {
            (tuya && remote::PRESS_TUYA.contains(&p)) || d.press_seen & (1 << p as u8) != 0 || mine.iter().any(|r| r.press == p)
        })
        .map(Press::as_str)
        .collect();
    let buttons = mine.iter().map(|r| r.button).fold(d.remote_buttons(), u8::max);
    json!({
        "buttons": buttons,
        "presses": presses,
        "last": d.last_press.map(|(b, p, us)| json!({ "button": b, "press": p.as_str(), "ago_s": ago_s(us) })),
        "actions": rule_json(mine.into_iter()),
    })
}

/// Actions of one remote or alarm sensor, for the web.
fn rule_json<'a>(rules: impl Iterator<Item = &'a Rule>) -> Vec<Value> {
    rules
        .map(|r| {
            json!({
                "button": r.button,
                "press": r.press.as_str(),
                "target": eui64::format(&r.target),
                "ep": r.target_ep,
                "cmd": r.cmd.as_str(),
            })
        })
        .collect()
}

/// Hardware status of a Zigbee device that measures its own temperature; null for the others.
pub fn zigbee_hw_json(d: &zgw_core::device::Device) -> Value {
    d.hw_temp.map_or(Value::Null, |t| json!({ "temp_c": t, "updated_s": ago_s(d.hw_us) }))
}

/// Hardware status of a Wi-Fi board; null if its firmware does not report it.
pub fn board_hw_json(v: &crate::wdev::View) -> Value {
    v.hw.as_ref().map_or(Value::Null, |h| {
        json!({
            "temp_c": h.temp.map(|t| r1(t as f64)),
            "rssi": h.rssi,
            "uptime_s": h.up,
            "heap_free": h.heap,
            "heap_total": h.heap_total,
            "reset_reason": h.reset,
        })
    })
}

/// A Wi-Fi board in the same shape as a Zigbee device, so the device list and widgets handle both. Its relays are
/// listed as On/Off endpoints; `wifi.eps` has every endpoint with its kind and state.
fn wdev_json(v: &crate::wdev::View) -> Value {
    use zgw_core::wdev::EpKind;
    let b = &v.board;
    let r2 = |x: Option<f32>| x.map(|x| (x as f64 * 100.0).round() / 100.0);
    let eps: Vec<Value> = b
        .eps
        .iter()
        .map(|e| {
            let st = v.state(e.ep);
            json!({
                "ep": e.ep,
                "kind": e.kind.as_str(),
                "name": e.name,
                "hazard": matches!(e.kind, EpKind::Alarm(k) if k.is_hazard()),
                "on": st.on,
                "active": st.active,
                "tamper": st.tamper.unwrap_or(false),
                "battery_low": st.battery_low.unwrap_or(false),
                "temperature": r2(st.temperature),
                "humidity": r2(st.humidity),
                "pm25": r2(st.pm25),
                "pm1": r2(st.pm1),
                "pm10": r2(st.pm10),
                "measure": st.measure.map(|m| m.as_str()),
                "mode": st.mode.map(|m| m.as_str()),
                "speed": st.speed,
            })
        })
        .collect();
    let switches: Vec<Value> = b
        .eps
        .iter()
        .filter(|e| e.kind == EpKind::Switch)
        .map(|e| json!({ "ep": e.ep, "name": e.name, "in": [zgw_core::device::CL_ONOFF], "out": [], "on": v.state(e.ep).on }))
        .collect();
    json!({
        "ieee": eui64::format(&v.ieee),
        "short_addr": null,
        "name": b.name,
        "hidden": b.hidden,
        "position": b.wpos,
        "manufacturer": "",
        "model": b.model,
        "type": "wifi",
        "power_source": 1,
        "interviewed": true,
        "interview_tries": 0,
        "last_seen_s": if v.seen_us != 0 { ago_s(v.seen_us) } else { -1 },
        "lqi": null,
        "rssi": null,
        "parent": null,
        "sensor": null,
        "endpoints": switches,
        "offline": !v.online,
        "power": null,
        "remote": null,
        "alarm": null,
        "cover": null,
        "rejoin": null,
        "wifi": { "mac": zgw_core::wdev::mac_str(&b.mac), "ip": v.ip, "fw": b.fw, "eps": eps, "hw": board_hw_json(v) },
    })
}

fn h_devices(r: &mut Req) -> R {
    require_auth!(r);
    let rules = devices::rules();
    let rejoins = devices::rejoins();
    send_list(r, "devices", |out| {
        // NO_ADDR: left the network / changed address
        for d in devices::snapshot().iter().filter(|d| d.short_addr != zgw_core::device::NO_ADDR) {
            let mut v = device_json(d, &rules);
            if let Value::Object(o) = &mut v {
                o.insert("rejoin".into(), rejoins.iter().find(|r| r.ieee == d.ieee).map_or(Value::Null, rejoin_json));
            }
            out(v);
        }
        for v in &crate::wdev::snapshot() {
            out(wdev_json(v));
        }
    })
}

/// Recently received ZCL packets, for debugging unknown devices over WiFi
fn h_frames(r: &mut Req) -> R {
    require_auth!(r);
    let mut o = JsonOut::new(r);
    o.list(
        "frames",
        devices::get_frames().iter().map(|f| {
            json!({
                "ago_s": ago_s(f.us),
                "src": f.src,
                "ep": f.src_ep,
                "cluster": f.cluster,
                "cmd": f.cmd,
                "fc": f.fc,
                "tsn": f.tsn,
                "rssi": f.rssi,
                "lqi": f.lqi,
                "len": f.len,
                "data": f.data.iter().map(|b| format!("{b:02x}")).collect::<String>(),
            })
        }),
    );
    o.list("events", zigbee::events().iter().map(|e| json!({ "ago_s": ago_s(e.time_us), "text": e.text, "count": e.count })));
    o.finish()
}

fn h_device_name(r: &mut Req) -> R {
    require_auth!(r);
    let v = body!(r);
    let ieee = jstr(&v, "ieee").and_then(eui64::parse);
    let (Some(ieee), Some(name)) = (ieee, jstr(&v, "name")) else { return err(r, 400, "Missing device or name") };
    if name.len() >= 32 {
        return err(r, 400, "Name too long (max 31 bytes)");
    }
    match crate::wdev::rename(&ieee, name.trim_matches(' ')) {
        Some(true) => return ok(r, 200),
        Some(false) => return err(r, 400, "Invalid name"),
        None => {}
    }
    match devices::rename(&ieee, name.trim_matches(' ')) {
        Ok(()) => ok(r, 200),
        Err(devices::RenameErr::NotFound) => err(r, 404, "Device not found"),
        Err(devices::RenameErr::TooLong) => err(r, 400, "Invalid name"),
    }
}

/// Widgets page settings: {ieee, hidden: bit mask} = widgets hidden for one device; {order: [ieee…]} = order of the
/// device groups (devices not listed go after, by name).
fn h_device_widgets(r: &mut Req) -> R {
    require_auth!(r);
    let v = body!(r);
    if let Some(list) = v.get("order").and_then(Value::as_array) {
        let order: Option<Vec<[u8; 8]>> = list.iter().map(|x| x.as_str().and_then(eui64::parse)).collect();
        let Some(order) = order.filter(|o| o.len() <= zgw_core::device::DEV_MAX) else { return err(r, 400, "Invalid order") };
        devices::set_widget_order(&order);
        crate::wdev::set_widget_order(&order);
        return ok(r, 200);
    }
    let ieee = jstr(&v, "ieee").and_then(eui64::parse);
    let hidden = v.get("hidden").and_then(Value::as_u64).and_then(|m| u16::try_from(m).ok());
    let (Some(ieee), Some(hidden)) = (ieee, hidden) else { return err(r, 400, "Missing device or widgets") };
    if crate::wdev::set_hidden(&ieee, hidden) || devices::set_hidden(&ieee, hidden) {
        ok(r, 200)
    } else {
        err(r, 404, "Device not found")
    }
}

/// Progress / outcome of "pick parent again": parents as network addresses (0 = gateway, null = unknown).
fn rejoin_json(j: &devices::Rejoin) -> Value {
    let addr = |a: u16| if a == zgw_core::device::NO_ADDR { Value::Null } else { a.into() };
    json!({
        "phase": j.phase.as_str(),
        "from": addr(j.from),
        "to": if j.phase == devices::RejoinPhase::Done { addr(j.to) } else { Value::Null },
        "tries": j.tries,
        "started_s": ago_s(j.started_us),
        "phase_s": ago_s(j.phase_us),
        "error": j.error,
    })
}

/// Ask a battery device to pick its parent again (leave and rejoin straight away). The gateway waits for the device to
/// wake up and sends it then; progress comes in the device list (`rejoin`) and "rejoin" events. {cancel: true} stops
/// waiting.
fn h_device_rejoin(r: &mut Req) -> R {
    require_auth!(r);
    let v = body!(r);
    let Some(ieee) = jstr(&v, "ieee").and_then(eui64::parse) else { return err(r, 400, "Missing device") };
    if v.get("cancel").and_then(Value::as_bool) == Some(true) {
        return if devices::cancel_rejoin(&ieee) { ok(r, 200) } else { err(r, 409, "Nothing to stop: the device already joined again") };
    }
    match devices::rechoose_parent(&ieee) {
        Ok(j) => send_json(r, 202, &json!({ "rejoin": rejoin_json(&j) })),
        Err(devices::RejoinErr::NotFound) => err(r, 404, "Device not found"),
        Err(devices::RejoinErr::NotEndDevice) => {
            err(r, 400, "Only battery devices have a parent; mains-powered devices already talk to every neighbor")
        }
        Err(devices::RejoinErr::Busy) => err(r, 503, "Zigbee is busy, try again"),
    }
}

/// Turn on / off / toggle an endpoint. Returns immediately; the result (or the "Device did not respond" error after
/// 3 seconds) is pushed via the WebSocket onoff_result event, since the web server has a single task and waiting here
/// would hang every open page.
fn h_device_onoff(r: &mut Req) -> R {
    require_auth!(r);
    let v = body!(r);
    let cmd = match jstr(&v, "state") {
        Some("on") => Some(OnOff::On),
        Some("off") => Some(OnOff::Off),
        Some("toggle") => Some(OnOff::Toggle),
        _ => None,
    };
    let ep = v.get("ep").and_then(Value::as_f64).map(|e| e as i64).filter(|e| (1..=240).contains(e));
    let ieee = jstr(&v, "ieee").and_then(eui64::parse);
    // Boards have fans too, with more commands than on and off
    if let (Some(ieee), Some(ep), Some(c)) = (&ieee, ep, jstr(&v, "state").and_then(zgw_core::wdev::SwitchCmd::parse)) {
        if crate::wdev::is_board(ieee) {
            return wdev_onoff(r, ieee, ep as u8, c);
        }
    }
    let (Some(ieee), Some(ep), Some(cmd)) = (ieee, ep, cmd) else {
        return err(r, 400, "Missing device, endpoint or command (on, off, toggle)");
    };
    if !zigbee::running() {
        return err(r, 503, "Zigbee is not ready");
    }
    match devices::onoff(&ieee, ep as u8, cmd) {
        Ok(()) => ok(r, 202),
        Err(devices::CmdErr::NotFound) => err(r, 404, "Device not found"),
        Err(devices::CmdErr::NotSupported) => err(r, 400, "This endpoint cannot be switched on/off"),
        Err(devices::CmdErr::Full) => {
            err(r, 503, "Waiting for the device to answer earlier commands, try again in a few seconds")
        }
        Err(devices::CmdErr::Busy) => err(r, 503, "Zigbee is busy, try again in a few seconds"),
        Err(devices::CmdErr::Failed) => err(r, 500, "Zigbee could not send the command"),
    }
}

/// Relay or fan of a Wi-Fi board; same answers as for Zigbee (result comes as an onoff_result event).
fn wdev_onoff(r: &mut Req, ieee: &[u8; 8], ep: u8, c: zgw_core::wdev::SwitchCmd) -> R {
    match crate::wdev::onoff(ieee, ep, c) {
        Ok(()) => ok(r, 202),
        Err(crate::wdev::CmdErr::NotFound) => err(r, 404, "Device not found"),
        Err(crate::wdev::CmdErr::NotSupported) => err(r, 400, "This endpoint cannot be switched on/off"),
        Err(crate::wdev::CmdErr::Offline) => err(r, 503, "The device is offline"),
    }
}

// ---------- Wi-Fi devices: pairing and removal ----------
/// Pairing window and the boards asking to join.
fn h_wdev(r: &mut Req) -> R {
    require_auth!(r);
    let (left, cands) = crate::wdev::pairing();
    let list: Vec<Value> = cands
        .iter()
        .map(|c| {
            json!({
                "mac": zgw_core::wdev::mac_str(&c.hello.dev),
                "ieee": eui64::format(&zgw_core::wdev::ieee_of(&c.hello.dev)),
                "model": c.hello.model,
                "fw": c.hello.fw,
                "ip": c.ip,
                "ago_s": ago_s(c.seen_us),
                "paired": c.paired,
                "eps": c.hello.eps.iter().map(|e| json!({ "ep": e.ep, "kind": e.kind.as_str() })).collect::<Vec<_>>(),
            })
        })
        .collect();
    send_json(r, 200, &json!({ "pair_left_s": left, "pair_total_s": zgw_core::wdev::PAIR_WINDOW_S, "candidates": list }))
}

/// {seconds: 0–120}: open or close the "Add Wi-Fi device" window.
fn h_wdev_pair(r: &mut Req) -> R {
    require_auth!(r);
    let v = body!(r);
    let Some(sec) = v.get("seconds").and_then(Value::as_u64).filter(|s| *s <= zgw_core::wdev::PAIR_WINDOW_S as u64) else {
        return err(r, 400, "Pairing time must be 0 to 120 seconds");
    };
    crate::wdev::set_pairing(sec as u32);
    send_json(r, 200, &json!({ "pair_left_s": crate::wdev::pairing().0 }))
}

/// {mac}: pair a board from the list.
fn h_wdev_accept(r: &mut Req) -> R {
    require_auth!(r);
    let v = body!(r);
    let mac = jstr(&v, "mac").and_then(|m| zgw_core::wdev::unhex::<6>(&m.replace(':', "")));
    let Some(mac) = mac else { return err(r, 400, "Missing device") };
    match crate::wdev::accept(&mac) {
        Ok(()) => ok(r, 200),
        Err(crate::wdev::AcceptErr::NotFound) => err(r, 404, "The device stopped asking to join, put it in pairing mode again"),
        Err(crate::wdev::AcceptErr::Full) => err(r, 409, "At most 16 Wi-Fi devices, remove one first"),
    }
}

/// {ieee}: unpair a Wi-Fi board (it forgets its key and asks to join again).
fn h_wdev_remove(r: &mut Req) -> R {
    require_auth!(r);
    let v = body!(r);
    let Some(ieee) = jstr(&v, "ieee").and_then(eui64::parse) else { return err(r, 400, "Missing device") };
    if crate::wdev::remove(&ieee) { ok(r, 200) } else { err(r, 404, "Device not found") }
}

/// What a press of a remote button does: {remote, button, press, target: {ieee, ep, cmd}} or target null to clear.
fn h_remote_action(r: &mut Req) -> R {
    require_auth!(r);
    let v = body!(r);
    let remote_ieee = jstr(&v, "remote").and_then(eui64::parse);
    let button = v.get("button").and_then(Value::as_u64).filter(|b| (1..=240).contains(b));
    let press = jstr(&v, "press").and_then(Press::parse);
    let (Some(remote_ieee), Some(button), Some(press)) = (remote_ieee, button, press) else {
        return err(r, 400, "Missing remote, button or press kind");
    };
    let action = match v.get("target") {
        None | Some(Value::Null) => None,
        Some(t) => {
            let ieee = jstr(t, "ieee").and_then(eui64::parse);
            let ep = t.get("ep").and_then(Value::as_u64).filter(|e| (1..=240).contains(e));
            let cmd = jstr(t, "cmd").and_then(Cmd::parse);
            let (Some(ieee), Some(ep), Some(cmd)) = (ieee, ep, cmd) else {
                return err(r, 400, "Missing target device, endpoint or command (on, off, toggle, open, close, stop)");
            };
            Some((ieee, ep as u8, cmd))
        }
    };
    match devices::set_action(&remote_ieee, button as u8, press, action) {
        Ok(()) => ok(r, 200),
        Err(devices::ActionErr::RemoteNotFound) => err(r, 404, "Device not found"),
        Err(devices::ActionErr::TargetNotFound) => err(r, 404, "Target device not found"),
        Err(devices::ActionErr::NotSwitchable) => err(r, 400, "This endpoint cannot do that command"),
        Err(devices::ActionErr::Full) => err(r, 409, "Too many button actions (max 32), remove one first"),
    }
}

/// Move a roller shutter / curtain: {ieee, ep, action: open|close|stop|position, position: 0–100 (% open)}.
fn h_device_cover(r: &mut Req) -> R {
    require_auth!(r);
    let v = body!(r);
    let ieee = jstr(&v, "ieee").and_then(eui64::parse);
    let ep = v.get("ep").and_then(Value::as_u64).filter(|e| (1..=240).contains(e));
    let pos = v.get("position").and_then(Value::as_u64).filter(|p| *p <= 100);
    let cmd = match (jstr(&v, "action"), pos) {
        (Some("open"), _) => Some(Cover::Open),
        (Some("close"), _) => Some(Cover::Close),
        (Some("stop"), _) => Some(Cover::Stop),
        (Some("position"), Some(p)) => Some(Cover::Position(p as u8)),
        _ => None,
    };
    let (Some(ieee), Some(ep), Some(cmd)) = (ieee, ep, cmd) else {
        return err(r, 400, "Missing device, endpoint or action (open, close, stop, position 0–100)");
    };
    if !zigbee::running() {
        return err(r, 503, "Zigbee is not ready");
    }
    match devices::cover(&ieee, ep as u8, cmd) {
        Ok(()) => ok(r, 202),
        Err(devices::CmdErr::NotFound) => err(r, 404, "Device not found"),
        Err(devices::CmdErr::NotSupported) => err(r, 400, "This endpoint is not a roller shutter or curtain"),
        Err(devices::CmdErr::Busy) | Err(devices::CmdErr::Full) => err(r, 503, "Zigbee is busy, try again in a few seconds"),
        Err(devices::CmdErr::Failed) => err(r, 500, "Zigbee could not send the command"),
    }
}

fn h_map(r: &mut Req) -> R {
    require_auth!(r);
    let (links, info) = devices::get_map();
    let (routes, records, paths) = zigbee::locked(|| (zigbee::routes(), zigbee::route_records(), zigbee::paths()));
    let mut o = JsonOut::new(r);
    o.list("gw_routes", routes.iter().map(|&(d, h, s)| json!({ "dst": d, "next_hop": h, "status": s })));
    o.list("gw_paths", records.iter().map(|(d, p)| json!({ "dst": d, "path": p })));
    o.list(
        "relays",
        paths.iter().map(|(p, now)| {
            let now = match now {
                Via::Direct => json!("direct"),
                Via::Relay(r) | Via::Through(r) => json!(r),
                Via::Discover => json!("library"),
            };
            json!({ "dst": p.dst, "via": p.relays, "through": p.through, "now": now, "weak": p.weak, "switches": p.gen })
        }),
    );
    o.list("sent", zigbee::sent_counts().iter().map(|(d, ok, lost)| json!({ "dst": d, "ok": ok, "lost": lost })));
    o.list(
        "router_tables",
        devices::rtg_tables()
            .iter()
            .map(|e| json!({ "router": e.router, "dst": e.dst, "next_hop": e.next_hop, "status": e.status })),
    );
    o.list("router_routes", devices::rtg_info().iter().map(|(r, o, n)| json!({ "router": r, "result": o, "entries": n })));
    o.field("scanning", info.scanning);
    o.field("scanned_ago_s", if info.scanned_us != 0 { json!(ago_s(info.scanned_us)) } else { json!(-1) });
    o.field("routers_total", json!(info.routers_total));
    o.field("routers_failed", json!(info.routers_failed));
    o.field("failed", json!(devices::failed_routers()));
    o.list("links", links.iter().map(|l| json!({ "from": l.from, "to": l.to, "lqi": l.lqi, "relation": l.relation })));
    o.finish()
}

fn h_map_scan(r: &mut Req) -> R {
    require_auth!(r);
    if !zigbee::running() {
        return err(r, 503, "Zigbee is not ready");
    }
    match devices::scan_map() {
        Ok(()) => ok(r, 202),
        Err(()) => err(r, 503, "Zigbee is busy, try again in a few seconds"),
    }
}

/// Receive a firmware file (the request body is the .bin file content), write it to the other OTA partition, then restart.
fn h_ota(r: &mut Req) -> R {
    require_auth!(r);
    if !r.has_header("X-Requested-With") {
        return err(r, 403, "Missing X-Requested-With header");
    }
    if let Err(e) = ota::begin(r.content_len()) {
        return err(r, 400, &e);
    }
    let mut buf = vec![0u8; 4096];
    let mut left = r.content_len();
    let t0 = now_us();
    let mut timeouts = 0;
    while left > 0 {
        let n = left.min(buf.len());
        let got = r.recv(&mut buf[..n]);
        // Wait longer on a slow network, but give up if the sender disappears midway, otherwise the whole web server gets stuck
        if got == sys::HTTPD_SOCK_ERR_TIMEOUT {
            timeouts += 1;
            if timeouts < 3 {
                continue;
            }
        }
        if got <= 0 {
            ota::abort();
            warn!(target: TAG, "Connection lost while receiving firmware");
            return sys::ESP_FAIL;
        }
        timeouts = 0;
        if let Err(e) = ota::write(&buf[..got as usize]) {
            ota::abort();
            // Drop the rest so the browser receives the error message
            r.set_header("Connection", "close");
            return err(r, 400, &e);
        }
        left -= got as usize;
    }
    if let Err(e) = ota::end() {
        return err(r, 400, &e);
    }
    warn!(target: TAG, "Firmware received in {} ms, restarting to run the new firmware", (now_us() - t0) / 1000);
    crate::util::restart_after(1000);
    ok(r, 200)
}

fn led_json() -> Value {
    if crate::led::GPIO.is_none() {
        return Value::Null; // the web hides the status light settings
    }
    let c = crate::led::config();
    json!({
        "mode": c.mode.as_str(),
        "level": c.level.as_str(),
        "activity": c.activity,
        "rx_color": zgw_core::led::to_hex(c.rx),
        "tx_color": zgw_core::led::to_hex(c.tx),
    })
}

/// {mode?, level?, activity?, rx_color?, tx_color?}: save the LED settings (colours as "#rrggbb");
/// {identify: true}: blink the LED so the board can be found.
fn h_led(r: &mut Req) -> R {
    require_auth!(r);
    let v = body!(r);
    if v.get("identify").and_then(Value::as_bool) == Some(true) {
        crate::led::identify(5000);
    }
    let keys = ["mode", "level", "activity", "rx_color", "tx_color"];
    if keys.iter().any(|k| v.get(*k).is_some()) {
        use zgw_core::led::{parse_hex, Level, Mode};
        let mut c = crate::led::config();
        let ok = (|| {
            if let Some(m) = v.get("mode") {
                c.mode = Mode::parse(m.as_str()?)?;
            }
            if let Some(l) = v.get("level") {
                c.level = Level::parse(l.as_str()?)?;
            }
            if let Some(a) = v.get("activity") {
                c.activity = a.as_bool()?;
            }
            if let Some(x) = v.get("rx_color") {
                c.rx = parse_hex(x.as_str()?)?;
            }
            if let Some(x) = v.get("tx_color") {
                c.tx = parse_hex(x.as_str()?)?;
            }
            Some(())
        })();
        if ok.is_none() {
            return err(r, 400, "Invalid LED setting");
        }
        if crate::led::set(c).is_err() {
            return err(r, 500, "Could not save the LED setting");
        }
    }
    send_json(r, 200, &json!({ "led": led_json() }))
}

fn h_reboot(r: &mut Req) -> R {
    require_auth!(r);
    let _ = body!(r);
    warn!(target: TAG, "Restarting on request from the web");
    crate::util::restart_after(800);
    ok(r, 202)
}

// ---------- WebSocket ----------
fn h_ws(r: &mut Req) -> R {
    if r.method() == GET {
        // Handshake: only accept logged-in browsers
        if !authed(r) {
            return sys::ESP_FAIL;
        }
        crate::api::forget(r.sockfd()); // the socket number may have been an API stream before
        return sys::ESP_OK;
    }
    r.ws_drain() // frames sent by the browser: unused
}

/// Push an event to every open browser page (API event streams get their own messages, see api.rs).
fn to_browsers(msg: &str) {
    httpd::broadcast_to(msg, |fd| !crate::api::is_client(fd));
}

fn on_event(msg: &str) {
    to_browsers(msg);
    crate::api::on_event(msg);
}

fn on_wifi_change() {
    to_browsers(&json!({ "type": "wifi", "wifi": wifi_json() }).to_string());
}

// ---------- UI files ----------
fn h_static(r: &mut Req) -> R {
    let uri = r.uri().to_string();
    let path = uri.split(['?', '#']).next().unwrap_or("/");
    let path = if path == "/" { "/index.html" } else { path };
    let Some(f) = WEB_FILES.iter().find(|f| f.path == path) else {
        if wifi::status().ap_active {
            // Setup WiFi: redirect every unknown path (phones probing for a captive portal) to the main page
            r.set_status("302 Found");
            r.set_header("Location", "http://192.168.4.1/");
            return r.send(&[]);
        }
        return r.send_404("Page not found");
    };
    if r.header("If-None-Match").as_deref() == Some(f.etag) {
        r.set_status("304 Not Modified");
        return r.send(&[]);
    }
    r.set_type(f.mime);
    r.set_header("ETag", f.etag);
    r.set_header("Cache-Control", if f.path.starts_with("/fonts/") { "max-age=31536000" } else { "no-cache" });
    if f.gzip {
        r.set_header("Content-Encoding", "gzip");
    }
    r.send(f.data)
}

// ---------- Startup ----------
pub fn start() {
    httpd::start().expect("Could not start the web server");
    let routes: &[(&'static std::ffi::CStr, u32, httpd::Handler, bool)] = &[
        (c"/api/session", GET, h_session, false),
        (c"/api/setup", POST, h_setup, false),
        (c"/api/login", POST, h_login, false),
        (c"/api/logout", POST, h_logout, false),
        (c"/api/password", POST, h_password, false),
        (c"/api/status", GET, h_status, false),
        (c"/api/wifi/scan", GET, h_wifi_scan, false),
        (c"/api/wifi", POST, h_wifi_set, false),
        (c"/api/zigbee/permit", POST, h_permit, false),
        (c"/api/zigbee/channel", POST, h_channel, false),
        (c"/api/zigbee/power", POST, h_power, false),
        (c"/api/zigbee/beacons", GET, h_beacons, false),
        (c"/api/reboot", POST, h_reboot, false),
        (c"/api/led", POST, h_led, false),
        (c"/api/ota", POST, h_ota, false),
        (c"/api/devices", GET, h_devices, false),
        (c"/api/devices/name", POST, h_device_name, false),
        (c"/api/devices/widgets", POST, h_device_widgets, false),
        (c"/api/devices/rejoin", POST, h_device_rejoin, false),
        (c"/api/devices/onoff", POST, h_device_onoff, false),
        (c"/api/remote/action", POST, h_remote_action, false),
        (c"/api/devices/cover", POST, h_device_cover, false),
        (c"/api/zigbee/map", GET, h_map, false),
        (c"/api/zigbee/frames", GET, h_frames, false),
        (c"/api/zigbee/map/scan", POST, h_map_scan, false),
        (c"/api/wdev", GET, h_wdev, false),
        (c"/api/wdev/pair", POST, h_wdev_pair, false),
        (c"/api/wdev/accept", POST, h_wdev_accept, false),
        (c"/api/wdev/remove", POST, h_wdev_remove, false),
        (c"/ws", GET, h_ws, true),
    ];
    for &(uri, m, h, ws) in routes {
        httpd::register(uri, m, h, ws);
    }
    crate::api::start();
    // Last: catches every other path
    httpd::register(c"/*", GET, h_static, false);
    zigbee::set_event_cb(on_event);
    wifi::set_change_cb(on_wifi_change);
    info!(target: TAG, "Web server running on port 80 ({} UI files)", WEB_FILES.len());
}
