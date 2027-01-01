//! Setup mode: the board opens its own WiFi "zgw-dev-XXXX" and serves a page at http://192.168.4.1 to set the home
//! WiFi and the pin setup. Saving restarts the board into normal mode. In normal mode the same page is served on the
//! board's address in the home WiFi, behind a login ("admin" / "admin" until changed there).

use std::sync::{Arc, Mutex};
use std::time::Duration;

use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::hal::modem::Modem;
use esp_idf_svc::http::server::{Configuration as HttpCfg, EspHttpConnection, EspHttpServer, Request};
use esp_idf_svc::http::Method;
use esp_idf_svc::io::{EspIOError, Write};
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use esp_idf_svc::wifi::{AccessPointConfiguration, AuthMethod, BlockingWifi, ClientConfiguration, Configuration, EspWifi};
use log::{info, warn};
use serde_json::{json, Value};
use zgw_core::wdev::{mac_str, EpKind, EpState};
use zgw_core::{basic, devcfg};

use crate::store::{Store, CFG_MAX, DEFAULT_LOGIN};

const TAG: &str = "SETUP";
/// With home WiFi already saved, go back to normal mode after this long (e.g. setup mode entered by mistake)
const TIMEOUT_MS: u64 = 10 * 60 * 1000;
/// The pin setup with every byte as %XX, and the other fields
const MAX_BODY: usize = CFG_MAX * 3 + 1024;
const HTML: [(&str, &str); 2] = [("Content-Type", "text/html; charset=utf-8"), ("Cache-Control", "no-store")];

fn url_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                match std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()).ok_or(()) {
                    Ok(v) => {
                        out.push(v);
                        i += 2;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn form_field(body: &str, name: &str) -> Option<String> {
    body.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
        (url_decode(k) == name).then(|| url_decode(v))
    })
}

/// The page, filled in by its own script from the JSON put in place of `/*DATA*/null`
const PAGE: &str = include_str!("setup.html");

/// State of the pins in use, refreshed by the main loop every second
static LIVE: Mutex<Vec<(u8, EpKind, EpState)>> = Mutex::new(Vec::new());

pub fn set_live(v: Vec<(u8, EpKind, EpState)>) {
    *LIVE.lock().unwrap() = v;
}

fn live_json() -> Value {
    let round = |x: Option<f32>| x.map(|x| (x as f64 * 10.0).round() / 10.0);
    LIVE.lock()
        .unwrap()
        .iter()
        .map(|(pin, kind, s)| {
            json!({ "pin": pin, "kind": kind.as_str(), "on": s.on, "active": s.active, "temperature": round(s.temperature),
                "humidity": round(s.humidity), "pm25": round(s.pm25), "pm1": round(s.pm1),
                "pm10": round(s.pm10), "speed": s.speed })
        })
        .collect()
}

/// What the page shows; `more` adds to or replaces the saved values (what was typed when a save is refused).
fn send_page(req: Request<&mut EspHttpConnection>, st: &Store, nets: &[String], locked: bool, more: Value) -> Result<(), EspIOError> {
    let mut d = json!({
        "chip": crate::chip(),
        "mac": mac_str(&crate::sta_mac()),
        "fw": crate::FW_VERSION,
        "paired": st.key().is_some(),
        "ssid": st.wifi().unwrap_or_default().0,
        "cfg": st.cfg_text(),
        "nets": nets,
        "setup": !locked,
        "weak": locked && st.login() == DEFAULT_LOGIN,
        "live": live_json(),
    });
    if let (Some(d), Value::Object(m)) = (d.as_object_mut(), more) {
        d.extend(m);
    }
    let data = d.to_string().replace('<', "\\u003c"); // no "</script>" from a network or pin name
    let (head, tail) = PAGE.split_once("/*DATA*/null").expect("page data mark");
    let mut r = req.into_response(200, None, &HTML)?;
    r.write_all(head.as_bytes())?;
    r.write_all(data.as_bytes())?;
    r.write_all(tail.as_bytes())
}

fn scan(wifi: &mut BlockingWifi<EspWifi<'_>>) -> Vec<String> {
    let mut nets: Vec<(String, i8)> = match wifi.scan() {
        Ok(l) => l.into_iter().filter(|a| !a.ssid.is_empty()).map(|a| (a.ssid.to_string(), a.signal_strength)).collect(),
        Err(e) => {
            warn!(target: TAG, "WiFi scan failed: {e}");
            Vec::new()
        }
    };
    nets.sort_by(|a, b| b.1.cmp(&a.1));
    let mut out: Vec<String> = Vec::new();
    for (n, _) in nets {
        if !out.contains(&n) {
            out.push(n);
        }
    }
    out
}

/// What a request may do: the page is open in setup mode, else it needs the page password (any user name).
fn allowed(req: &Request<&mut EspHttpConnection>, st: &Store, locked: bool) -> bool {
    if !locked {
        return true;
    }
    let Some(h) = req.header("Authorization") else { return false };
    let ok = basic::password_ok(h, &st.login());
    if !ok {
        warn!(target: TAG, "Setup page: wrong password");
        std::thread::sleep(Duration::from_secs(1)); // slows down guessing
    }
    ok
}

fn refuse(req: Request<&mut EspHttpConnection>) -> Result<(), EspIOError> {
    let h = [("WWW-Authenticate", "Basic realm=\"Wi-Fi board\", charset=\"UTF-8\""), ("Content-Type", "text/plain; charset=utf-8")];
    req.into_response(401, None, &h)?.write_all("Wrong password. Forgot it? Hold the BOOT button for 5 s: the board opens its own WiFi, the page there needs no password.\n\
Sai mật khẩu. Quên thì giữ nút BOOT 5 giây: mạch phát WiFi riêng, trang ở đó không hỏi mật khẩu.".as_bytes())
}

/// Read the whole form, None when it is too long.
fn read_body(req: &mut Request<&mut EspHttpConnection>) -> Result<Option<String>, EspIOError> {
    let mut body = Vec::new();
    let mut buf = [0u8; 256];
    loop {
        let n = req.read(&mut buf)?;
        if n == 0 {
            return Ok(Some(String::from_utf8_lossy(&body).into_owned()));
        }
        if body.len() + n > MAX_BODY {
            return Ok(None);
        }
        body.extend_from_slice(&buf[..n]);
    }
}

/// The setup page. `locked`: ask for the page password (home WiFi); open in setup mode, where someone stands at the board.
pub fn serve(st: Arc<Store>, nets: Vec<String>, locked: bool) -> Option<EspHttpServer<'static>> {
    // Few sockets: lwIP has 10 for everything, the gateway link needs one
    let conf = HttpCfg { stack_size: 10240, max_open_sockets: 4, lru_purge_enable: true, ..Default::default() };
    let mut server = EspHttpServer::new(&conf).map_err(|e| warn!(target: TAG, "No setup page: {e}")).ok()?;
    let nets = Arc::new(nets);
    {
        let (st, nets) = (st.clone(), nets.clone());
        server
            .fn_handler("/", Method::Get, move |req| -> Result<(), EspIOError> {
                if !allowed(&req, &st, locked) {
                    return refuse(req);
                }
                send_page(req, &st, &nets, locked, Value::Null)
            })
            .ok()?;
    }
    {
        let st = st.clone();
        server
            .fn_handler("/live", Method::Get, move |req| -> Result<(), EspIOError> {
                if !allowed(&req, &st, locked) {
                    return refuse(req);
                }
                let h = [("Content-Type", "application/json"), ("Cache-Control", "no-store")];
                req.into_response(200, None, &h)?.write_all(live_json().to_string().as_bytes())
            })
            .ok()?;
    }
    server
        .fn_handler("/save", Method::Post, move |mut req| -> Result<(), EspIOError> {
            if !allowed(&req, &st, locked) {
                return refuse(req);
            }
            if !basic::same_origin(req.header("Origin"), req.header("Host")) {
                return req.into_response(403, None, &[])?.write_all(b"Wrong origin");
            }
            let Some(body) = read_body(&mut req)? else {
                return send_page(req, &st, &nets, locked, json!({ "err": "The pin setup is too long." }));
            };
            let ssid = form_field(&body, "ssid").unwrap_or_default().trim().to_string();
            let pass = form_field(&body, "pass").unwrap_or_default();
            let login = form_field(&body, "login").unwrap_or_default();
            let cfg = form_field(&body, "cfg").unwrap_or_default().replace("\r\n", "\n");
            let parsed = devcfg::parse(&cfg);
            let err = if ssid.is_empty() || ssid.len() > 32 {
                Some("Enter the WiFi network name.".to_string())
            } else if !pass.is_empty() && (pass.len() < 8 || pass.len() > 64) {
                Some("The WiFi password must be 8 to 64 characters.".to_string())
            } else if !login.is_empty() && !(5..=96).contains(&login.len()) {
                Some("The page password must be 5 to 32 characters.".to_string())
            } else if cfg.len() > CFG_MAX {
                Some("The pin setup is too long.".to_string())
            } else {
                parsed.as_ref().err().cloned()
            };
            if let Some(e) = err {
                return send_page(req, &st, &nets, locked, json!({ "err": e, "ssid": ssid, "cfg": cfg }));
            }
            // Empty password field keeps the saved one when the network did not change
            let (old_ssid, old_pass) = st.wifi().unwrap_or_default();
            let same = old_ssid == ssid;
            // Another sensor may be on the gas pin now: learn clean air again. New names alone do not matter
            let old = devcfg::parse(&st.cfg_text()).ok().map(|c| (c.eps, c.no_auto));
            if form_field(&body, "air").is_some() || old != parsed.ok().map(|c| (c.eps, c.no_auto)) {
                st.set_gas_clean(None);
            }
            st.set_wifi(&ssid, if pass.is_empty() && same { &old_pass } else { &pass });
            st.set_cfg_text(&cfg);
            if !login.is_empty() {
                st.set_login(&login);
            }
            if form_field(&body, "forget").is_some() {
                st.set_key(None);
            }
            info!(target: TAG, "Saved WiFi “{ssid}” and pin setup, restarting");
            crate::restart_soon(1500);
            // On the home WiFi the page comes back by itself after the restart
            send_page(req, &st, &nets, locked, json!({ "done": true, "back": locked && same, "weak": false }))
        })
        .ok()?;
    Some(server)
}

pub fn run(modem: Modem, sysloop: EspSystemEventLoop, part: EspDefaultNvsPartition, st: Arc<Store>, has_creds: bool) -> ! {
    let m = crate::sta_mac();
    let ap_name = format!("zgw-dev-{:02x}{:02x}", m[4], m[5]);
    let mut wifi = BlockingWifi::wrap(EspWifi::new(modem, sysloop.clone(), Some(part)).expect("WiFi"), sysloop)
        .expect("WiFi");
    let ap = AccessPointConfiguration {
        ssid: ap_name.as_str().try_into().unwrap_or_default(),
        auth_method: AuthMethod::None,
        channel: 1,
        max_connections: 4,
        ..Default::default()
    };
    wifi.set_configuration(&Configuration::Mixed(ClientConfiguration::default(), ap)).expect("WiFi config");
    wifi.start().expect("WiFi start");
    crate::limit_tx_power();
    let nets = scan(&mut wifi);
    info!(target: TAG, "Setup mode: join WiFi “{ap_name}”, open http://192.168.4.1 ({} networks found)", nets.len());

    let _server = serve(st, nets, false).expect("HTTP server");

    let start = crate::now_ms();
    loop {
        std::thread::sleep(Duration::from_secs(1));
        if has_creds && crate::now_ms() - start > TIMEOUT_MS {
            info!(target: TAG, "No change for 10 minutes: back to normal mode");
            unsafe { esp_idf_svc::sys::esp_restart() };
        }
    }
}
