//! WiFi management (same as the C build):
//!  - WiFi and Zigbee share the radio. While Zigbee runs as Coordinator, the SoftAP can only send beacons and phones
//!    CANNOT join. Hence 2 modes:
//!  - Setup mode (no home WiFi yet, or home WiFi lost for more than 5 minutes): broadcast WiFi "ZGW-xxxx" (open network,
//!    192.168.4.1), Zigbee not started. Once home WiFi is joined, turn off the setup WiFi 2 minutes later and only then
//!    start Zigbee (see `wait_setup_done`).
//!  - Normal mode: home WiFi only, reconnect automatically on loss. If it cannot reconnect for 5 minutes, restart into
//!    setup mode (Zigbee cannot be stopped midway, so a restart is required).
//!  - Enable coexistence and MIN_MODEM power saving as recommended by Espressif.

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
pub const HOSTNAME: &str = "hgw";
/// Name used before the project was renamed; still answered over mDNS for clients that have it saved (wall panels).
const OLD_HOSTNAME: &std::ffi::CStr = c"zgw";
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
    /// Several attempts failed; keeps retrying in the background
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
    /// Access point currently connected (mesh WiFi has several APs with the same name)
    pub bssid: [u8; 6],
    pub channel: u8,
    /// Number of automatic switches to a stronger access point since boot
    pub roams: u16,
    /// When the network was joined (now_us), 0 = not yet
    pub connected_us: i64,
    pub error: String,
    /// Setup WiFi is being broadcast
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
static MDNS_UP: AtomicBool = AtomicBool::new(false);
static SETUP_MODE: AtomicBool = AtomicBool::new(false);
/// Access point currently locked onto and remaining attempts (> 0: locked)
static ROAM: Mutex<([u8; 6], i32)> = Mutex::new(([0; 6], 0));
static CHANGE_CB: OnceLock<fn()> = OnceLock::new();

/// Event flags: (setup mode finished, got IP)
static EVENTS: (Mutex<(bool, bool)>, Condvar) = (Mutex::new((false, false)), Condvar::new());

struct Timers {
    retry: EspTimer<'static>,
    fallback: EspTimer<'static>,
    ap_off: EspTimer<'static>,
}
// SAFETY: esp_timer_start/stop are safe to call from multiple tasks
unsafe impl Sync for Timers {}
static TIMERS: OnceLock<Timers> = OnceLock::new();

fn timers() -> &'static Timers {
    TIMERS.get().expect("wifi not started")
}

/// Survives a soft restart (esp_restart), lost on power loss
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
        wifi_err_reason_t_WIFI_REASON_AUTH_FAIL | wifi_err_reason_t_WIFI_REASON_MIC_FAILURE => "Wrong WiFi password",
        wifi_err_reason_t_WIFI_REASON_4WAY_HANDSHAKE_TIMEOUT | wifi_err_reason_t_WIFI_REASON_HANDSHAKE_TIMEOUT => {
            "Router did not confirm the password (wrong password or router busy)"
        }
        wifi_err_reason_t_WIFI_REASON_NO_AP_FOUND
        | wifi_err_reason_t_WIFI_REASON_NO_AP_FOUND_W_COMPATIBLE_SECURITY
        | wifi_err_reason_t_WIFI_REASON_NO_AP_FOUND_IN_AUTHMODE_THRESHOLD
        | wifi_err_reason_t_WIFI_REASON_NO_AP_FOUND_IN_RSSI_THRESHOLD => {
            "Network not found (the gateway only supports 2.4 GHz WiFi)"
        }
        wifi_err_reason_t_WIFI_REASON_ASSOC_FAIL | wifi_err_reason_t_WIFI_REASON_CONNECTION_FAIL => "Router refused the connection",
        wifi_err_reason_t_WIFI_REASON_BEACON_TIMEOUT => "Lost the router's signal",
        _ => "Connection lost",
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

// ---------- Setup WiFi (AP) ----------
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
    info!(target: TAG, "Setup WiFi \"{ap_ssid}\" on (open http://{AP_IP} in a browser)");
    notify();
}

fn ap_stop() {
    if !ST.lock().unwrap().ap_active {
        return;
    }
    captive_dns::stop();
    unsafe { sys::esp!(sys::esp_wifi_set_mode(sys::wifi_mode_t_WIFI_MODE_STA)).unwrap() };
    ST.lock().unwrap().ap_active = false;
    info!(target: TAG, "Setup WiFi off");
    notify();
}

pub fn reboot_to_setup() -> ! {
    unsafe {
        std::ptr::write_volatile(&raw mut BOOT_SETUP_MAGIC, SETUP_MAGIC);
        sys::esp_restart()
    }
}

/// Joined home WiFi 2 minutes ago: turn off the setup WiFi and leave setup mode so Zigbee can start
fn on_ap_off_timer() {
    if ST.lock().unwrap().state == State::Connected {
        ap_stop();
        if SETUP_MODE.swap(false, Ordering::SeqCst) {
            info!(target: TAG, "Setup mode finished");
            set_events(|e| e.0 = true);
        }
    }
}

fn on_fallback_timer() {
    if !SETUP_MODE.load(Ordering::SeqCst) && ST.lock().unwrap().state != State::Connected {
        warn!(target: TAG, "Could not join home WiFi for 5 minutes, restarting into setup mode");
        reboot_to_setup();
    }
}

// ---------- Home WiFi connection (STA) ----------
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
                return; // network was forgotten
            }
            let fails = FAILS.fetch_add(1, Ordering::SeqCst) + 1;
            let was = st.state == State::Connected;
            st.ip.clear();
            st.error = reason_str(d.reason as u32).to_string();
            st.state = if fails >= FAILS_BEFORE_FAILED { State::Failed } else { State::Connecting };
            (was, st.ssid.clone(), st.error.clone())
        };
        let fails = FAILS.load(Ordering::SeqCst);
        warn!(target: TAG, "Disconnected from \"{ssid}\" (reason {}: {err}), attempt {fails}", d.reason);
        if was_connected {
            // Just dropped: if not back within 5 minutes, go to setup mode
            let _ = t.fallback.cancel();
            let _ = t.fallback.after(SETUP_AFTER);
            let _ = t.ap_off.cancel();
        }
        // Retry: fast at first, then back off so phones connected to the setup WiFi are not disturbed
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
        info!(target: TAG, "Joined WiFi \"{ssid}\", IP {ip}, open http://{HOSTNAME}.local");
        if let Some(ap) = &ap {
            info!(target: TAG, "Access point {}, channel {}, signal {} dBm", mac_str(&ap.bssid), ap.primary, ap.rssi);
        }
        if MDNS_UP.load(Ordering::SeqCst) {
            crate::sched::after(0, announce_old_name); // waits for the mDNS task, so not in the event task
        }
        ROAM.lock().unwrap().1 = 0; // joined: on the next disconnect any access point may be chosen again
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

    // esp_wifi_init with the default config; the driver lives for the whole program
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
    crate::util::spawn(c"wifi_roam", 3072, 3, roam_task);
    unsafe {
        #[cfg(esp_idf_zb_enabled)]
        sys::esp_coex_wifi_i154_enable();
        sys::esp!(sys::esp_wifi_set_ps(sys::wifi_ps_type_t_WIFI_PS_MIN_MODEM)).unwrap();
    }

    if ssid.is_empty() {
        info!(target: TAG, "Home WiFi not configured");
    } else {
        info!(target: TAG, "Connecting to home WiFi \"{ssid}\"");
    }
    if setup {
        info!(target: TAG, "Setup mode{}", if cfg!(esp_idf_zb_enabled) { ": Zigbee paused until home WiFi is joined" } else { "" });
        ap_start();
    } else {
        let _ = timers().fallback.after(SETUP_AFTER);
    }

    // mDNS: open http://hgw.local on the home network
    unsafe {
        if sys::mdns_init() == sys::ESP_OK {
            sys::mdns_hostname_set(host.as_ptr());
            sys::mdns_instance_name_set(c"Home Gateway".as_ptr());
            sys::mdns_service_add(std::ptr::null(), c"_http".as_ptr(), c"_tcp".as_ptr(), 80, std::ptr::null_mut(), 0);
            MDNS_UP.store(true, Ordering::SeqCst);
            announce_old_name(); // the address may have come before mDNS was up
        } else {
            warn!(target: TAG, "Failed to start mDNS");
        }
    }
}

/// Keep http://zgw.local pointing at the current home WiFi address.
fn announce_old_name() {
    let Ok(ip) = ST.lock().unwrap().ip.parse::<std::net::Ipv4Addr>() else { return };
    let mut a = sys::mdns_ip_addr_t::default(); // address type 0 = IPv4
    a.addr.u_addr.ip4.addr = u32::from(ip).to_be();
    let e = unsafe {
        if sys::mdns_hostname_exists(OLD_HOSTNAME.as_ptr()) {
            sys::mdns_delegate_hostname_set_address(OLD_HOSTNAME.as_ptr(), &a)
        } else {
            sys::mdns_delegate_hostname_add(OLD_HOSTNAME.as_ptr(), &a)
        }
    };
    if e != sys::ESP_OK {
        warn!(target: TAG, "Could not announce the old name: {}", crate::util::err_name(e));
    }
}

/// (connected to the home WiFi, setup WiFi broadcasting). Cheap enough for the status LED to call often.
pub fn link() -> (bool, bool) {
    let st = ST.lock().unwrap();
    (st.state == State::Connected, st.ap_active)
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

/// Save home WiFi and connect right away. Empty password = open network.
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
    info!(target: TAG, "Switching to WiFi \"{ssid}\"");
    notify();
    let t = timers();
    let _ = t.retry.cancel();
    let _ = t.ap_off.cancel();
    unsafe { sys::esp_wifi_disconnect() }; // the DISCONNECTED event schedules a retry; connect right away as well
    sta_connect();
    Ok(())
}

/// Forget home WiFi. In normal mode, restart into setup mode.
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
        std::thread::sleep(Duration::from_millis(500)); // leave time to print/send the response
        reboot_to_setup();
    }
}

pub fn in_setup_mode() -> bool {
    SETUP_MODE.load(Ordering::SeqCst)
}

/// Wait until setup mode is left (returns immediately in normal mode), then wait up to 30 more seconds for an IP.
pub fn wait_setup_done() {
    let g = EVENTS.1.wait_while(EVENTS.0.lock().unwrap(), |e| !e.0).unwrap();
    // The Coordinator listens to Zigbee continuously, hogging the shared radio and missing WPA2 handshake packets
    // (error 204), so the board skips the nearby AP for a distant one. Join home WiFi first, then start Zigbee;
    // if it cannot join within 30 seconds, start anyway.
    let (g, res) = EVENTS.1.wait_timeout_while(g, Duration::from_secs(30), |e| !e.1).unwrap();
    drop(g);
    if res.timed_out() {
        warn!(target: TAG, "Home WiFi not joined after 30 seconds, starting Zigbee anyway");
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
        let Some(list) = scan() else { continue }; // sorted by signal, strongest AP per network name
        if let Some(best) = list.iter().find(|a| a.ssid == ssid) {
            if best.bssid != cur.bssid && best.rssi as i16 >= cur.rssi as i16 + ROAM_GAIN_DB as i16 {
                warn!(
                    target: TAG,
                    "Switching access point {} ({} dBm) -> {} (channel {}, {} dBm)",
                    mac_str(&cur.bssid),
                    cur.rssi,
                    mac_str(&best.bssid),
                    best.channel,
                    best.rssi
                );
                *ROAM.lock().unwrap() = (best.bssid, ROAM_LOCK_TRIES);
                ST.lock().unwrap().roams += 1;
                unsafe { sys::esp_wifi_disconnect() }; // the disconnect event reconnects, this time locked onto the new AP
            }
        }
    }
}

/// (WiFi channel, RSSI) of every network heard, hidden ones included (blocks ~2-3 seconds). None = WiFi busy.
pub fn scan_channels() -> Option<Vec<(u8, i8)>> {
    Some(scan_records()?.iter().map(|a| (a.primary, a.rssi)).collect())
}

/// Scan networks (blocks ~2-3 seconds). Deduplicated by name, sorted by signal, at most 20 networks. None = WiFi busy.
pub fn scan() -> Option<Vec<ScanItem>> {
    let all = scan_records()?;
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
    Some(out)
}

/// Raw scan results, strongest first.
fn scan_records() -> Option<Vec<sys::wifi_ap_record_t>> {
    let connected = ST.lock().unwrap().state == State::Connected;
    // Stop any connection attempt to scan (WiFi does not allow scanning while connecting)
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
        warn!(target: TAG, "WiFi scan failed: {}", crate::util::err_name(err));
        retry();
        return None;
    }
    let mut n: u16 = 0;
    unsafe { sys::esp_wifi_scan_get_ap_num(&mut n) };
    let mut all = vec![sys::wifi_ap_record_t::default(); n.max(1) as usize];
    unsafe { sys::esp_wifi_scan_get_ap_records(&mut n, all.as_mut_ptr()) };
    all.truncate(n as usize);
    all.sort_by(|a, b| b.rssi.cmp(&a.rssi));
    retry();
    Some(all)
}

pub fn set_change_cb(cb: fn()) {
    let _ = CHANGE_CB.set(cb);
}
