//! Wi-Fi device for the Zigbee gateway: relays and inputs on any ESP32 (C3, C6, S3), paired on the gateway web.
//!
//! - Which GPIO does what is text set on the board's setup page (zgw_core::devcfg), so one firmware fits every board.
//! - Talks to the gateway over UDP as in docs/WIFI_DEVICE_PROTOCOL.md; message and auth logic is zgw_core::wdev.
//! - Setup mode (own WiFi "zgw-dev-XXXX", page at http://192.168.4.1): when no home WiFi is saved, or after holding a
//!   button for 5 s. The same page is on the board's own address in the home WiFi, behind its own password
//!   ("admin" until it is changed there). Holding the button for 10 s forgets the gateway (the board asks to join again).

mod dht;
mod dust;
mod fan;
mod gas;
mod hw;
mod io;
mod ir;
mod net;
mod pms;
mod setup;
mod store;

use std::sync::Arc;
use std::time::Duration;

use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use esp_idf_svc::sys;
use esp_idf_svc::wifi::{AuthMethod, ClientConfiguration, Configuration, EspWifi};
use log::{info, warn};
use zgw_core::devcfg;

use store::Store;

const TAG: &str = "DEV";
pub const FW_VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn now_ms() -> u64 {
    (unsafe { sys::esp_timer_get_time() } / 1000) as u64
}

pub fn sta_mac() -> [u8; 6] {
    let mut m = [0u8; 6];
    unsafe { sys::esp_read_mac(m.as_mut_ptr(), sys::esp_mac_type_t_ESP_MAC_WIFI_STA) };
    m
}

/// "ESP32C3" etc.
pub fn chip() -> String {
    let t = unsafe { std::ffi::CStr::from_ptr(sys::CONFIG_IDF_TARGET.as_ptr() as *const _) };
    t.to_string_lossy().to_uppercase()
}

/// BOOT button of the chip: always watched for the 5 s / 10 s holds, even when the setup does not use it
pub fn boot_pin() -> u8 {
    if chip() == "ESP32S3" {
        0
    } else {
        9
    }
}

/// Lower the C3's WiFi power to 8.5 dBm; call after WiFi has started. At full power the small antenna on C3 Mini boards
/// distorts the signal, and phones and routers often cannot see the board.
pub fn limit_tx_power() {
    if chip() == "ESP32C3" {
        let e = unsafe { sys::esp_wifi_set_max_tx_power(34) }; // unit: 0.25 dBm
        if e != sys::ESP_OK {
            warn!(target: TAG, "Setting the WiFi power failed: {e}");
        }
    }
}

pub fn restart_soon(ms: u64) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(ms));
        unsafe { sys::esp_restart() };
    });
}

fn main() {
    sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let part = EspDefaultNvsPartition::take().expect("NVS");
    let st = Arc::new(Store::new(part.clone()));
    let text = st.cfg_text();
    let cfg = devcfg::parse(&text).unwrap_or_else(|e| {
        warn!(target: TAG, "Saved pin setup is invalid ({e}), using the default");
        devcfg::parse(devcfg::DEFAULT).unwrap()
    });
    info!(target: TAG, "Wi-Fi device {} {FW_VERSION}, MAC {}, {} endpoints", chip(), zgw_core::wdev::mac_str(&sta_mac()), cfg.eps.len());

    let p = Peripherals::take().expect("peripherals");
    let sysloop = EspSystemEventLoop::take().expect("event loop");
    let creds = st.wifi();
    if creds.is_none() || st.take_setup_flag() {
        setup::run(p.modem, sysloop, part, st, creds.is_some());
    }
    let (ssid, pass) = creds.unwrap();

    let mut wifi = EspWifi::new(p.modem, sysloop, Some(part)).expect("WiFi");
    let client = ClientConfiguration {
        ssid: ssid.as_str().try_into().unwrap_or_default(),
        password: pass.as_str().try_into().unwrap_or_default(),
        auth_method: if pass.is_empty() { AuthMethod::None } else { AuthMethod::WPA2Personal },
        ..Default::default()
    };
    wifi.set_configuration(&Configuration::Client(client)).expect("WiFi config");
    wifi.start().expect("WiFi start");
    limit_tx_power();
    // Light power save: the radio sleeps between router beacons (about 0.1 s), which keeps the chip much cooler
    unsafe { sys::esp_wifi_set_ps(sys::wifi_ps_type_t_WIFI_PS_MIN_MODEM) };
    let _ = wifi.connect();
    info!(target: TAG, "Connecting to WiFi “{ssid}”");
    let _web = setup::serve(st.clone(), Vec::new(), true);

    let mut ios = io::Ios::new(&cfg, &st);
    let mut link = net::Net::new(&cfg, ios.ep_infos(), &st);
    let mut next_wifi_check = now_ms() + 10_000;
    let mut next_live = 0;
    loop {
        let now = now_ms();
        let up = wifi.is_connected().unwrap_or(false)
            && wifi.sta_netif().get_ip_info().is_ok_and(|i| !i.ip.is_unspecified());
        if now >= next_wifi_check {
            next_wifi_check = now + 10_000;
            if !wifi.is_connected().unwrap_or(false) {
                warn!(target: TAG, "WiFi not connected, trying again");
                let _ = wifi.connect();
            }
        }
        // Local inputs: buttons, contacts
        for ev in ios.poll(now, &st) {
            match ev {
                io::Event::Changed(ep) => link.changed(ep),
                io::Event::Endpoints => link.set_eps(ios.ep_infos()),
                io::Event::Setup => {
                    info!(target: TAG, "Button held 5 s: restarting into setup mode");
                    st.set_setup_flag();
                    restart_soon(200);
                }
                io::Event::Forget => {
                    info!(target: TAG, "Button held 10 s: forgetting the gateway");
                    st.set_key(None);
                    restart_soon(200);
                }
            }
        }
        if now >= next_live {
            next_live = now + 1_000;
            setup::set_live(ios.live());
        }
        if up {
            link.step(now, &mut ios, &st);
        } else {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}
