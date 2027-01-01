//! Settings kept in flash (NVS namespace "dev"): home WiFi, setup page password, pin setup text, gateway key, relay states.

use std::sync::Mutex;

use esp_idf_svc::nvs::{EspDefaultNvsPartition, EspNvs, NvsDefault};
use log::warn;
use zgw_core::devcfg;
use zgw_core::fan::FanMode;
use zgw_core::wdev::KEY_LEN;

/// Longest pin setup text, in bytes (NVS strings: 4000)
pub const CFG_MAX: usize = 2047;
/// Password of the setup page until it is changed there
pub const DEFAULT_LOGIN: &str = "admin";

pub struct Store(Mutex<EspNvs<NvsDefault>>);

impl Store {
    pub fn new(part: EspDefaultNvsPartition) -> Self {
        Self(Mutex::new(EspNvs::new(part, "dev", true).expect("NVS namespace")))
    }

    fn get_str(&self, k: &str) -> Option<String> {
        let mut buf = vec![0u8; CFG_MAX + 1];
        self.0.lock().unwrap().get_str(k, &mut buf).ok().flatten().map(str::to_string)
    }

    fn put_str(&self, k: &str, v: &str) {
        if let Err(e) = self.0.lock().unwrap().set_str(k, v) {
            warn!(target: "STORE", "Could not save {k}: {e}");
        }
    }

    pub fn wifi(&self) -> Option<(String, String)> {
        let ssid = self.get_str("ssid").filter(|s| !s.is_empty())?;
        Some((ssid, self.get_str("pass").unwrap_or_default()))
    }

    pub fn set_wifi(&self, ssid: &str, pass: &str) {
        self.put_str("ssid", ssid);
        self.put_str("pass", pass);
    }

    /// Password of the setup page on the home WiFi
    pub fn login(&self) -> String {
        self.get_str("login").filter(|s| !s.is_empty()).unwrap_or_else(|| DEFAULT_LOGIN.to_string())
    }

    pub fn set_login(&self, p: &str) {
        self.put_str("login", p);
    }

    pub fn cfg_text(&self) -> String {
        self.get_str("cfg").unwrap_or_else(|| devcfg::DEFAULT.to_string())
    }

    pub fn set_cfg_text(&self, t: &str) {
        self.put_str("cfg", t);
    }

    pub fn key(&self) -> Option<[u8; KEY_LEN]> {
        let mut buf = [0u8; KEY_LEN];
        let n = self.0.lock().unwrap();
        n.get_blob("key", &mut buf).ok().flatten().and_then(|b| b.try_into().ok())
    }

    pub fn set_key(&self, k: Option<&[u8; KEY_LEN]>) {
        let n = self.0.lock().unwrap();
        let r = match k {
            Some(k) => n.set_blob("key", k).map(|_| ()),
            None => n.remove("key").map(|_| ()),
        };
        if let Err(e) = r {
            warn!(target: "STORE", "Could not save the gateway key: {e}");
        }
    }

    /// Relay state before the restart (None = never set)
    pub fn relay(&self, ep: u8) -> Option<bool> {
        self.0.lock().unwrap().get_u8(&format!("r{ep}")).ok().flatten().map(|v| v != 0)
    }

    pub fn set_relay(&self, ep: u8, on: bool) {
        let _ = self.0.lock().unwrap().set_u8(&format!("r{ep}"), on as u8);
    }

    /// Fan mode before the restart (None = never set)
    pub fn fan(&self, ep: u8) -> Option<FanMode> {
        self.0.lock().unwrap().get_u8(&format!("f{ep}")).ok().flatten().and_then(FanMode::from_code)
    }

    pub fn set_fan(&self, ep: u8, m: FanMode) {
        let _ = self.0.lock().unwrap().set_u8(&format!("f{ep}"), m.code());
    }

    /// Gas sensor in clean air (zgw_core::gas), None = not learned yet
    pub fn gas_clean(&self) -> Option<f32> {
        self.0.lock().unwrap().get_u32("gasclean").ok().flatten().map(f32::from_bits)
    }

    pub fn set_gas_clean(&self, v: Option<f32>) {
        let n = self.0.lock().unwrap();
        let _ = match v {
            Some(v) => n.set_u32("gasclean", v.to_bits()),
            None => n.remove("gasclean").map(|_| ()),
        };
    }

    /// "Start in setup mode" flag, cleared when read
    pub fn take_setup_flag(&self) -> bool {
        let n = self.0.lock().unwrap();
        let set = n.get_u8("setup").ok().flatten() == Some(1);
        if set {
            let _ = n.remove("setup");
        }
        set
    }

    pub fn set_setup_flag(&self) {
        let _ = self.0.lock().unwrap().set_u8("setup", 1);
    }
}
