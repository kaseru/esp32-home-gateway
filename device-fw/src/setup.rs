//! Setup mode: the board opens its own WiFi "zgw-dev-XXXX" and serves a page at http://192.168.4.1 to set the home
//! WiFi and the pin setup. Saving restarts the board into normal mode. In normal mode the same page is served on the
//! board's address in the home WiFi, with the WiFi password as login.

use std::sync::Arc;
use std::time::Duration;

use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::hal::modem::Modem;
use esp_idf_svc::http::server::{Configuration as HttpCfg, EspHttpConnection, EspHttpServer, Request};
use esp_idf_svc::http::Method;
use esp_idf_svc::io::{EspIOError, Write};
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use esp_idf_svc::wifi::{AccessPointConfiguration, AuthMethod, BlockingWifi, ClientConfiguration, Configuration, EspWifi};
use log::{info, warn};
use zgw_core::{basic, devcfg};
use zgw_core::wdev::mac_str;

use crate::store::Store;

const TAG: &str = "SETUP";
/// With home WiFi already saved, go back to normal mode after this long (e.g. setup mode entered by mistake)
const TIMEOUT_MS: u64 = 10 * 60 * 1000;
const MAX_BODY: usize = 2048;
const HTML: [(&str, &str); 2] = [("Content-Type", "text/html; charset=utf-8"), ("Cache-Control", "no-store")];

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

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

const HELP: &str = "One endpoint per line, numbered in order:
  switch 8 low btn=9   relay on GPIO 8 (on when low), push button on GPIO 9
  contact 4            door contact on GPIO 4 (open = high)
  water 5 low          leak sensor on GPIO 5 (wet = low)
  smoke 6 low / motion 7 / vibration 10
  dust 3               ZPH02 dust sensor, PM2.5 output on GPIO 3 (MOD open)
  climate 5            DHT11 on GPIO 5
  gas 0 analog         MQ-2 AO on GPIO 0, through a 10k/10k divider
ESP32-C3 finds these by itself on free pins: DHT11 on 4, motion on 3,
MQ-2 on 1 (divider). Write \"auto off\" to stop that.
Optional: model My-Board, gateway 192.168.1.10";

const STYLE: &str = "body{font:16px system-ui,sans-serif;margin:0;background:#f6f7f9;color:#1c2024}
main{max-width:480px;margin:0 auto;padding:24px 16px}h1{font-size:22px;margin:0 0 4px}
.sub{color:#5b6470;margin:0 0 20px;font-size:14px}.card{background:#fff;border:1px solid #e3e6ea;border-radius:12px;padding:16px;margin-bottom:16px}
label{display:block;font-weight:600;font-size:14px;margin:12px 0 6px}label:first-child{margin-top:0}
input,textarea{box-sizing:border-box;width:100%;font:inherit;padding:10px 12px;border:1px solid #cfd4da;border-radius:8px}
textarea{font-family:ui-monospace,monospace;font-size:14px;min-height:120px}
input:focus-visible,textarea:focus-visible,button:focus-visible{outline:2px solid #2563eb;outline-offset:2px}
.check{display:flex;gap:8px;align-items:center;font-weight:400}.check input{width:auto}
pre{background:#f1f3f5;border-radius:8px;padding:10px;font-size:13px;white-space:pre-wrap;margin:8px 0 0}
dl{display:grid;grid-template-columns:auto 1fr;gap:6px 12px;margin:0;font-size:14px}dt{color:#5b6470}dd{margin:0}
button{width:100%;padding:12px;font:inherit;font-weight:600;color:#fff;background:#2563eb;border:0;border-radius:8px;cursor:pointer}
.err{background:#fdecec;color:#a61b1b;border-radius:8px;padding:10px 12px;margin-bottom:16px}";

/// Vietnamese labels, swapped in by the page script when the phone's language is Vietnamese
const VI: &str = r#"{"Wi-Fi device setup":"Cài đặt thiết bị Wi-Fi","Home WiFi":"WiFi nhà","Network name":"Tên mạng","Password":"Mật khẩu","Leave empty for an open network":"Để trống nếu mạng không có mật khẩu","Leave empty to keep the saved one":"Để trống để giữ mật khẩu đang lưu","Pins":"Chân GPIO","Forget the gateway (pair again)":"Quên gateway (ghép lại từ đầu)","Save and restart":"Lưu và khởi động lại","Board":"Mạch","Firmware":"Phiên bản","Gateway":"Gateway","Paired":"Đã ghép","Not paired":"Chưa ghép","Saved. The board is restarting and joins your WiFi.":"Đã lưu. Mạch đang khởi động lại và vào WiFi nhà.","Then open the gateway web, Devices, Add Wi-Fi device.":"Sau đó mở web gateway, mục Thiết bị, bấm Thêm thiết bị Wi-Fi."}"#;

fn page(st: &Store, nets: &[String], err: Option<&str>, cfg_text: Option<&str>) -> String {
    let (ssid, _) = st.wifi().unwrap_or_default();
    let cfg = cfg_text.map(str::to_string).unwrap_or_else(|| st.cfg_text());
    let opts: String = nets.iter().map(|n| format!("<option value=\"{}\">", esc(n))).collect();
    let err = err.map(|e| format!("<div class=err>{}</div>", esc(e))).unwrap_or_default();
    let paired = if st.key().is_some() { "Paired" } else { "Not paired" };
    format!(
        "<!doctype html><html><head><meta charset=utf-8><meta name=viewport content=\"width=device-width,initial-scale=1\">\
<title>Wi-Fi device setup</title><style>{STYLE}</style></head><body><main>\
<h1 data-t>Wi-Fi device setup</h1><p class=sub>{chip} · {mac}</p>{err}\
<form method=post action=/save>\
<div class=card><label for=ssid data-t>Network name</label><input id=ssid name=ssid list=nets required maxlength=32 value=\"{ssid}\">\
<datalist id=nets>{opts}</datalist>\
<label for=pass data-t>Password</label><input id=pass name=pass type=password maxlength=64 placeholder=\"{pass_hint}\" data-tp></div>\
<div class=card><label for=cfg data-t>Pins</label><textarea id=cfg name=cfg spellcheck=false>{cfg}</textarea><pre>{help}</pre></div>\
<div class=card><dl><dt data-t>Board</dt><dd>{chip}</dd><dt data-t>Firmware</dt><dd>{fw}</dd><dt data-t>Gateway</dt><dd data-t>{paired}</dd></dl>\
<label class=check><input type=checkbox name=forget value=1><span data-t>Forget the gateway (pair again)</span></label></div>\
<button data-t>Save and restart</button></form></main>{script}</body></html>",
        chip = crate::chip(),
        mac = mac_str(&crate::sta_mac()),
        ssid = esc(&ssid),
        pass_hint = if ssid.is_empty() { "Leave empty for an open network" } else { "Leave empty to keep the saved one" },
        cfg = esc(&cfg),
        help = esc(HELP),
        fw = crate::FW_VERSION,
        script = script(),
    )
}

fn script() -> String {
    format!(
        "<script>if(navigator.language.startsWith('vi')){{const V={VI};\
document.querySelectorAll('[data-t]').forEach(e=>{{const v=V[e.textContent.trim()];if(v)e.textContent=v}});\
document.querySelectorAll('[data-tp]').forEach(e=>{{const v=V[e.placeholder];if(v)e.placeholder=v}});\
document.documentElement.lang='vi'}}</script>"
    )
}

fn done_page(paired: bool, back: bool) -> String {
    let next = if paired { "" } else { "<p data-t>Then open the gateway web, Devices, Add Wi-Fi device.</p>" };
    let back = if back { "<meta http-equiv=refresh content=\"15;url=/\">" } else { "" };
    format!(
        "<!doctype html><html><head><meta charset=utf-8><meta name=viewport content=\"width=device-width,initial-scale=1\">{back}\
<title>Wi-Fi device setup</title><style>{STYLE}</style></head><body><main><div class=card>\
<p data-t>Saved. The board is restarting and joins your WiFi.</p>{next}</div></main>{}</body></html>",
        script()
    )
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

/// What a request may do: the page is open in setup mode, else it needs the WiFi password (any user name).
fn allowed(req: &Request<&mut EspHttpConnection>, login: &Option<String>) -> bool {
    let Some(want) = login else { return true };
    let Some(h) = req.header("Authorization") else { return false };
    let ok = basic::password_ok(h, want);
    if !ok {
        warn!(target: TAG, "Setup page: wrong password");
        std::thread::sleep(Duration::from_secs(1)); // slows down guessing
    }
    ok
}

fn refuse(req: Request<&mut EspHttpConnection>) -> Result<(), EspIOError> {
    let h = [("WWW-Authenticate", "Basic realm=\"WiFi password\", charset=\"UTF-8\""), ("Content-Type", "text/plain; charset=utf-8")];
    req.into_response(401, None, &h)?.write_all("Password = the home WiFi password / Mật khẩu = mật khẩu WiFi nhà".as_bytes())
}

/// The setup page. `login`: password it asks for (home WiFi), None in setup mode.
pub fn serve(st: Arc<Store>, nets: Vec<String>, login: Option<String>) -> Option<EspHttpServer<'static>> {
    // Few sockets: lwIP has 10 for everything, the gateway link needs one
    let conf = HttpCfg { stack_size: 10240, max_open_sockets: 4, lru_purge_enable: true, ..Default::default() };
    let mut server = EspHttpServer::new(&conf).map_err(|e| warn!(target: TAG, "No setup page: {e}")).ok()?;
    let (nets, login) = (Arc::new(nets), Arc::new(login));
    {
        let (st, nets, login) = (st.clone(), nets.clone(), login.clone());
        server
            .fn_handler("/", Method::Get, move |req| -> Result<(), EspIOError> {
                if !allowed(&req, &login) {
                    return refuse(req);
                }
                let html = page(&st, &nets, None, None);
                req.into_response(200, None, &HTML)?.write_all(html.as_bytes())
            })
            .ok()?;
    }
    server
        .fn_handler("/save", Method::Post, move |mut req| -> Result<(), EspIOError> {
            if !allowed(&req, &login) {
                return refuse(req);
            }
            if !basic::same_origin(req.header("Origin"), req.header("Host")) {
                return req.into_response(403, None, &[])?.write_all(b"Wrong origin");
            }
            let mut body = Vec::new();
            let mut buf = [0u8; 256];
            loop {
                let n = req.read(&mut buf)?;
                if n == 0 || body.len() + n > MAX_BODY {
                    break;
                }
                body.extend_from_slice(&buf[..n]);
            }
            let body = String::from_utf8_lossy(&body).into_owned();
            let ssid = form_field(&body, "ssid").unwrap_or_default().trim().to_string();
            let pass = form_field(&body, "pass").unwrap_or_default();
            let cfg = form_field(&body, "cfg").unwrap_or_default().replace("\r\n", "\n");
            let forget = form_field(&body, "forget").is_some();
            let old_pass = st.wifi().map(|w| w.1).unwrap_or_default();
            let err = if ssid.is_empty() || ssid.len() > 32 {
                Some("Enter the WiFi network name (up to 32 characters).".to_string())
            } else if !pass.is_empty() && (pass.len() < 8 || pass.len() > 64) {
                Some("The WiFi password must be 8 to 64 characters.".to_string())
            } else {
                devcfg::parse(&cfg).err().map(|e| format!("Pins: {e}"))
            };
            let html = if let Some(e) = err {
                page(&st, &nets, Some(&e), Some(&cfg))
            } else {
                // Empty password field keeps the saved one when the network did not change
                let same = st.wifi().is_some_and(|w| w.0 == ssid);
                st.set_wifi(&ssid, if pass.is_empty() && same { &old_pass } else { &pass });
                st.set_cfg_text(&cfg);
                st.set_gas_clean(None); // maybe another sensor: learn clean air again
                if forget {
                    st.set_key(None);
                }
                info!(target: TAG, "Saved WiFi “{ssid}” and pin setup, restarting");
                crate::restart_soon(1500);
                // On the home WiFi the page comes back by itself after the restart
                done_page(st.key().is_some(), login.is_some() && same)
            };
            req.into_response(200, None, &HTML)?.write_all(html.as_bytes())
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

    let _server = serve(st, nets, None).expect("HTTP server");

    let start = crate::now_ms();
    loop {
        std::thread::sleep(Duration::from_secs(1));
        if has_creds && crate::now_ms() - start > TIMEOUT_MS {
            info!(target: TAG, "No change for 10 minutes: back to normal mode");
            unsafe { esp_idf_svc::sys::esp_restart() };
        }
    }
}
