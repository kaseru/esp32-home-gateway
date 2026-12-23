//! Home Gateway on ESP32 chips. Zigbee needs a chip with that radio (C6, C5); the others handle Wi-Fi devices only.
//!
//! Pure logic (ZCL decoding, NVS storage format, measurements…) lives in the `zgw-core` crate, tested on the host.
//! This crate is the part that calls ESP-IDF and the Zigbee C library.

#![cfg_attr(not(esp_idf_zb_enabled), allow(dead_code))] // Zigbee code that never runs on chips without the radio

mod api;
mod app_desc;
mod auth;
mod captive_dns;
mod chan;
mod console;
mod devices;
mod httpd;
mod hw_mon;
mod led;
mod nvs;
mod ota;
mod sched;
mod util;
mod web;
mod wdev;
mod wifi;
#[cfg(esp_idf_zb_enabled)]
mod zigbee;
#[cfg(not(esp_idf_zb_enabled))]
#[path = "zigbee_none.rs"]
mod zigbee;
mod zigbee_types;

use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::sys;
use log::{info, warn};

use util::cstr;

const TAG: &str = "MAIN";

fn init_nvs() {
    let mut err = unsafe { sys::nvs_flash_init() };
    if err == sys::ESP_ERR_NVS_NO_FREE_PAGES || err == sys::ESP_ERR_NVS_NEW_VERSION_FOUND {
        warn!(target: TAG, "NVS corrupted or version mismatch, erasing and reinitializing");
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
        "Home Gateway version {} (build {} {}, Rust build)",
        cstr(&app.version),
        cstr(&app.date),
        cstr(&app.time)
    );

    let p = Peripherals::take().expect("peripherals");
    sched::start();
    ota::boot_check();
    init_nvs();
    led::start(); // boot blinks: shows the board has power and the firmware runs
    auth::init();
    devices::init();
    hw_mon::start();
    wifi::start(p.modem);
    web::start();
    wdev::start(); // after the web server: its events go to the web
    console::start();

    if cfg!(not(esp_idf_zb_enabled)) {
        info!(target: TAG, "This chip has no Zigbee radio: Wi-Fi devices only");
        return;
    }
    // While Zigbee runs, phones cannot join the setup WiFi, so start it only after WiFi setup is done
    wifi::wait_setup_done();
    zigbee::start();
    chan::start();
}
