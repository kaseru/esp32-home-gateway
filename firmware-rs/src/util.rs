//! Common utilities: time, C strings, chip info, timers.

use std::ffi::{c_char, CStr};

use esp_idf_svc::sys;
use esp_idf_svc::timer::{EspTaskTimerService, EspTimer};

/// Microseconds since boot (esp_timer).
pub fn now_us() -> i64 {
    unsafe { sys::esp_timer_get_time() }
}

/// Seconds elapsed since timestamp `us` (per now_us).
pub fn ago_s(us: i64) -> i64 {
    (now_us() - us) / 1_000_000
}

/// Read a C string from a fixed-size array (partition name, version…).
pub fn cstr(buf: &[c_char]) -> &str {
    // SAFETY: c_char and u8 have the same size
    let bytes = unsafe { &*(buf as *const [c_char] as *const [u8]) };
    CStr::from_bytes_until_nul(bytes).ok().and_then(|s| s.to_str().ok()).unwrap_or("")
}

/// Read a C string from a pointer (NULL → empty).
pub fn cstr_ptr<'a>(p: *const c_char) -> &'a str {
    if p.is_null() {
        return "";
    }
    // SAFETY: pointer to a NUL-terminated string returned by ESP-IDF, valid for the whole program
    unsafe { CStr::from_ptr(p) }.to_str().unwrap_or("")
}

/// ESP-IDF error name, e.g. "ESP_ERR_TIMEOUT".
pub fn err_name(e: sys::esp_err_t) -> &'static str {
    cstr_ptr(unsafe { sys::esp_err_to_name(e) })
}

pub fn mac_str(m: &[u8; 6]) -> String {
    format!("{:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}", m[0], m[1], m[2], m[3], m[4], m[5])
}

pub fn read_mac(kind: sys::esp_mac_type_t) -> [u8; 6] {
    let mut mac = [0u8; 6];
    unsafe { sys::esp_read_mac(mac.as_mut_ptr(), kind) };
    mac
}

#[repr(C)]
struct ChipInfo {
    model: u32,
    features: u32,
    revision: u16,
    cores: u8,
}

extern "C" {
    // esp_chip_info.h is not in the esp-idf-sys bindings
    fn esp_chip_info(out: *mut ChipInfo);
}

const CHIP: &str = if cfg!(esp32) {
    "ESP32"
} else if cfg!(esp32s2) {
    "ESP32-S2"
} else if cfg!(esp32s3) {
    "ESP32-S3"
} else if cfg!(esp32c3) {
    "ESP32-C3"
} else if cfg!(esp32c5) {
    "ESP32-C5"
} else if cfg!(esp32c6) {
    "ESP32-C6"
} else {
    "ESP32-?"
};

/// Chip revision in the form "ESP32-C6 rev v0.2".
pub fn chip_desc() -> String {
    let mut c = ChipInfo { model: 0, features: 0, revision: 0, cores: 0 };
    unsafe { esp_chip_info(&mut c) };
    format!("{CHIP} rev v{}.{}", c.revision / 100, c.revision % 100)
}

pub fn reset_reason() -> (u32, &'static str) {
    let r = unsafe { sys::esp_reset_reason() } as u32;
    (r, zgw_core::reset_reason_str(r))
}

/// Shared timer service (callbacks run in the esp_timer task).
pub fn timer_service() -> &'static EspTaskTimerService {
    use std::sync::OnceLock;
    static SVC: OnceLock<EspTaskTimerService> = OnceLock::new();
    SVC.get_or_init(|| EspTaskTimerService::new().expect("timer service"))
}

/// Create a one-shot timer (not started). Call `.after(..)` to schedule, `.cancel()` to cancel.
pub fn timer(f: impl FnMut() + Send + 'static) -> EspTimer<'static> {
    timer_service().timer(f).expect("create timer")
}

/// Restart after `ms` milliseconds (leaving time to send the web response).
pub fn restart_after(ms: u64) {
    crate::sched::after(ms, || {
        crate::devices::save_last();
        unsafe { sys::esp_restart() }
    });
}

/// Create a FreeRTOS thread with a name, stack size and priority.
pub fn spawn(name: &'static CStr, stack: usize, prio: u8, f: impl FnOnce() + Send + 'static) {
    use esp_idf_svc::hal::task::thread::ThreadSpawnConfiguration;
    ThreadSpawnConfiguration { name: Some(name), stack_size: stack, priority: prio, ..Default::default() }
        .set()
        .expect("configure thread");
    std::thread::Builder::new().stack_size(stack).spawn(f).expect("spawn thread");
    ThreadSpawnConfiguration::default().set().expect("configure thread");
}

/// Info about the running firmware (read from esp_app_desc).
pub struct AppInfo {
    pub version: &'static str,
    pub project: &'static str,
    pub date: &'static str,
    pub time: &'static str,
}

pub fn app_info() -> AppInfo {
    let a: &'static sys::esp_app_desc_t = unsafe { &*sys::esp_app_get_description() };
    AppInfo { version: cstr(&a.version), project: cstr(&a.project_name), date: cstr(&a.date), time: cstr(&a.time) }
}

pub fn idf_version() -> &'static str {
    cstr_ptr(unsafe { sys::esp_get_idf_version() })
}

/// SHA256 of the ELF file, truncated to CONFIG_APP_RETRIEVE_LEN_ELF_SHA (default 9 characters) like the C build.
pub fn elf_sha() -> String {
    let mut sha = [0u8; 17];
    unsafe { sys::esp_app_get_elf_sha256(sha.as_mut_ptr() as *mut _, sha.len()) };
    let end = sha.iter().position(|&c| c == 0).unwrap_or(16);
    String::from_utf8_lossy(&sha[..end]).into_owned()
}

pub fn flash_size() -> u32 {
    let mut flash = 0u32;
    unsafe { sys::esp_flash_get_size(std::ptr::null_mut(), &mut flash) };
    flash
}

/// RAM: free, lowest free ever, total, largest contiguous block (bytes).
pub struct Heap {
    pub free: u32,
    pub min: u32,
    pub total: usize,
    pub largest: usize,
}

pub fn heap() -> Heap {
    unsafe {
        Heap {
            free: sys::esp_get_free_heap_size(),
            min: sys::esp_get_minimum_free_heap_size(),
            total: sys::heap_caps_get_total_size(sys::MALLOC_CAP_DEFAULT),
            largest: sys::heap_caps_get_largest_free_block(sys::MALLOC_CAP_DEFAULT),
        }
    }
}
