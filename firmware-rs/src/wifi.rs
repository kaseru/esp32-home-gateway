//! Quản lý WiFi (giống bản C):
//!  - WiFi và Zigbee dùng chung radio. Khi Zigbee chạy vai trò Coordinator thì SoftAP chỉ phát được beacon, điện thoại
//!    KHÔNG vào được. Vì vậy chia 2 chế độ:
//!  - Chế độ cài đặt (chưa có WiFi nhà, hoặc mất WiFi nhà quá 5 phút): phát WiFi "ZGW-xxxx" (mạng mở, 192.168.4.1),
//!    Zigbee chưa bật. Vào được WiFi nhà thì 2 phút sau tắt WiFi cài đặt rồi mới bật Zigbee (xem `wait_setup_done`).
//!  - Chế độ thường: chỉ nối WiFi nhà, mất mạng thì tự thử lại. Quá 5 phút không vào được thì khởi động lại vào
//!    chế độ cài đặt (Zigbee không tắt được giữa chừng nên phải khởi động lại).
//!  - Bật coexistence và chế độ tiết kiệm MIN_MODEM theo khuyến nghị của Espressif.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::Duration;

use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::hal::modem::Modem;
use esp_idf_svc::sys;
use esp_idf_svc::timer::EspTimer;
use esp_idf_svc::wifi::WifiDriver;
use log::{info, warn};

use crate::captive_dns;
use crate::nvs::Nvs;
use crate::util::{cstr, mac_str, now_us, read_mac, timer};

const TAG: &str = "WIFI";
pub const HOSTNAME: &str = "zgw";
const NS: &str = "wifi";
const SETUP_AFTER: Duration = Duration::from_secs(5 * 60);
const AP_OFF_AFTER: Duration = Duration::from_secs(120);
const FAILS_BEFORE_FAILED: i32 = 3;
const ROAM_CHECK: Duration = Duration::from_secs(3 * 60);
const ROAM_WEAK_DBM: i8 = -67;
const ROAM_GAIN_DB: i8 = 10;
const ROAM_LOCK_TRIES: i32 = 3;
pub const AP_IP: &str = "192.168.4.1";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    NotConfigured,
    Connecting,
    Connected,
    /// Thử nhiều lần không vào được, vẫn tiếp tục thử ngầm
    Failed,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            State::Connecting => "connecting",
            State::Connected => "connected",
            State::Failed => "failed",
            State::NotConfigured => "not_configured",
        }
    }
}

#[derive(Clone)]
pub struct Status {
    pub state: State,
    pub ssid: String,
    pub ip: String,
    pub rssi: i8,
    /// Điểm phát đang nối (WiFi mesh có nhiều điểm cùng tên)
    pub bssid: [u8; 6],
    pub channel: u8,
    /// Số lần tự chuyển sang điểm phát mạnh hơn từ lúc khởi động
    pub roams: u16,
    /// Lúc vào mạng (now_us), 0 = chưa
    pub connected_us: i64,
    pub error: String,
    /// Đang phát WiFi cài đặt
    pub ap_active: bool,
    pub ap_ssid: String,
}

pub struct ScanItem {
    pub ssid: String,
    pub rssi: i8,
    pub secure: bool,
    pub bssid: [u8; 6],
    pub channel: u8,
}

static ST: Mutex<Status> = Mutex::new(Status {
    state: State::NotConfigured,
    ssid: String::new(),
    ip: String::new(),
    rssi: 0,
    bssid: [0; 6],
    channel: 0,
    roams: 0,
    connected_us: 0,
    error: String::new(),
    ap_active: false,
    ap_ssid: String::new(),
});
static PASS: Mutex<String> = Mutex::new(String::new());
static FAILS: AtomicI32 = AtomicI32::new(0);
static SCANNING: AtomicBool = AtomicBool::new(false);
static SETUP_MODE: AtomicBool = AtomicBool::new(false);
/// Điểm phát đang khoá vào và số lần thử còn lại (> 0: đang khoá)
static ROAM: Mutex<([u8; 6], i32)> = Mutex::new(([0; 6], 0));
static CHANGE_CB: OnceLock<fn()> = OnceLock::new();

/// Cờ sự kiện: (đã xong chế độ cài đặt, đã có IP)
static EVENTS: (Mutex<(bool, bool)>, Condvar) = (Mutex::new((false, false)), Condvar::new());

struct Timers {
    retry: EspTimer<'static>,
    fallback: EspTimer<'static>,
    ap_off: EspTimer<'static>,
}
// SAFETY: esp_timer_start/stop an toàn khi gọi từ nhiều task
unsafe impl Sync for Timers {}
static TIMERS: OnceLock<Timers> = OnceLock::new();

fn timers() -> &'static Timers {
    TIMERS.get().expect("wifi chưa khởi động")
}

/// Giữ qua lần khởi động lại mềm (esp_restart), mất khi rút điện
const SETUP_MAGIC: u32 = 0x5e7a_9b01;
#[link_section = ".rtc_noinit.zgw_setup"]
static mut BOOT_SETUP_MAGIC: u32 = 0;

fn notify() {
    if let Some(cb) = CHANGE_CB.get() {
        cb();
    }
}

fn set_events(f: impl FnOnce(&mut (bool, bool))) {
    let mut g = EVENTS.0.lock().unwrap();
    f(&mut g);
    EVENTS.1.notify_all();
}

fn reason_str(r: u32) -> &'static str {
    use sys::*;
    #[allow(non_upper_case_globals)]
    match r {
        wifi_err_reason_t_WIFI_REASON_AUTH_FAIL | wifi_err_reason_t_WIFI_REASON_MIC_FAILURE => "Sai mật khẩu WiFi",
        wifi_err_reason_t_WIFI_REASON_4WAY_HANDSHAKE_TIMEOUT | wifi_err_reason_t_WIFI_REASON_HANDSHAKE_TIMEOUT => {
            "Router không xác nhận mật khẩu (sai mật khẩu hoặc router bận)"
        }
        wifi_err_reason_t_WIFI_REASON_NO_AP_FOUND
        | wifi_err_reason_t_WIFI_REASON_NO_AP_FOUND_W_COMPATIBLE_SECURITY
        | wifi_err_reason_t_WIFI_REASON_NO_AP_FOUND_IN_AUTHMODE_THRESHOLD
        | wifi_err_reason_t_WIFI_REASON_NO_AP_FOUND_IN_RSSI_THRESHOLD => {
            "Không thấy mạng này (gateway chỉ dùng được WiFi 2,4 GHz)"
        }
        wifi_err_reason_t_WIFI_REASON_ASSOC_FAIL | wifi_err_reason_t_WIFI_REASON_CONNECTION_FAIL => "Router từ chối kết nối",
        wifi_err_reason_t_WIFI_REASON_BEACON_TIMEOUT => "Mất tín hiệu router",
        _ => "Mất kết nối",
    }
}

fn copy_str(dst: &mut [u8], s: &str) {
    let n = s.len().min(dst.len() - 1);
    dst[..n].copy_from_slice(&s.as_bytes()[..n]);
}

fn save_credentials(ssid: Option<&str>, pass: Option<&str>) -> Result<(), sys::EspError> {
    let h = Nvs::open(NS, true)?;
    match ssid {
        Some(s) => h.set_str("ssid", s)?,
        None => h.erase_key("ssid")?,
    }
    match pass {
        Some(p) => h.set_str("pass", p)?,
        None => h.erase_key("pass")?,
    }
    h.commit()
}

// ---------- WiFi cài đặt (AP) ----------
fn ap_start() {
    let ap_ssid = {
        let st = ST.lock().unwrap();
        if st.ap_active {
            return;
        }
        st.ap_ssid.clone()
    };
    let mut cfg = sys::wifi_config_t::default();
    unsafe {
        copy_str(&mut cfg.ap.ssid, &ap_ssid);
        cfg.ap.ssid_len = ap_ssid.len() as u8;
        cfg.ap.channel = 1;
        cfg.ap.max_connection = 4;
        cfg.ap.authmode = sys::wifi_auth_mode_t_WIFI_AUTH_OPEN;
        sys::esp!(sys::esp_wifi_set_mode(sys::wifi_mode_t_WIFI_MODE_APSTA)).unwrap();
        sys::esp!(sys::esp_wifi_set_config(sys::wifi_interface_t_WIFI_IF_AP, &mut cfg)).unwrap();
    }
    captive_dns::start();
    ST.lock().unwrap().ap_active = true;
    info!(target: TAG, "Bật WiFi cài đặt \"{ap_ssid}\" (mở trình duyệt vào http://{AP_IP})");
    notify();
}

fn ap_stop() {
    if !ST.lock().unwrap().ap_active {
        return;
    }
    captive_dns::stop();
    unsafe { sys::esp!(sys::esp_wifi_set_mode(sys::wifi_mode_t_WIFI_MODE_STA)).unwrap() };
    ST.lock().unwrap().ap_active = false;
    info!(target: TAG, "Tắt WiFi cài đặt");
    notify();
}

pub fn reboot_to_setup() -> ! {
    unsafe {
        std::ptr::write_volatile(&raw mut BOOT_SETUP_MAGIC, SETUP_MAGIC);
        sys::esp_restart()
    }
}

/// Đã vào WiFi nhà được 2 phút: tắt WiFi cài đặt, rời chế độ cài đặt để bật Zigbee
fn on_ap_off_timer() {
    if ST.lock().unwrap().state == State::Connected {
        ap_stop();
        if SETUP_MODE.swap(false, Ordering::SeqCst) {
            info!(target: TAG, "Xong chế độ cài đặt");
            set_events(|e| e.0 = true);
        }
    }
}

fn on_fallback_timer() {
    if !SETUP_MODE.load(Ordering::SeqCst) && ST.lock().unwrap().state != State::Connected {
        warn!(target: TAG, "5 phút chưa vào được WiFi nhà, khởi động lại vào chế độ cài đặt");
        reboot_to_setup();
    }
}

// ---------- Kết nối WiFi nhà (STA) ----------
fn sta_connect() {
    let ssid = ST.lock().unwrap().ssid.clone();
    if ssid.is_empty() || SCANNING.load(Ordering::SeqCst) {
        return;
    }
    let pass = PASS.lock().unwrap().clone();
    let mut cfg = sys::wifi_config_t::default();
    unsafe {
        copy_str(&mut cfg.sta.ssid, &ssid);
        copy_str(&mut cfg.sta.password, &pass);
        cfg.sta.threshold.authmode =
            if pass.is_empty() { sys::wifi_auth_mode_t_WIFI_AUTH_OPEN } else { sys::wifi_auth_mode_t_WIFI_AUTH_WPA_PSK };
        cfg.sta.pmf_cfg.capable = true;
        cfg.sta.scan_method = sys::wifi_scan_method_t_WIFI_ALL_CHANNEL_SCAN;
        cfg.sta.sort_method = sys::wifi_sort_method_t_WIFI_CONNECT_AP_BY_SIGNAL;
        let mut roam = ROAM.lock().unwrap();
        if roam.1 > 0 {
            roam.1 -= 1;
            cfg.sta.bssid_set = true;
            cfg.sta.bssid = roam.0;
        }
        sys::esp_wifi_set_config(sys::wifi_interface_t_WIFI_IF_STA, &mut cfg);
        sys::esp_wifi_connect();
    }
}

fn ap_info() -> Option<sys::wifi_ap_record_t> {
    let mut ap = sys::wifi_ap_record_t::default();
    (unsafe { sys::esp_wifi_sta_get_ap_info(&mut ap) } == sys::ESP_OK).then_some(ap)
}

unsafe extern "C" fn on_event(_arg: *mut c_void, base: sys::esp_event_base_t, id: i32, data: *mut c_void) {
    let t = timers();
    if base == sys::WIFI_EVENT && id as u32 == sys::wifi_event_t_WIFI_EVENT_STA_START {
        sta_connect();
    } else if base == sys::WIFI_EVENT && id as u32 == sys::wifi_event_t_WIFI_EVENT_STA_DISCONNECTED {
        let d = &*(data as *const sys::wifi_event_sta_disconnected_t);
        let (was_connected, ssid, err) = {
            let mut st = ST.lock().unwrap();
            if st.ssid.is_empty() {
                return; // đã quên mạng
            }
            let fails = FAILS.fetch_add(1, Ordering::SeqCst) + 1;
            let was = st.state == State::Connected;
            st.ip.clear();
            st.error = reason_str(d.reason as u32).to_string();
            st.state = if fails >= FAILS_BEFORE_FAILED { State::Failed } else { State::Connecting };
            (was, st.ssid.clone(), st.error.clone())
        };
        let fails = FAILS.load(Ordering::SeqCst);
        warn!(target: TAG, "Mất kết nối \"{ssid}\" (lý do {}: {err}), lần {fails}", d.reason);
        if was_connected {
            // Vừa rớt mạng: 5 phút chưa có lại thì về chế độ cài đặt
            let _ = t.fallback.cancel();
            let _ = t.fallback.after(SETUP_AFTER);
            let _ = t.ap_off.cancel();
        }
        // Thử lại: nhanh lúc đầu, sau đó thưa dần để không làm phiền điện thoại đang nối WiFi cài đặt
        let delay = if fails < 3 { 2000 } else if fails < 10 { 10_000 } else { 30_000 };
        let _ = t.retry.cancel();
        let _ = t.retry.after(Duration::from_millis(delay));
        notify();
    } else if base == sys::IP_EVENT && id as u32 == sys::ip_event_t_IP_EVENT_STA_GOT_IP {
        let e = &*(data as *const sys::ip_event_got_ip_t);
        let ip = std::net::Ipv4Addr::from(u32::from_be(e.ip_info.ip.addr)).to_string();
        let ap = ap_info();
        let (ssid, ap_active) = {
            let mut st = ST.lock().unwrap();
            st.ip = ip.clone();
            st.state = State::Connected;
            st.connected_us = now_us();
            st.error.clear();
            if let Some(ap) = &ap {
                st.rssi = ap.rssi;
            }
            (st.ssid.clone(), st.ap_active)
        };
        FAILS.store(0, Ordering::SeqCst);
        let _ = t.fallback.cancel();
        set_events(|e| e.1 = true);
        info!(target: TAG, "Đã vào WiFi \"{ssid}\", IP {ip}, mở http://{HOSTNAME}.local");
        if let Some(ap) = &ap {
            info!(target: TAG, "Điểm phát {}, kênh {}, sóng {} dBm", mac_str(&ap.bssid), ap.primary, ap.rssi);
        }
        ROAM.lock().unwrap().1 = 0; // đã vào: lần mất mạng sau lại cho chọn điểm phát tự do
        if ap_active {
            let _ = t.ap_off.cancel();
            let _ = t.ap_off.after(AP_OFF_AFTER);
        }
        notify();
    }
}

// ---------- API ----------
pub fn start(modem: Modem) {
    unsafe {
        sys::esp!(sys::esp_netif_init()).unwrap();
    }
    let sysloop = EspSystemEventLoop::take().expect("event loop");
    let sta = unsafe { sys::esp_netif_create_default_wifi_sta() };
    unsafe { sys::esp_netif_create_default_wifi_ap() };
    let host = std::ffi::CString::new(HOSTNAME).unwrap();
    unsafe { sys::esp_netif_set_hostname(sta, host.as_ptr()) };

    // esp_wifi_init với cấu hình mặc định; driver sống suốt chương trình
    let driver = WifiDriver::new(modem, sysloop, None).expect("esp_wifi_init");
    std::mem::forget(driver);
    unsafe {
        sys::esp!(sys::esp_wifi_set_storage(sys::wifi_storage_t_WIFI_STORAGE_RAM)).unwrap();
        sys::esp!(sys::esp_event_handler_register(sys::WIFI_EVENT, sys::ESP_EVENT_ANY_ID, Some(on_event), std::ptr::null_mut()))
            .unwrap();
        sys::esp!(sys::esp_event_handler_register(
            sys::IP_EVENT,
            sys::ip_event_t_IP_EVENT_STA_GOT_IP as i32,
            Some(on_event),
            std::ptr::null_mut()
        ))
        .unwrap();
    }
    let _ = TIMERS.set(Timers { retry: timer(sta_connect), fallback: timer(on_fallback_timer), ap_off: timer(on_ap_off_timer) });

    let mac = read_mac(sys::esp_mac_type_t_ESP_MAC_WIFI_SOFTAP);
    let (ssid, pass) = Nvs::open(NS, false)
        .map(|h| (h.get_str("ssid").unwrap_or_default(), h.get_str("pass").unwrap_or_default()))
        .unwrap_or_default();
    let magic = unsafe { std::ptr::read_volatile(&raw const BOOT_SETUP_MAGIC) };
    unsafe { std::ptr::write_volatile(&raw mut BOOT_SETUP_MAGIC, 0) };
    let setup = ssid.is_empty() || magic == SETUP_MAGIC;
    SETUP_MODE.store(setup, Ordering::SeqCst);
    if !setup {
        set_events(|e| e.0 = true);
    }
    {
        let mut st = ST.lock().unwrap();
        st.ap_ssid = format!("ZGW-{:02X}{:02X}", mac[4], mac[5]);
        st.state = if ssid.is_empty() { State::NotConfigured } else { State::Connecting };
        st.ssid = ssid.clone();
    }
    *PASS.lock().unwrap() = pass;

    unsafe {
        sys::esp!(sys::esp_wifi_set_mode(sys::wifi_mode_t_WIFI_MODE_STA)).unwrap();
        sys::esp!(sys::esp_wifi_start()).unwrap();
    }
    crate::util::spawn(c"wifi_roam", 4096, 3, roam_task);
    unsafe {
        sys::esp_coex_wifi_i154_enable();
        sys::esp!(sys::esp_wifi_set_ps(sys::wifi_ps_type_t_WIFI_PS_MIN_MODEM)).unwrap();
    }

    if ssid.is_empty() {
        info!(target: TAG, "Chưa cài WiFi nhà");
    } else {
        info!(target: TAG, "Kết nối WiFi nhà \"{ssid}\"");
    }
    if setup {
        info!(target: TAG, "Chế độ cài đặt: Zigbee tạm tắt tới khi vào được WiFi nhà");
        ap_start();
    } else {
        let _ = timers().fallback.after(SETUP_AFTER);
    }

    // mDNS: mở http://zgw.local trong mạng nhà
    unsafe {
        if sys::mdns_init() == sys::ESP_OK {
            sys::mdns_hostname_set(host.as_ptr());
            sys::mdns_instance_name_set(c"Zigbee Gateway".as_ptr());
            sys::mdns_service_add(std::ptr::null(), c"_http".as_ptr(), c"_tcp".as_ptr(), 80, std::ptr::null_mut(), 0);
        } else {
            warn!(target: TAG, "Khởi động mDNS lỗi");
        }
    }
}

pub fn status() -> Status {
    let connected = ST.lock().unwrap().state == State::Connected;
    let ap = if connected { ap_info() } else { None };
    let mut st = ST.lock().unwrap();
    if let Some(ap) = ap {
        st.rssi = ap.rssi;
        st.channel = ap.primary;
        st.bssid = ap.bssid;
    }
    st.clone()
}

pub enum SetErr {
    Invalid,
    Save,
}

/// Lưu WiFi nhà và kết nối ngay. Mật khẩu rỗng = mạng mở.
pub fn set_credentials(ssid: &str, pass: &str) -> Result<(), SetErr> {
    if ssid.is_empty() || ssid.len() > 32 || pass.len() > 64 {
        return Err(SetErr::Invalid);
    }
    save_credentials(Some(ssid), Some(pass)).map_err(|_| SetErr::Save)?;
    {
        let mut st = ST.lock().unwrap();
        st.ssid = ssid.to_string();
        st.state = State::Connecting;
        st.ip.clear();
        st.error.clear();
    }
    *PASS.lock().unwrap() = pass.to_string();
    FAILS.store(0, Ordering::SeqCst);
    info!(target: TAG, "Đổi sang WiFi \"{ssid}\"");
    notify();
    let t = timers();
    let _ = t.retry.cancel();
    let _ = t.ap_off.cancel();
    unsafe { sys::esp_wifi_disconnect() }; // sự kiện DISCONNECTED sẽ hẹn thử lại; kết nối ngay luôn
    sta_connect();
    Ok(())
}

/// Xoá WiFi nhà. Đang ở chế độ thường thì khởi động lại vào chế độ cài đặt.
pub fn forget() {
    let _ = save_credentials(None, None);
    {
        let mut st = ST.lock().unwrap();
        st.ssid.clear();
        st.ip.clear();
        st.error.clear();
        st.state = State::NotConfigured;
    }
    PASS.lock().unwrap().clear();
    let _ = timers().retry.cancel();
    unsafe { sys::esp_wifi_disconnect() };
    notify();
    if !in_setup_mode() {
        std::thread::sleep(Duration::from_millis(500)); // cho kịp in/gửi phản hồi
        reboot_to_setup();
    }
}

pub fn in_setup_mode() -> bool {
    SETUP_MODE.load(Ordering::SeqCst)
}

/// Chờ tới khi rời chế độ cài đặt (trả về ngay nếu đang ở chế độ thường), rồi chờ thêm tối đa 30 giây cho có IP.
pub fn wait_setup_done() {
    let g = EVENTS.1.wait_while(EVENTS.0.lock().unwrap(), |e| !e.0).unwrap();
    // Coordinator nghe Zigbee liên tục, chiếm sóng chung làm lỡ gói bắt tay WPA2 (lỗi 204), mạch bỏ điểm phát gần
    // để vào điểm xa. Chờ vào WiFi nhà xong rồi mới bật Zigbee; không vào được sau 30 giây thì vẫn bật.
    let (g, res) = EVENTS.1.wait_timeout_while(g, Duration::from_secs(30), |e| !e.1).unwrap();
    drop(g);
    if res.timed_out() {
        warn!(target: TAG, "Chưa vào được WiFi nhà sau 30 giây, vẫn bật Zigbee");
    }
}

fn roam_task() {
    loop {
        std::thread::sleep(ROAM_CHECK);
        let (state, ap_active, ssid) = {
            let st = ST.lock().unwrap();
            (st.state, st.ap_active, st.ssid.clone())
        };
        if state != State::Connected || ap_active {
            continue;
        }
        let Some(cur) = ap_info() else { continue };
        if cur.rssi >= ROAM_WEAK_DBM {
            continue;
        }
        let Some(list) = scan() else { continue }; // đã xếp theo sóng, mỗi tên mạng lấy điểm phát mạnh nhất
        if let Some(best) = list.iter().find(|a| a.ssid == ssid) {
            if best.bssid != cur.bssid && best.rssi as i16 >= cur.rssi as i16 + ROAM_GAIN_DB as i16 {
                warn!(
                    target: TAG,
                    "Chuyển điểm phát {} ({} dBm) -> {} (kênh {}, {} dBm)",
                    mac_str(&cur.bssid),
                    cur.rssi,
                    mac_str(&best.bssid),
                    best.channel,
                    best.rssi
                );
                *ROAM.lock().unwrap() = (best.bssid, ROAM_LOCK_TRIES);
                ST.lock().unwrap().roams += 1;
                unsafe { sys::esp_wifi_disconnect() }; // sự kiện mất kết nối sẽ nối lại, lần này khoá vào điểm mới
            }
        }
    }
}

/// Quét mạng (chặn ~2-3 giây). Đã bỏ trùng tên, xếp theo tín hiệu, tối đa 20 mạng. None = WiFi đang bận.
pub fn scan() -> Option<Vec<ScanItem>> {
    let connected = ST.lock().unwrap().state == State::Connected;
    // Đang cố kết nối thì dừng lại để quét (WiFi không cho quét khi đang kết nối)
    SCANNING.store(true, Ordering::SeqCst);
    if !connected {
        let _ = timers().retry.cancel();
        unsafe { sys::esp_wifi_disconnect() };
    }
    let sc = sys::wifi_scan_config_t::default();
    let err = unsafe { sys::esp_wifi_scan_start(&sc, true) };
    SCANNING.store(false, Ordering::SeqCst);
    let retry = || {
        let st = ST.lock().unwrap();
        if st.state != State::Connected && !st.ssid.is_empty() {
            let _ = timers().retry.after(Duration::from_secs(1));
        }
    };
    if err != sys::ESP_OK {
        warn!(target: TAG, "Quét WiFi lỗi: {}", crate::util::err_name(err));
        retry();
        return None;
    }
    let mut n: u16 = 0;
    unsafe { sys::esp_wifi_scan_get_ap_num(&mut n) };
    let mut all = vec![sys::wifi_ap_record_t::default(); n.max(1) as usize];
    unsafe { sys::esp_wifi_scan_get_ap_records(&mut n, all.as_mut_ptr()) };
    all.truncate(n as usize);
    all.sort_by(|a, b| b.rssi.cmp(&a.rssi));
    let mut out: Vec<ScanItem> = Vec::new();
    for a in &all {
        let ssid = cstr(unsafe { &*(&a.ssid[..] as *const [u8] as *const [std::ffi::c_char]) }).to_string();
        if ssid.is_empty() || out.iter().any(|o| o.ssid == ssid) {
            continue;
        }
        out.push(ScanItem {
            ssid,
            rssi: a.rssi,
            secure: a.authmode != sys::wifi_auth_mode_t_WIFI_AUTH_OPEN,
            bssid: a.bssid,
            channel: a.primary,
        });
        if out.len() >= 20 {
            break;
        }
    }
    retry();
    Some(out)
}

pub fn set_change_cb(cb: fn()) {
    let _ = CHANGE_CB.set(cb);
}
