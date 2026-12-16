//! Zigbee Gateway trên ESP32-C6, bản Rust.
//!
//! Giai đoạn 1 của plans/RUST_PORT_PLAN.md: khung chạy được trên mạch, in phiên bản,
//! phân vùng đang chạy và đọc NVS mà bản C đã ghi (chỉ đọc, không sửa gì).

mod app_desc;

use std::collections::BTreeMap;
use std::ffi::CStr;

use esp_idf_svc::sys;
use log::{error, info, warn};

const TAG: &str = "MAIN";

fn main() {
    sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let app = unsafe { &*sys::esp_app_get_description() };
    info!(
        target: TAG,
        "Zigbee Gateway (Rust) phiên bản {} (build {} {}), project {}",
        cstr(&app.version),
        cstr(&app.date),
        cstr(&app.time),
        cstr(&app.project_name)
    );

    let running = unsafe { sys::esp_ota_get_running_partition() };
    if !running.is_null() {
        info!(target: TAG, "Đang chạy từ phân vùng {}", cstr(unsafe { &(*running).label }));
    }

    match init_nvs() {
        Ok(()) => log_nvs(),
        Err(e) => error!(target: TAG, "Không mở được NVS ({e}), bỏ qua đọc cài đặt"),
    }

    info!(target: TAG, "Khung Rust chạy xong bước khởi động");
}

/// Mở NVS. Khác bản mẫu của esp-idf-svc: không bao giờ tự xoá NVS, vì trong đó có mạng Zigbee
/// và danh sách thiết bị. Lỗi thì báo và chạy tiếp.
fn init_nvs() -> Result<(), sys::EspError> {
    sys::esp!(unsafe { sys::nvs_flash_init() })
}

/// In số khoá theo từng namespace và mức dùng NVS. Chỉ in tên, không in giá trị (có mật khẩu).
fn log_nvs() {
    let mut stats = sys::nvs_stats_t::default();
    if unsafe { sys::nvs_get_stats(std::ptr::null(), &mut stats) } == sys::ESP_OK {
        info!(
            target: TAG,
            "NVS: dùng {}/{} ô, {} namespace",
            stats.used_entries, stats.total_entries, stats.namespace_count
        );
    }

    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut it: sys::nvs_iterator_t = std::ptr::null_mut();
    let part = c"nvs";
    let mut res = unsafe { sys::nvs_entry_find(part.as_ptr(), std::ptr::null(), sys::nvs_type_t_NVS_TYPE_ANY, &mut it) };
    while res == sys::ESP_OK {
        let mut info = sys::nvs_entry_info_t::default();
        unsafe { sys::nvs_entry_info(it, &mut info) };
        *counts.entry(cstr(&info.namespace_name).to_string()).or_default() += 1;
        res = unsafe { sys::nvs_entry_next(&mut it) };
    }
    unsafe { sys::nvs_release_iterator(it) };

    if counts.is_empty() {
        warn!(target: TAG, "NVS trống: chưa có cài đặt nào");
    }
    for (ns, n) in &counts {
        info!(target: TAG, "NVS namespace {ns}: {n} khoá");
    }
}

/// Đọc chuỗi C trong mảng cố định (tên phân vùng, phiên bản…).
fn cstr(buf: &[core::ffi::c_char]) -> &str {
    let bytes = unsafe { &*(buf as *const [core::ffi::c_char] as *const [u8]) };
    CStr::from_bytes_until_nul(bytes).ok().and_then(|s| s.to_str().ok()).unwrap_or("?")
}
