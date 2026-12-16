//! Web server: giao diện nhúng (web/), API JSON và WebSocket đẩy sự kiện. API và JSON giữ nguyên như bản C.
//!
//! Bảo mật:
//!  - Mọi API trừ /api/session, /api/setup (chỉ khi chưa có mật khẩu), /api/login cần cookie phiên.
//!  - Mọi POST bắt buộc header X-Requested-With: trang web lạ không tự gửi được (chặn CSRF).

use esp_idf_svc::sys;
use log::{info, warn};
use serde_json::{json, Map, Value};
use zgw_core::eui64;

use crate::httpd::{self, Req, GET, POST};
use crate::util::{ago_s, now_us};
use crate::zigbee::{self, OnOff};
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

// ---------- Tiện ích ----------
fn status_line(status: u16) -> &'static str {
    match status {
        200 => "200 OK",
        202 => "202 Accepted",
        400 => "400 Bad Request",
        401 => "401 Unauthorized",
        403 => "403 Forbidden",
        404 => "404 Not Found",
        409 => "409 Conflict",
        429 => "429 Too Many Requests",
        503 => "503 Service Unavailable",
        _ => "500 Internal Server Error",
    }
}

fn send_json(r: &mut Req, status: u16, v: &Value) -> R {
    r.set_status(status_line(status));
    r.set_type("application/json");
    r.set_header("Cache-Control", "no-store");
    let body = v.to_string();
    r.send(body.as_bytes())
}

fn ok(r: &mut Req, status: u16) -> R {
    send_json(r, status, &json!({}))
}

fn err(r: &mut Req, status: u16, msg: &str) -> R {
    send_json(r, status, &json!({ "error": msg }))
}

fn token(r: &mut Req) -> Option<String> {
    r.cookie(COOKIE)
}

fn authed(r: &mut Req) -> bool {
    token(r).is_some_and(|t| auth::session_valid(&t))
}

/// Đọc thân JSON (≤ MAX_BODY byte). Err: đã gửi lỗi.
fn read_json(r: &mut Req) -> Result<Value, R> {
    if !r.has_header("X-Requested-With") {
        return Err(err(r, 403, "Thiếu header X-Requested-With"));
    }
    let len = r.content_len();
    if len > MAX_BODY {
        return Err(err(r, 400, "Dữ liệu quá lớn"));
    }
    let mut buf = vec![0u8; len];
    let mut got = 0;
    while got < len {
        let n = r.recv(&mut buf[got..]);
        if n <= 0 {
            return Err(err(r, 400, "Không đọc được dữ liệu"));
        }
        got += n as usize;
    }
    if len == 0 {
        return Ok(json!({}));
    }
    serde_json::from_slice(&buf).map_err(|_| err(r, 400, "Dữ liệu không phải JSON"))
}

fn jstr<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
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
            return err($r, 401, "Chưa đăng nhập");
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

/// Làm tròn 1 chữ số thập phân như bản C.
fn r1(x: f64) -> f64 {
    (x * 10.0 + if x < 0.0 { -0.5 } else { 0.5 }).trunc() / 10.0
}

// ---------- JSON trạng thái ----------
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
        "recent_joins": joins,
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
        return err(r, 409, "Gateway đã có mật khẩu, hãy đăng nhập");
    }
    let Some(pw) = jstr(&v, "password").filter(|p| auth::valid_len(p)) else {
        return err(r, 400, "Mật khẩu cần 8–64 ký tự");
    };
    if auth::set_password(pw).is_err() {
        return err(r, 500, "Không lưu được mật khẩu");
    }
    login_ok(r)
}

fn h_login(r: &mut Req) -> R {
    let v = body!(r);
    match auth::check_password(jstr(&v, "password")) {
        Ok(()) => login_ok(r),
        Err(auth::CheckErr::Locked(s)) => {
            send_json(r, 429, &json!({ "error": "Nhập sai nhiều lần, chờ một lát rồi thử lại", "retry_after": s }))
        }
        Err(auth::CheckErr::Wrong) => err(r, 401, "Mật khẩu chưa đúng"),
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
        Err(auth::CheckErr::Locked(_)) => return err(r, 429, "Nhập sai nhiều lần, chờ một lát rồi thử lại"),
        Err(auth::CheckErr::Wrong) => return err(r, 401, "Mật khẩu hiện tại chưa đúng"),
        Ok(()) => {}
    }
    let Some(pw) = jstr(&v, "new").filter(|p| auth::valid_len(p)) else {
        return err(r, 400, "Mật khẩu mới cần 8–64 ký tự");
    };
    if auth::set_password(pw).is_err() {
        // xoá mọi phiên cũ
        return err(r, 500, "Không lưu được mật khẩu");
    }
    login_ok(r) // giữ đăng nhập cho trình duyệt đang đổi
}

fn h_status(r: &mut Req) -> R {
    require_auth!(r);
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
    send_json(r, 200, &json!({ "firmware": fw, "system": sys_o, "wifi": wifi_json(), "zigbee": zigbee_json() }))
}

fn h_wifi_scan(r: &mut Req) -> R {
    require_auth!(r);
    let Some(list) = wifi::scan() else { return err(r, 503, "WiFi đang bận, thử lại sau vài giây") };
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
        Err(wifi::SetErr::Invalid) => err(r, 400, "Tên mạng hoặc mật khẩu WiFi không hợp lệ"),
        Err(wifi::SetErr::Save) => err(r, 500, "Không lưu được thông tin WiFi"),
    }
}

fn h_permit(r: &mut Req) -> R {
    require_auth!(r);
    let v = body!(r);
    let sec = v.get("seconds").and_then(Value::as_f64).map(|s| s as i64).unwrap_or(-1);
    if !(0..=254).contains(&sec) {
        return err(r, 400, "Thời gian ghép phải từ 0 đến 254 giây");
    }
    match zigbee::permit_join(sec as u8) {
        Err(zigbee::PermitErr::NotRunning) => err(r, 503, "Zigbee chưa sẵn sàng"),
        Err(_) => err(r, 500, "Zigbee không nhận lệnh"),
        Ok(()) => {
            let z = zigbee::info();
            send_json(r, 200, &json!({ "permit_join_s": z.permit_left_s, "permit_total_s": z.permit_total_s }))
        }
    }
}

// ---------- Thiết bị và bản đồ sóng ----------
fn device_json(d: &zgw_core::device::Device) -> Value {
    use zgw_core::device::CL_ONOFF;
    let mut j = Map::new();
    j.insert("ieee".into(), eui64::format(&d.ieee).into());
    j.insert("short_addr".into(), d.short_addr.into());
    j.insert("name".into(), d.name.clone().into());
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
    // Endpoint, cluster và trạng thái bật/tắt (công tắc, ổ cắm)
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
                        if e.has_in(CL_ONOFF) {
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
    Value::Object(j)
}

fn h_devices(r: &mut Req) -> R {
    require_auth!(r);
    let devs: Vec<Value> = devices::snapshot()
        .iter()
        .filter(|d| d.short_addr != zgw_core::device::NO_ADDR) // đã rời mạng / đổi địa chỉ
        .map(device_json)
        .collect();
    send_json(r, 200, &json!({ "devices": devs }))
}

/// Gói ZCL nhận gần đây, để gỡ lỗi thiết bị lạ qua WiFi
fn h_frames(r: &mut Req) -> R {
    require_auth!(r);
    let frames: Vec<Value> = devices::get_frames()
        .iter()
        .map(|f| {
            json!({
                "ago_s": ago_s(f.us),
                "src": f.src,
                "ep": f.src_ep,
                "cluster": f.cluster,
                "cmd": f.cmd,
                "fc": f.fc,
                "rssi": f.rssi,
                "lqi": f.lqi,
                "len": f.len,
                "data": f.data.iter().map(|b| format!("{b:02x}")).collect::<String>(),
            })
        })
        .collect();
    send_json(r, 200, &json!({ "frames": frames }))
}

fn h_device_name(r: &mut Req) -> R {
    require_auth!(r);
    let v = body!(r);
    let ieee = jstr(&v, "ieee").and_then(eui64::parse);
    let (Some(ieee), Some(name)) = (ieee, jstr(&v, "name")) else { return err(r, 400, "Thiếu thiết bị hoặc tên") };
    if name.len() >= 32 {
        return err(r, 400, "Tên quá dài, tối đa khoảng 15 chữ có dấu");
    }
    match devices::rename(&ieee, name.trim_matches(' ')) {
        Ok(()) => ok(r, 200),
        Err(devices::RenameErr::NotFound) => err(r, 404, "Không tìm thấy thiết bị này"),
        Err(devices::RenameErr::TooLong) => err(r, 400, "Tên không hợp lệ"),
    }
}

/// Bật / tắt / đảo một endpoint. Trả về ngay; kết quả (hoặc lỗi "Thiết bị không trả lời" sau 3 giây) đẩy qua
/// WebSocket sự kiện onoff_result, vì web server chỉ có một task, chờ ở đây sẽ treo mọi trang đang mở.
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
    let (Some(ieee), Some(ep), Some(cmd)) = (ieee, ep, cmd) else {
        return err(r, 400, "Thiếu thiết bị, endpoint hoặc lệnh (on, off, toggle)");
    };
    if !zigbee::running() {
        return err(r, 503, "Zigbee chưa sẵn sàng");
    }
    match devices::onoff(&ieee, ep as u8, cmd) {
        Ok(()) => ok(r, 202),
        Err(devices::CmdErr::NotFound) => err(r, 404, "Không tìm thấy thiết bị này"),
        Err(devices::CmdErr::NotSupported) => err(r, 400, "Nút này không bật/tắt được"),
        Err(devices::CmdErr::Full) => {
            err(r, 503, "Đang chờ thiết bị trả lời các lệnh trước, thử lại sau vài giây")
        }
        Err(devices::CmdErr::Busy) => err(r, 503, "Zigbee đang bận, thử lại sau vài giây"),
        Err(devices::CmdErr::Failed) => err(r, 500, "Zigbee không gửi được lệnh"),
    }
}

fn h_map(r: &mut Req) -> R {
    require_auth!(r);
    let (links, info) = devices::get_map();
    let links: Vec<Value> = links
        .iter()
        .map(|l| json!({ "from": l.from, "to": l.to, "lqi": l.lqi, "relation": l.relation }))
        .collect();
    send_json(
        r,
        200,
        &json!({
            "scanning": info.scanning,
            "scanned_ago_s": if info.scanned_us != 0 { ago_s(info.scanned_us) } else { -1 },
            "routers_total": info.routers_total,
            "routers_failed": info.routers_failed,
            "links": links,
        }),
    )
}

fn h_map_scan(r: &mut Req) -> R {
    require_auth!(r);
    if !zigbee::running() {
        return err(r, 503, "Zigbee chưa sẵn sàng");
    }
    match devices::scan_map() {
        Ok(()) => ok(r, 202),
        Err(()) => err(r, 503, "Zigbee đang bận, thử lại sau vài giây"),
    }
}

/// Nhận file firmware (thân request là nội dung file .bin), ghi vào phân vùng OTA còn lại rồi khởi động lại.
fn h_ota(r: &mut Req) -> R {
    require_auth!(r);
    if !r.has_header("X-Requested-With") {
        return err(r, 403, "Thiếu header X-Requested-With");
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
        // Mạng chậm thì chờ thêm, nhưng máy gửi bỏ đi giữa chừng thì phải thôi, không là kẹt cả web server
        if got == sys::HTTPD_SOCK_ERR_TIMEOUT {
            timeouts += 1;
            if timeouts < 3 {
                continue;
            }
        }
        if got <= 0 {
            ota::abort();
            warn!(target: TAG, "Mất kết nối khi đang nhận firmware");
            return sys::ESP_FAIL;
        }
        timeouts = 0;
        if let Err(e) = ota::write(&buf[..got as usize]) {
            ota::abort();
            // Bỏ phần còn lại để trình duyệt nhận được thông báo lỗi
            r.set_header("Connection", "close");
            return err(r, 400, &e);
        }
        left -= got as usize;
    }
    if let Err(e) = ota::end() {
        return err(r, 400, &e);
    }
    warn!(target: TAG, "Nhận firmware xong sau {} ms, khởi động lại để chạy bản mới", (now_us() - t0) / 1000);
    crate::util::restart_after(1000);
    ok(r, 200)
}

fn h_reboot(r: &mut Req) -> R {
    require_auth!(r);
    let _ = body!(r);
    warn!(target: TAG, "Khởi động lại theo yêu cầu từ web");
    crate::util::restart_after(800);
    ok(r, 202)
}

// ---------- WebSocket ----------
fn h_ws(r: &mut Req) -> R {
    if r.method() == GET {
        // Bắt tay: chỉ nhận trình duyệt đã đăng nhập
        return if authed(r) { sys::ESP_OK } else { sys::ESP_FAIL };
    }
    r.ws_drain() // khung trình duyệt gửi lên: không dùng
}

fn on_wifi_change() {
    httpd::broadcast(&json!({ "type": "wifi", "wifi": wifi_json() }).to_string());
}

// ---------- File giao diện ----------
fn h_static(r: &mut Req) -> R {
    let uri = r.uri().to_string();
    let path = uri.split(['?', '#']).next().unwrap_or("/");
    let path = if path == "/" { "/index.html" } else { path };
    let Some(f) = WEB_FILES.iter().find(|f| f.path == path) else {
        if wifi::status().ap_active {
            // WiFi cài đặt: mọi đường dẫn lạ (điện thoại kiểm tra captive portal) chuyển về trang chính
            r.set_status("302 Found");
            r.set_header("Location", "http://192.168.4.1/");
            return r.send(&[]);
        }
        return r.send_404("Không có trang này");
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

// ---------- Khởi động ----------
pub fn start() {
    httpd::start().expect("Không mở được web server");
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
        (c"/api/reboot", POST, h_reboot, false),
        (c"/api/ota", POST, h_ota, false),
        (c"/api/devices", GET, h_devices, false),
        (c"/api/devices/name", POST, h_device_name, false),
        (c"/api/devices/onoff", POST, h_device_onoff, false),
        (c"/api/zigbee/map", GET, h_map, false),
        (c"/api/zigbee/frames", GET, h_frames, false),
        (c"/api/zigbee/map/scan", POST, h_map_scan, false),
        (c"/ws", GET, h_ws, true),
        (c"/*", GET, h_static, false),
    ];
    for &(uri, m, h, ws) in routes {
        httpd::register(uri, m, h, ws);
    }
    zigbee::set_event_cb(httpd::broadcast);
    wifi::set_change_cb(on_wifi_change);
    info!(target: TAG, "Web server chạy ở cổng 80 ({} file giao diện)", WEB_FILES.len());
}
