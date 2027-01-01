//! API for other controllers (wall panels, other smart home gateways): list things, send commands, live events.
//! Things come from Zigbee devices and from paired Wi-Fi boards (wdev), with the same kinds and commands.
//! Described for client authors in docs/API.md.
//!
//! - Auth: `Authorization: Bearer <key>` (or `?key=<key>` in the URL) with a key created in Settings → API keys.
//!   A logged-in browser is accepted too, for trying the API out; it still needs the X-Requested-With header on POST.
//! - `GET /api/v1/things`, `GET /api/v1/things/<id>`, `POST /api/v1/things/<id>/command`.
//! - `GET /api/v1/system`: firmware, chip resources (RAM, CPU, temperature), WiFi, Zigbee network and Wi-Fi device
//!   counts, read only.
//! - `GET /api/v1/events` (WebSocket): a snapshot, then state / added / removed / command_result / button messages.
//!   The gateway pings every 30 s and drops a client silent for 90 s.
//! - Key management (`/api/keys`) is for the logged-in browser only.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use esp_idf_svc::sys;
use log::{info, warn};
use serde_json::{json, Map, Value};
use zgw_core::api::{self as core_api, Kind, Thing};
use zgw_core::device::{Device, CL_ELEC, CL_METER, NO_ADDR};
use zgw_core::wdev::EpInfo;
use zgw_core::{eui64, ias};

use crate::httpd::{self, Req, WS_CLOSE, WS_PING, WS_PONG, WS_TEXT};
use crate::util::now_us;
use crate::web::{authed, err, jstr, read_body, send_json};
use crate::zigbee::{self, Cover, OnOff};
use crate::{auth, devices, sched, wdev};

const TAG: &str = "API";
const PING_MS: u64 = 30_000;
const DIFF_RETRY_MS: u64 = 1000;
const SILENT_US: i64 = 90_000_000;
const LABEL_MAX: usize = zgw_core::store::KEY_LABEL_MAX;

type R = sys::esp_err_t;

// ---------- Auth ----------
enum Caller {
    Browser,
    Key(String),
}

/// Key from the Authorization header, else from `?key=` in the URL.
fn sent_key(r: &mut Req) -> Option<String> {
    if let Some(h) = r.header("Authorization") {
        let h = h.trim();
        if h.len() > 7 && h[..7].eq_ignore_ascii_case("bearer ") {
            return Some(h[7..].trim().to_string());
        }
    }
    let q = r.uri().split_once('?')?.1;
    q.split('&').find_map(|p| p.strip_prefix("key=")).map(str::to_string)
}

fn caller(r: &mut Req) -> Option<Caller> {
    // A key that was sent must be valid: no fallback to the cookie
    if let Some(k) = sent_key(r) {
        return auth::key_check(&k).map(Caller::Key);
    }
    authed(r).then_some(Caller::Browser)
}

macro_rules! require_caller {
    ($r:expr) => {
        match caller($r) {
            Some(c) => c,
            None => return err($r, 401, "Missing or invalid API key"),
        }
    };
}

// ---------- Things ----------
fn r1(x: f64) -> f64 {
    (x * 10.0 + if x < 0.0 { -0.5 } else { 0.5 }).trunc() / 10.0
}

fn thing_json(d: &Device, t: &Thing, first_switch: bool) -> Value {
    let mut st = Map::new();
    match t.kind {
        Kind::Switch => {
            st.insert("on".into(), d.ep_index(t.ep).and_then(|k| d.onoff(k)).into());
            // Metering plugs: measurements on the first switch of the device
            if first_switch && d.meas_us != 0 && (d.has_cluster(CL_ELEC) || d.has_cluster(CL_METER)) {
                let m = d.meas();
                st.insert("power".into(), m.power_w.map(r1).into());
                st.insert("voltage".into(), m.voltage_v.map(r1).into());
                st.insert("current".into(), m.current_a.map(|x| (x * 1000.0 + 0.5).trunc() / 1000.0).into());
                st.insert("energy".into(), m.energy_kwh.map(|x| (x * 100.0 + 0.5).trunc() / 100.0).into());
            }
        }
        Kind::Cover => {
            st.insert("position".into(), d.cover_open_pct().into());
        }
        Kind::Alarm(_) => {
            let s = d.zone_status.map(ias::decode_status);
            st.insert("active".into(), s.map(|x| x.alarm).into());
            st.insert("tamper".into(), s.is_some_and(|x| x.tamper).into());
            st.insert("battery_low".into(), s.is_some_and(|x| x.battery_low).into());
        }
        Kind::Climate => {
            st.insert("temperature".into(), d.temp_c100.map(|t| t as f64 / 100.0).into());
            st.insert("humidity".into(), d.hum_c100.map(|h| h as f64 / 100.0).into());
        }
        // Wi-Fi boards only
        Kind::Dust | Kind::Fan | Kind::Ir => {}
        Kind::Button => {
            st.insert(
                "last".into(),
                d.last_press.map(|(b, p, _)| json!({ "button": b, "press": p.as_str() })).unwrap_or(Value::Null),
            );
        }
    }
    let name = if !d.name.is_empty() { d.name.clone() } else if !d.model.is_empty() { d.model.clone() } else { "Device".into() };
    json!({
        "id": core_api::thing_id(&d.ieee, t.ep),
        "ieee": eui64::format(&d.ieee),
        "ep": t.ep,
        "name": name,
        "model": d.model,
        "kind": t.kind.as_str(),
        "commands": t.kind.commands(),
        "online": !d.offline,
        "battery": d.battery_pct(),
        "state": Value::Object(st),
    })
}

fn device_things(d: &Device) -> Vec<Value> {
    let ts = core_api::things(d);
    let first = ts.iter().find(|t| t.kind == Kind::Switch).map(|t| t.ep);
    ts.iter().map(|t| thing_json(d, t, Some(t.ep) == first)).collect()
}

/// One endpoint of a Wi-Fi board, in the same shape as a Zigbee thing.
fn wdev_thing_json(v: &wdev::View, e: &EpInfo) -> Value {
    let x = v.state(e.ep);
    let mut st = Map::new();
    match e.kind.api() {
        Kind::Switch => {
            st.insert("on".into(), x.on.into());
        }
        Kind::Alarm(_) => {
            st.insert("active".into(), x.active.into());
            st.insert("tamper".into(), x.tamper.unwrap_or(false).into());
            st.insert("battery_low".into(), x.battery_low.unwrap_or(false).into());
        }
        Kind::Climate => {
            let r2 = |x: Option<f32>| x.map(|x| (x as f64 * 100.0).round() / 100.0);
            st.insert("temperature".into(), r2(x.temperature).into());
            st.insert("humidity".into(), r2(x.humidity).into());
        }
        Kind::Dust => {
            for (k, v) in [("pm25", x.pm25), ("pm1", x.pm1), ("pm10", x.pm10)] {
                st.insert(k.into(), v.map(|x| (x as f64 * 10.0).round() / 10.0).into());
            }
        }
        Kind::Fan => {
            st.insert("on".into(), x.on.into());
            st.insert("mode".into(), x.mode.map(|m| m.as_str()).into());
            st.insert("speed".into(), x.speed.into());
        }
        Kind::Cover | Kind::Button | Kind::Ir => {}
    }
    json!({
        "id": core_api::thing_id(&v.ieee, e.ep),
        "ieee": eui64::format(&v.ieee),
        "ep": e.ep,
        "name": v.name(),
        "model": v.board.model,
        "kind": e.kind.as_str(),
        "commands": e.kind.api().commands(),
        "online": v.online,
        "battery": null,
        "state": Value::Object(st),
    })
}

/// Add the device's hardware status to a thing. Only in answers to GET: it changes all the time (temperature, uptime),
/// so in the event stream it would send a "state" event every few seconds.
fn with_hw(mut t: Value, hw: Value) -> Value {
    t["hardware"] = hw;
    t
}

fn each_thing(hw: bool, out: &mut dyn FnMut(Value)) {
    for d in devices::snapshot().iter().filter(|d| d.short_addr != NO_ADDR) {
        for t in device_things(d) {
            out(if hw { with_hw(t, crate::web::zigbee_hw_json(d)) } else { t });
        }
    }
    for v in wdev::snapshot() {
        for e in &v.board.eps {
            let t = wdev_thing_json(&v, e);
            out(if hw { with_hw(t, crate::web::board_hw_json(&v)) } else { t });
        }
    }
}

fn all_things() -> Vec<Value> {
    let mut out = Vec::new();
    each_thing(false, &mut |t| out.push(t));
    out
}

// ---------- System ----------
/// Status for dashboards: the Status page's data minus what only matters there (LED, join history,
/// channel tools, access-point details). Read only, nothing secret.
fn h_system(r: &mut Req) -> R {
    let _ = require_caller!(r);
    let mut v = crate::web::status_value();
    if let Some(o) = v.as_object_mut() {
        o.remove("led");
        if let Some(w) = o.get_mut("wifi").and_then(Value::as_object_mut) {
            for k in ["ap", "error"] {
                w.remove(k);
            }
        }
        if let Some(z) = o.get_mut("zigbee").and_then(Value::as_object_mut) {
            for k in ["recent_joins", "channel_check", "channel_move", "permit_via", "permit_asked", "permit_on", "permit_gateway", "permit_total_s"] {
                z.remove(k);
            }
            let devs = devices::snapshot();
            let joined = devs.iter().filter(|d| d.short_addr != NO_ADDR);
            let (n, off) = joined.fold((0, 0), |(n, off), d| (n + 1, off + d.offline as u32));
            z.insert("devices".into(), n.into());
            z.insert("devices_offline".into(), off.into());
        }
        if let Some(w) = o.get_mut("wifi_devices").and_then(Value::as_object_mut) {
            w.remove("pair_left_s");
        }
    }
    send_json(r, 200, &v)
}

fn h_things(r: &mut Req) -> R {
    let _ = require_caller!(r);
    crate::web::send_list(r, "things", |out| each_thing(true, out))
}

/// `/api/v1/things/<id>` (GET) and `/api/v1/things/<id>/command` (POST).
fn path_id(r: &Req) -> (String, bool) {
    let path = r.uri().split(['?', '#']).next().unwrap_or("");
    let rest = path.strip_prefix("/api/v1/things/").unwrap_or("");
    match rest.strip_suffix("/command") {
        Some(id) => (id.to_string(), true),
        None => (rest.trim_end_matches('/').to_string(), false),
    }
}

enum Found {
    Zigbee(Device, Thing),
    Wifi(wdev::View, EpInfo),
}

impl Found {
    fn hw_json(&self) -> Value {
        match self {
            Found::Zigbee(d, _) => crate::web::zigbee_hw_json(d),
            Found::Wifi(v, _) => crate::web::board_hw_json(v),
        }
    }

    fn kind(&self) -> Kind {
        match self {
            Found::Zigbee(_, t) => t.kind,
            Found::Wifi(_, e) => e.kind.api(),
        }
    }

    fn json(&self) -> Value {
        match self {
            Found::Zigbee(d, t) => {
                let first = core_api::things(d).iter().find(|t| t.kind == Kind::Switch).map(|t| t.ep);
                thing_json(d, t, Some(t.ep) == first)
            }
            Found::Wifi(v, e) => wdev_thing_json(v, e),
        }
    }
}

fn find(id: &str) -> Option<Found> {
    let (ieee, ep) = core_api::parse_thing_id(id)?;
    if let Some(v) = wdev::snapshot().into_iter().find(|v| v.ieee == ieee) {
        let e = v.board.eps.iter().find(|e| e.ep == ep)?.clone();
        return Some(Found::Wifi(v, e));
    }
    let d = devices::snapshot().into_iter().find(|d| d.ieee == ieee && d.short_addr != NO_ADDR)?;
    let t = core_api::things(&d).into_iter().find(|t| t.ep == ep)?;
    Some(Found::Zigbee(d, t))
}

fn h_thing(r: &mut Req) -> R {
    let _ = require_caller!(r);
    let (id, cmd) = path_id(r);
    if cmd {
        return err(r, 405, "Use POST to send a command");
    }
    match find(&id) {
        Some(f) => send_json(r, 200, &with_hw(f.json(), f.hw_json())),
        None => err(r, 404, "Thing not found"),
    }
}

/// {cmd: on|off|toggle} for switches; also low|medium|high|auto for fans; {cmd: open|close|stop} or {cmd: position, position: 0–100 (% open)} for covers.
/// 202 once sent. Switches answer with a command_result event (error if no answer within 3 s); every change of
/// state also comes as a state event.
fn h_command(r: &mut Req) -> R {
    let c = require_caller!(r);
    let v = match read_body(r, matches!(c, Caller::Browser)) {
        Ok(v) => v,
        Err(_) => return sys::ESP_OK,
    };
    let (id, is_cmd) = path_id(r);
    if !is_cmd {
        return err(r, 404, "Unknown URL, use /api/v1/things/<id>/command");
    }
    let Some(found) = find(&id) else { return err(r, 404, "Thing not found") };
    let kind = found.kind();
    let Some(cmd) = jstr(&v, "cmd").filter(|c| kind.commands().contains(c)) else {
        let allowed = kind.commands();
        return send_json(
            r,
            400,
            &json!({ "error": if allowed.is_empty() { "This thing only reports, it takes no commands" } else { "Unknown command for this thing" }, "commands": allowed }),
        );
    };
    let who = match &c {
        Caller::Key(k) => k.as_str(),
        Caller::Browser => "web",
    };
    let (d, t) = match found {
        Found::Wifi(v, e) => {
            info!(target: TAG, "Command {cmd} to {id} (key {who})");
            let sc = zgw_core::wdev::SwitchCmd::parse(cmd).unwrap_or(zgw_core::wdev::SwitchCmd::Toggle);
            return match wdev::onoff(&v.ieee, e.ep, sc) {
                Ok(()) => send_json(r, 202, &json!({ "id": id, "cmd": cmd })),
                Err(wdev::CmdErr::NotFound) => err(r, 404, "Thing not found"),
                Err(wdev::CmdErr::NotSupported) => err(r, 400, "This thing cannot do that command"),
                Err(wdev::CmdErr::Offline) => err(r, 503, "The device is offline"),
            };
        }
        Found::Zigbee(d, t) => (d, t),
    };
    if !zigbee::running() {
        return err(r, 503, "Zigbee is not ready");
    }
    let res = match t.kind {
        Kind::Switch => {
            let c = match cmd {
                "on" => OnOff::On,
                "off" => OnOff::Off,
                _ => OnOff::Toggle,
            };
            devices::onoff(&d.ieee, t.ep, c)
        }
        Kind::Cover => {
            let c = match cmd {
                "open" => Cover::Open,
                "close" => Cover::Close,
                "stop" => Cover::Stop,
                _ => match v.get("position").and_then(Value::as_u64).filter(|p| *p <= 100) {
                    Some(p) => Cover::Position(p as u8),
                    None => return err(r, 400, "position must be 0 (closed) to 100 (open)"),
                },
            };
            devices::cover(&d.ieee, t.ep, c)
        }
        _ => unreachable!("checked against commands()"),
    };
    info!(target: TAG, "Command {cmd} to {id} (key {who})");
    match res {
        Ok(()) => send_json(r, 202, &json!({ "id": id, "cmd": cmd })),
        Err(devices::CmdErr::NotFound) => err(r, 404, "Thing not found"),
        Err(devices::CmdErr::NotSupported) => err(r, 400, "This thing cannot do that command"),
        Err(devices::CmdErr::Full) => err(r, 503, "Waiting for the device to answer earlier commands, try again in a few seconds"),
        Err(devices::CmdErr::Busy) => err(r, 503, "Zigbee is busy, try again in a few seconds"),
        Err(devices::CmdErr::Failed) => err(r, 500, "Zigbee could not send the command"),
    }
}

// ---------- Event stream ----------
struct Client {
    fd: i32,
    /// Key id, or "web" for a logged-in browser
    key: String,
    rx_us: i64,
}

static CLIENTS: Mutex<Vec<Client>> = Mutex::new(Vec::new());
/// Things as last sent to clients, to send only what changed
static LAST: Mutex<Vec<Value>> = Mutex::new(Vec::new());
/// A comparison is asked for and has not run yet
static DIFF_QUEUED: AtomicBool = AtomicBool::new(false);
/// A check that it did run is on its way
static DIFF_CHECK: AtomicBool = AtomicBool::new(false);

/// This socket is an API event stream (not a browser page).
pub fn is_client(fd: i32) -> bool {
    CLIENTS.lock().unwrap().iter().any(|c| c.fd == fd)
}

/// A socket became a browser WebSocket: it is no longer (a reused number of) an API stream.
pub fn forget(fd: i32) {
    CLIENTS.lock().unwrap().retain(|c| c.fd != fd);
}

fn client_fds(skip: Option<i32>) -> Vec<i32> {
    CLIENTS.lock().unwrap().iter().map(|c| c.fd).filter(|&fd| Some(fd) != skip).collect()
}

/// Number of open event streams per key id.
pub fn connected(key: &str) -> usize {
    CLIENTS.lock().unwrap().iter().filter(|c| c.key == key).count()
}

fn send_all(fds: &[i32], msg: &Value) {
    let s = msg.to_string();
    for &fd in fds {
        httpd::ws_send_to(fd, WS_TEXT, s.as_bytes());
    }
}

/// Compare things with what clients last got and send the differences (in the web server task). `skip`: a client
/// that just connected and gets a full snapshot instead.
fn diff_and_send(skip: Option<i32>) {
    let now = all_things();
    let fds = client_fds(skip);
    let mut last = LAST.lock().unwrap();
    if !fds.is_empty() {
        let id_of = |v: &Value| v["id"].as_str().unwrap_or("").to_string();
        for t in &now {
            match last.iter().find(|o| id_of(o) == id_of(t)) {
                Some(o) if o == t => {}
                Some(_) => send_all(&fds, &json!({ "type": "state", "thing": t })),
                None => send_all(&fds, &json!({ "type": "added", "thing": t })),
            }
        }
        for o in last.iter().filter(|o| !now.iter().any(|t| id_of(t) == id_of(o))) {
            send_all(&fds, &json!({ "type": "removed", "id": id_of(o) }));
        }
    }
    *last = now;
}

/// Send the differences soon; many events in a row share one comparison.
fn queue_diff() {
    if !DIFF_QUEUED.swap(true, Ordering::SeqCst) {
        post_diff();
    }
}

/// The web server's work queue is a small UDP mailbox: when it is full the job is lost, and the caller is still told
/// it went well. So look again after a moment and repeat while the job has not run. Without this, one lost job left
/// DIFF_QUEUED set for good and clients only got changes with the 30 s tick.
fn post_diff() {
    httpd::queue(|| {
        if DIFF_QUEUED.swap(false, Ordering::SeqCst) {
            diff_and_send(None);
        }
    });
    if !DIFF_CHECK.swap(true, Ordering::SeqCst) {
        sched::after(DIFF_RETRY_MS, || {
            DIFF_CHECK.store(false, Ordering::SeqCst);
            if DIFF_QUEUED.load(Ordering::SeqCst) {
                post_diff();
            }
        });
    }
}

/// Gateway event (same JSON the browser gets): turn it into API events. Callable from any task.
pub fn on_event(msg: &str) {
    if CLIENTS.lock().unwrap().is_empty() {
        return;
    }
    let ty = msg.split("\"type\":\"").nth(1).and_then(|s| s.split('"').next()).unwrap_or("");
    match ty {
        "onoff_result" | "button" => {
            let Ok(v) = serde_json::from_str::<Value>(msg) else { return };
            let Some(ieee) = jstr(&v, "ieee").and_then(eui64::parse) else { return };
            let (button, press) = (v["button"].clone(), v["press"].clone());
            let (ep, ok, error) = (v["ep"].as_u64().unwrap_or(0) as u8, v["ok"].clone(), v["error"].clone());
            let is_result = ty == "onoff_result";
            // Looked up in the web server task: the sender may hold the device list lock
            httpd::queue(move || {
                let out = if is_result {
                    json!({ "type": "command_result", "id": core_api::thing_id(&ieee, ep), "ok": ok, "error": error })
                } else {
                    // The remote's thing id (its first endpoint), plus which button was pressed
                    let ep = devices::snapshot()
                        .iter()
                        .find(|d| d.ieee == ieee)
                        .and_then(|d| core_api::things(d).into_iter().find(|t| t.kind == Kind::Button))
                        .map_or(1, |t| t.ep);
                    json!({ "type": "button", "id": core_api::thing_id(&ieee, ep), "button": button, "press": press })
                };
                send_all(&client_fds(None), &out);
            });
            queue_diff();
        }
        "devices" | "zone" | "device_joined" => queue_diff(),
        _ => {}
    }
}

fn h_events(r: &mut Req) -> R {
    let fd = r.sockfd();
    if r.method() == httpd::GET {
        // Handshake (already answered with 101): refuse = close at once
        let Some(c) = caller(r) else {
            warn!(target: TAG, "Event stream refused: missing or invalid API key");
            return sys::ESP_FAIL;
        };
        let key = match c {
            Caller::Key(k) => k,
            Caller::Browser => "web".into(),
        };
        info!(target: TAG, "Event stream opened (key {key})");
        {
            let mut cl = CLIENTS.lock().unwrap();
            cl.retain(|c| c.fd != fd);
            cl.push(Client { fd, key, rx_us: now_us() });
        }
        httpd::queue(move || {
            // Bring the others up to date first, then the newcomer gets the same list as a snapshot
            diff_and_send(Some(fd));
            let things = LAST.lock().unwrap().clone();
            send_all(&[fd], &json!({ "type": "snapshot", "things": things }));
        });
        return sys::ESP_OK;
    }
    let Some((ty, payload)) = r.ws_recv() else {
        forget(fd);
        return sys::ESP_FAIL;
    };
    if let Some(c) = CLIENTS.lock().unwrap().iter_mut().find(|c| c.fd == fd) {
        c.rx_us = now_us();
    }
    match ty {
        WS_PING => r.ws_send(WS_PONG, &payload),
        WS_CLOSE => {
            forget(fd);
            r.ws_send(WS_CLOSE, &[])
        }
        _ => sys::ESP_OK, // PONG or text from the client: only proves it is alive
    }
}

/// Every 30 s: drop closed and silent clients, ping the others, send any change missed by events.
fn tick() {
    httpd::queue(|| {
        let open = httpd::ws_clients();
        let now = now_us();
        let mut silent = Vec::new();
        {
            let mut cl = CLIENTS.lock().unwrap();
            cl.retain(|c| open.contains(&c.fd));
            cl.retain(|c| {
                let alive = now - c.rx_us < SILENT_US;
                if !alive {
                    silent.push(c.fd);
                }
                alive
            });
        }
        for fd in silent {
            warn!(target: TAG, "Event stream silent for 90 s, closing it");
            httpd::close(fd);
        }
        for fd in client_fds(None) {
            httpd::ws_send_to(fd, WS_PING, &[]);
        }
        diff_and_send(None);
    });
    sched::after(PING_MS, tick);
}

// ---------- Key management (logged-in browser only) ----------
fn h_keys(r: &mut Req) -> R {
    if !authed(r) {
        return err(r, 401, "Not logged in");
    }
    let now = auth::uptime_now();
    let keys: Vec<Value> = auth::keys()
        .iter()
        .map(|k| {
            let id = k.id();
            json!({
                "id": id,
                "label": k.label,
                "created_ago_s": now.wrapping_sub(k.created_s),
                "used_ago_s": if k.used_s != 0 { now.wrapping_sub(k.used_s) as i64 } else { -1 },
                "connected": connected(&id),
            })
        })
        .collect();
    send_json(r, 200, &json!({ "keys": keys, "max": zgw_core::store::KEYS_MAX }))
}

fn h_key_create(r: &mut Req) -> R {
    if !authed(r) {
        return err(r, 401, "Not logged in");
    }
    let v = match read_body(r, true) {
        Ok(v) => v,
        Err(_) => return sys::ESP_OK,
    };
    let label = jstr(&v, "label").unwrap_or("").trim();
    if label.is_empty() || label.len() > LABEL_MAX {
        return err(r, 400, "Name must be 1–31 bytes");
    }
    match auth::key_create(label) {
        Ok((id, key)) => send_json(r, 200, &json!({ "id": id, "key": key })),
        Err(auth::KeyErr::Full) => err(r, 409, "At most 4 API keys, delete one first"),
        Err(auth::KeyErr::Save) => err(r, 500, "Could not save the key"),
    }
}

fn h_key_delete(r: &mut Req) -> R {
    if !authed(r) {
        return err(r, 401, "Not logged in");
    }
    let v = match read_body(r, true) {
        Ok(v) => v,
        Err(_) => return sys::ESP_OK,
    };
    let Some(id) = jstr(&v, "id").map(str::to_string) else { return err(r, 400, "Missing key id") };
    if !auth::key_delete(&id) {
        return err(r, 404, "Key not found");
    }
    // Close event streams opened with it (sockets are closed from the web server task)
    let fds: Vec<i32> = CLIENTS.lock().unwrap().iter().filter(|c| c.key == id).map(|c| c.fd).collect();
    for &fd in &fds {
        forget(fd);
    }
    httpd::queue(move || fds.into_iter().for_each(httpd::close));
    send_json(r, 200, &json!({}))
}

pub fn start() {
    httpd::register(c"/api/keys", httpd::GET, h_keys, false);
    httpd::register(c"/api/keys", httpd::POST, h_key_create, false);
    httpd::register(c"/api/keys/delete", httpd::POST, h_key_delete, false);
    httpd::register(c"/api/v1/system", httpd::GET, h_system, false);
    httpd::register(c"/api/v1/things", httpd::GET, h_things, false);
    httpd::register(c"/api/v1/things/*", httpd::GET, h_thing, false);
    httpd::register(c"/api/v1/things/*", httpd::POST, h_command, false);
    httpd::register_ws_ctrl(c"/api/v1/events", h_events);
    sched::after(PING_MS, tick);
}
