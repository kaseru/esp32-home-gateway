//! Zigbee Gateway trên ESP32-C6, bản Rust. Thứ tự khởi động giống bản C (firmware/main/main.c).
//!
//! Logic thuần (giải mã ZCL, định dạng lưu NVS, số đo…) nằm ở crate `zgw-core`, test trên máy tính.
//! Ở đây là phần gọi ESP-IDF và thư viện Zigbee C.

mod app_desc;
mod auth;
mod captive_dns;
mod console;
mod devices;
mod httpd;
mod hw_mon;
mod nvs;
mod ota;
mod sched;
mod util;
mod web;
mod wifi;
mod zigbee;

use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::sys;
use log::{info, warn};

use util::cstr;

const TAG: &str = "MAIN";

fn init_nvs() {
    let mut err = unsafe { sys::nvs_flash_init() };
    if err == sys::ESP_ERR_NVS_NO_FREE_PAGES || err == sys::ESP_ERR_NVS_NEW_VERSION_FOUND {
        warn!(target: TAG, "NVS hỏng hoặc khác phiên bản, xóa và khởi tạo lại");
        sys::esp!(unsafe { sys::nvs_flash_erase() }).unwrap();
        err = unsafe { sys::nvs_flash_init() };
    }
    sys::esp!(err).unwrap();
}

fn main() {
    sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let app = unsafe { &*sys::esp_app_get_description() };
    info!(
        target: TAG,
        "Zigbee Gateway phiên bản {} (build {} {}, bản Rust)",
        cstr(&app.version),
        cstr(&app.date),
        cstr(&app.time)
    );

    let p = Peripherals::take().expect("peripherals");
    sched::start();
    ota::boot_check();
    init_nvs();
    auth::init();
    devices::init();
    hw_mon::start();
    wifi::start(p.modem);
    web::start();
    console::start();

    // Zigbee chạy thì điện thoại không vào được WiFi cài đặt, nên chờ cài WiFi xong mới bật
    wifi::wait_setup_done();
    zigbee::start();
}
