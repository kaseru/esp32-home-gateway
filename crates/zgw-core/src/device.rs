//! Zigbee devices in the gateway's list: info stored in flash, in-RAM state, measurements.

use crate::ias::{self, CL_IAS_ZONE};
use crate::remote::{self, Press};
use crate::zcl;

pub const DEV_MAX: usize = 40; // number of devices remembered
pub const LINK_MAX: usize = 200; // number of links in the signal map
pub const EP_MAX: usize = 4; // endpoints remembered per device (a 3-gang switch uses 3)
pub const EP_CL_MAX: usize = 12; // clusters remembered per endpoint (inputs first, then outputs)
pub const NAME_MAX: usize = 31; // bytes, excluding the terminator
pub const NO_ADDR: u16 = 0xFFFF;

pub const CL_BASIC: u16 = 0x0000;
pub const CL_POWER: u16 = 0x0001;
/// Device temperature configuration: the device's own temperature (attribute 0x0000, °C), on some plugs and switches
pub const CL_DEV_TEMP: u16 = 0x0002;
pub const CL_ONOFF: u16 = 0x0006;
pub const CL_TEMP: u16 = 0x0402;
pub const CL_HUMIDITY: u16 = 0x0405;
pub const CL_METER: u16 = 0x0702;
pub const CL_ELEC: u16 = 0x0B04;
/// Window covering: roller shutters, curtains, blinds
pub const CL_COVER: u16 = 0x0102;
/// CurrentPositionLiftPercentage: 0 = fully open, 100 = fully closed (ZCL)
pub const ATTR_COVER_LIFT: u16 = 0x0008;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DevType {
    #[default]
    Unknown = 0,
    /// Mains powered, relays traffic for other devices
    Router = 1,
    /// Usually battery powered, talks only through its parent router
    EndDevice = 2,
}

impl DevType {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Router,
            2 => Self::EndDevice,
            _ => Self::Unknown,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Router => "router",
            Self::EndDevice => "end_device",
            Self::Unknown => "unknown",
        }
    }
}

/// A device endpoint and its clusters (queried with Active_EP_req + Simple_Desc_req).
/// Same layout as the C version so stored data can be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Ep {
    pub ep: u8,
    /// Number of input (server) clusters in `cl`, stored first
    pub n_in: u8,
    /// Number of output (client) clusters in `cl`, stored after
    pub n_out: u8,
    pub cl: [u16; EP_CL_MAX],
}

impl Ep {
    pub fn new(ep: u8) -> Self {
        Self { ep, ..Default::default() }
    }

    /// Whether the endpoint has this input (server) cluster.
    pub fn has_in(&self, cluster: u16) -> bool {
        self.inputs().contains(&cluster)
    }

    /// A real on/off switch. Tuya shutter switches (TS130F) also list On/Off next to Window covering, but there it
    /// does nothing useful and never answers reads.
    pub fn is_switch(&self) -> bool {
        self.has_in(CL_ONOFF) && !self.has_in(CL_COVER)
    }

    pub fn inputs(&self) -> &[u16] {
        &self.cl[..(self.n_in as usize).min(EP_CL_MAX)]
    }

    pub fn outputs(&self) -> &[u16] {
        let a = (self.n_in as usize).min(EP_CL_MAX);
        let b = (a + self.n_out as usize).min(EP_CL_MAX);
        &self.cl[a..b]
    }

    /// Store the cluster list from a Simple Descriptor. Truncates if there is not enough room, but important clusters
    /// (On/Off, metering) beyond the stored part are kept, replacing the end of the input clusters.
    pub fn set_clusters(&mut self, inputs: &[u16], outputs: &[u16]) {
        let n_in = inputs.len().min(EP_CL_MAX);
        let n_out = outputs.len().min(EP_CL_MAX - n_in);
        self.cl = [0; EP_CL_MAX];
        self.n_in = n_in as u8;
        self.n_out = n_out as u8;
        self.cl[..n_in].copy_from_slice(&inputs[..n_in]);
        self.cl[n_in..n_in + n_out].copy_from_slice(&outputs[..n_out]);
        let mut last = n_in;
        for &c in &inputs[n_in..] {
            if last == 0 {
                break;
            }
            if matches!(c, CL_ONOFF | CL_ELEC | CL_METER | CL_DEV_TEMP) && !self.has_in(c) {
                last -= 1;
                self.cl[last] = c;
            }
        }
    }
}

/// Setup step for mains-powered devices (query endpoints, bind, configure reporting).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MsState {
    /// To do
    #[default]
    Idle,
    Running,
    Done,
    /// Failed, retry later
    Failed,
}

/// Last sensor values, kept in flash to show something after a restart until the sensor reports again. Same units as the
/// fields of `Device`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Last {
    pub temp_c100: Option<i16>,
    pub hum_c100: Option<u16>,
    pub batt_pct2: Option<u8>,
    pub batt_mv100: Option<u8>,
    pub zone_status: Option<u16>,
}

#[derive(Debug, Clone, Default)]
pub struct Device {
    // Stored in flash
    /// Little-endian
    pub ieee: [u8; 8],
    pub short_addr: u16,
    /// User-assigned name, empty if not set
    pub name: String,
    /// e.g. "_TZ3000_xxxx"
    pub manufacturer: String,
    /// e.g. "TS011F"
    pub model: String,
    /// Basic attribute 0x0007, 0xFF = unknown
    pub power_source: u8,
    pub dev_type: DevType,
    /// Manufacturer + model have been read
    pub interviewed: bool,
    /// Endpoints and clusters (stored in flash under a separate key). Only queried for mains-powered devices.
    pub eps_done: bool,
    pub eps: Vec<Ep>,
    /// Widgets the user hid from the Widgets page, one bit per widget (meaning of the bits: web/app.js WIDGET_BITS).
    /// Stored in flash under its own key; 0 = all shown.
    pub hidden: u16,
    /// Place of the device's group on the Widgets page (0 = first), None = after the placed ones, by name.
    /// Stored in flash under its own key.
    pub wpos: Option<u8>,
    /// Values from before the restart (own key in flash). Only for display: rules, events and the external API use the
    /// live fields below.
    pub saved: Last,

    // RAM only
    /// 0 = not heard since boot
    pub last_seen_us: i64,
    /// Link quality (0–255) from the device into the network: to the gateway if direct, otherwise to its parent router
    pub lqi: Option<u8>,
    /// Only present when the device is directly connected to the gateway
    pub rssi: Option<i8>,
    /// Parent router address, NO_ADDR = unknown
    pub parent: u16,
    pub interview_tries: u8,
    pub interview_sent_us: i64,

    // Sensor measurements, updated when the device reports
    /// Temperature x100 (°C)
    pub temp_c100: Option<i16>,
    /// Humidity x100 (%)
    pub hum_c100: Option<u16>,
    /// Remaining battery, in 0.5 % units (attribute 0x0021)
    pub batt_pct2: Option<u8>,
    /// Battery voltage, in 100 mV units (attribute 0x0020)
    pub batt_mv100: Option<u8>,
    /// Time of the last measurement, 0 = none yet
    pub sensor_us: i64,
    /// Bind/read steps for battery sensors, done gradually each time it wakes
    pub setup_step: u8,
    pub setup_sent_us: i64,

    // Mains-powered devices: setup and state
    pub ms_state: MsState,
    pub ms_us: i64,
    /// Bit i = state of eps[i] is known
    pub onoff_known: u8,
    /// Bit i = eps[i] is on
    pub onoff_on: u8,
    /// No answer to 3 consecutive reads
    pub offline: bool,
    pub miss: u8,
    pub read_pending: bool,
    pub read_sent_us: i64,

    // Electrical measurements (plugs with 0x0B04 / 0x0702), raw values and device-reported factors (0 = not reported)
    pub power_raw: Option<i16>,
    pub voltage_raw: Option<u16>,
    pub current_raw: Option<u16>,
    pub energy_raw: Option<u64>,
    pub p_mul: u16,
    pub p_div: u16,
    pub v_mul: u16,
    pub v_div: u16,
    pub i_mul: u16,
    pub i_div: u16,
    pub e_mul: u32,
    pub e_div: u32,
    /// Time of the last electrical measurement, 0 = none yet
    pub meas_us: i64,

    // Hardware status
    /// Temperature inside the device, °C
    pub hw_temp: Option<i16>,
    pub hw_us: i64,
    /// Last time the gateway asked for it
    pub hw_ask_us: i64,

    // Wireless buttons (remotes)
    /// Last press: (button = endpoint, kind, time)
    pub last_press: Option<(u8, Press, i64)>,
    /// Bit = Press kind seen since boot
    pub press_seen: u8,
    /// Highest button (endpoint) pressed since boot
    pub press_max_button: u8,
    /// ZCL sequence number, endpoint and time of the last press, to drop repeated copies of the same frame
    pub press_tsn: Option<(u8, u8, i64)>,

    // Alarm sensors (IAS Zone)
    /// Zone Type (stored in flash): contact, water, smoke…
    pub zone_type: Option<u16>,
    /// Zone Status bits, None = not reported since boot
    pub zone_status: Option<u16>,
    /// When the alarm bit last changed (or the first status arrived)
    pub zone_us: i64,

    // Window covering
    /// Lift position as the device reports it: % closed (0 = open) per ZCL, % open on some Tuya
    /// switches; read it through `cover_open_pct`. None = unknown
    pub cover_lift: Option<u8>,
    pub cover_us: i64,
}

/// Converted electrical measurements.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Meas {
    pub power_w: Option<f64>,
    pub voltage_v: Option<f64>,
    pub current_a: Option<f64>,
    pub energy_kwh: Option<f64>,
}

impl Device {
    pub fn new(ieee: [u8; 8], short_addr: u16) -> Self {
        Self { ieee, short_addr, power_source: 0xFF, parent: NO_ADDR, ..Default::default() }
    }

    /// Mains-powered device (router, or mains/DC power source).
    pub fn is_mains(&self) -> bool {
        let p = self.power_source & 0x7f;
        self.dev_type == DevType::Router || p == 1 || p == 2 || p == 4
    }

    /// Temperature/humidity sensor: known model, or has reported temperature/humidity before.
    pub fn is_climate(&self) -> bool {
        self.temp_c100.is_some()
            || self.hum_c100.is_some()
            || self.model.starts_with("TS0201")
            || self.model.starts_with("SNZB-02")
            || self.model.contains("weather")
            || self.model.contains("sensor_ht")
    }

    /// Wireless buttons: a known remote model, or it has sent a press since boot.
    pub fn is_remote(&self) -> bool {
        remote::model_buttons(&self.model).is_some() || self.last_press.is_some()
    }

    /// Number of buttons: from the model, or the highest button pressed so far.
    pub fn remote_buttons(&self) -> u8 {
        remote::model_buttons(&self.model).unwrap_or(0).max(self.press_max_button)
    }

    /// Store a press. false if it repeats the previous frame (same sequence number and button within 2 seconds).
    pub fn apply_press(&mut self, button: u8, tsn: u8, press: Press, now_us: i64) -> bool {
        if let Some((t, b, at)) = self.press_tsn {
            if t == tsn && b == button && now_us - at < 2_000_000 {
                return false;
            }
        }
        self.press_tsn = Some((tsn, button, now_us));
        self.last_press = Some((button, press, now_us));
        self.press_seen |= 1 << press as u8;
        self.press_max_button = self.press_max_button.max(button);
        true
    }

    /// Alarm sensor kind: from the Zone Type, else guessed from the model for battery devices.
    pub fn ias_kind(&self) -> Option<ias::Kind> {
        if let Some(t) = self.zone_type {
            return Some(ias::kind_of_zone_type(t));
        }
        if self.dev_type == DevType::EndDevice || self.zone_status.is_some() {
            return ias::kind_of_model(&self.model).or(self.zone_status.map(|_| ias::Kind::Other));
        }
        None
    }

    /// Store a Zone Status. true if something changed (the alarm bit or any other bit).
    pub fn set_zone_status(&mut self, bits: u16, now_us: i64) -> bool {
        let old = self.zone_status;
        if old == Some(bits) {
            return false;
        }
        if old.is_none_or(|o| (o ^ bits) & 0x0003 != 0) {
            self.zone_us = now_us;
        }
        self.zone_status = Some(bits);
        true
    }

    /// Newest known values, from this run or from before the restart: what to keep in flash. Motion and vibration are
    /// left out, their state means nothing a moment later.
    pub fn last(&self) -> Last {
        let s = &self.saved;
        let passing = matches!(self.ias_kind(), Some(ias::Kind::Motion | ias::Kind::Vibration));
        Last {
            temp_c100: self.temp_c100.or(s.temp_c100),
            hum_c100: self.hum_c100.or(s.hum_c100),
            batt_pct2: self.batt_pct2.or(s.batt_pct2),
            batt_mv100: self.batt_mv100.or(s.batt_mv100),
            zone_status: self.zone_status.or(s.zone_status).filter(|_| !passing),
        }
    }

    pub fn has_cover(&self) -> bool {
        self.has_cluster(CL_COVER)
    }

    pub fn ep_index(&self, ep: u8) -> Option<usize> {
        self.eps.iter().position(|e| e.ep == ep)
    }

    pub fn has_cluster(&self, cluster: u16) -> bool {
        self.eps.iter().any(|e| e.has_in(cluster))
    }

    /// First endpoint with this input cluster.
    pub fn first_ep_with(&self, cluster: u16) -> Option<u8> {
        self.eps.iter().find(|e| e.has_in(cluster)).map(|e| e.ep)
    }

    /// (endpoint, cluster) pairs to bind to the gateway: every endpoint with On/Off, and the first endpoint with metering.
    pub fn bind_targets(&self) -> Vec<(u8, u16)> {
        let mut out: Vec<(u8, u16)> =
            self.eps.iter().filter(|e| e.is_switch()).map(|e| (e.ep, CL_ONOFF)).collect();
        out.extend(self.eps.iter().filter(|e| e.has_in(CL_COVER)).map(|e| (e.ep, CL_COVER)));
        for c in [CL_ELEC, CL_METER] {
            if let Some(ep) = self.first_ep_with(c) {
                out.push((ep, c));
            }
        }
        out
    }

    /// On/off state of the i-th endpoint (None = unknown).
    pub fn onoff(&self, i: usize) -> Option<bool> {
        let bit = 1u8 << i;
        (self.onoff_known & bit != 0).then_some(self.onoff_on & bit != 0)
    }

    pub fn set_onoff(&mut self, i: usize, on: bool) {
        let bit = 1u8 << i;
        self.onoff_known |= bit;
        if on {
            self.onoff_on |= bit;
        } else {
            self.onoff_on &= !bit;
        }
    }

    /// Tuya TS130F shutter switches report and take the lift position as % open, the reverse of ZCL
    /// (Zigbee2MQTT marks them `coverInverted` too).
    fn cover_inverted(&self) -> bool {
        self.model == "TS130F"
    }

    /// Shutter position in % open (100 = fully open), None = unknown.
    pub fn cover_open_pct(&self) -> Option<u8> {
        let l = self.cover_lift?.min(100);
        Some(if self.cover_inverted() { l } else { 100 - l })
    }

    /// Lift value to send to reach `open_pct` % open.
    pub fn cover_lift_for(&self, open_pct: u8) -> u8 {
        let p = open_pct.min(100);
        if self.cover_inverted() { p } else { 100 - p }
    }

    /// Has a load: an endpoint is on, or power is not back to 0.
    pub fn has_load(&self) -> bool {
        self.onoff_on & self.onoff_known != 0 || self.power_raw.is_some_and(|p| p != 0)
    }

    /// Store a received value in the device. Returns true if it is a measurement we understand.
    pub fn apply_value(&mut self, src_ep: u8, cluster: u16, attr: u16, v: &[u8], now_us: i64) -> bool {
        if matches!(cluster, CL_ONOFF | CL_ELEC | CL_METER) {
            return self.apply_mains_value(src_ep, cluster, attr, v, now_us);
        }
        match (cluster, attr, v.len()) {
            (CL_DEV_TEMP, 0x0000, 2) => {
                let t = i16::from_le_bytes([v[0], v[1]]);
                if !(-60..=200).contains(&t) {
                    return false; // 0x8000 = unknown
                }
                self.hw_temp = Some(t);
                self.hw_us = now_us;
                return true;
            }
            (CL_COVER, ATTR_COVER_LIFT, 1) => {
                if v[0] > 100 {
                    return false;
                }
                self.cover_lift = Some(v[0]);
                self.cover_us = now_us;
                return true;
            }
            (CL_IAS_ZONE, ias::ATTR_ZONE_TYPE, 2) => {
                let t = u16::from_le_bytes([v[0], v[1]]);
                if t == 0xFFFF || self.zone_type == Some(t) {
                    return false;
                }
                self.zone_type = Some(t);
                return true;
            }
            (CL_IAS_ZONE, ias::ATTR_ZONE_STATUS, 2) => {
                return self.set_zone_status(u16::from_le_bytes([v[0], v[1]]), now_us);
            }
            (CL_TEMP, 0x0000, 2) => {
                let t = i16::from_le_bytes([v[0], v[1]]);
                if t == i16::MIN {
                    return false;
                }
                self.temp_c100 = Some(t);
            }
            (CL_HUMIDITY, 0x0000, 2) => {
                let h = u16::from_le_bytes([v[0], v[1]]);
                if h == 0xffff {
                    return false;
                }
                self.hum_c100 = Some(h);
            }
            (CL_POWER, 0x0021, 1) => {
                if v[0] == 0xff {
                    return false;
                }
                self.batt_pct2 = Some(v[0]);
            }
            (CL_POWER, 0x0020, 1) => {
                if v[0] == 0 || v[0] == 0xff {
                    return false;
                }
                self.batt_mv100 = Some(v[0]);
            }
            _ => return false,
        }
        self.sensor_us = now_us;
        true
    }

    /// On/Off state and electrical measurements.
    fn apply_mains_value(&mut self, src_ep: u8, cluster: u16, attr: u16, v: &[u8], now_us: i64) -> bool {
        if cluster == CL_ONOFF {
            let Some(i) = self.ep_index(src_ep) else { return false };
            if attr != 0x0000 || v.len() != 1 {
                return false;
            }
            self.set_onoff(i, v[0] != 0);
            return true;
        }
        if cluster == CL_ELEC && v.len() == 2 {
            let x = u16::from_le_bytes([v[0], v[1]]);
            let set = |field: &mut u16| {
                if x != 0 {
                    *field = x;
                }
            };
            match attr {
                0x050B => {
                    if x == 0x8000 {
                        return false;
                    }
                    self.power_raw = Some(x as i16);
                }
                0x0505 => {
                    if x == 0xffff {
                        return false;
                    }
                    self.voltage_raw = Some(x);
                }
                0x0508 => {
                    if x == 0xffff {
                        return false;
                    }
                    self.current_raw = Some(x);
                }
                0x0600 => {
                    set(&mut self.v_mul);
                    return true;
                }
                0x0601 => {
                    set(&mut self.v_div);
                    return true;
                }
                0x0602 => {
                    set(&mut self.i_mul);
                    return true;
                }
                0x0603 => {
                    set(&mut self.i_div);
                    return true;
                }
                0x0604 => {
                    set(&mut self.p_mul);
                    return true;
                }
                0x0605 => {
                    set(&mut self.p_div);
                    return true;
                }
                _ => return false,
            }
            self.meas_us = now_us;
            return true;
        }
        if cluster == CL_METER {
            if attr == 0x0000 && v.len() == 6 {
                self.energy_raw = Some(zcl::le_uint(v));
                self.meas_us = now_us;
                return true;
            }
            if (attr == 0x0301 || attr == 0x0302) && v.len() == 3 {
                let x = zcl::le_uint(v) as u32;
                if x != 0 {
                    if attr == 0x0301 {
                        self.e_mul = x;
                    } else {
                        self.e_div = x;
                    }
                }
                return true;
            }
        }
        false
    }

    /// Decode Report Attributes / Read Attributes Response and store the measurements we understand.
    pub fn apply_frame(&mut self, fc: u8, cmd_id: u8, src_ep: u8, cluster: u16, payload: &[u8], now_us: i64) -> bool {
        let mut any = false;
        for a in zcl::parse_attrs(fc, cmd_id, payload) {
            any |= self.apply_value(src_ep, cluster, a.id, a.value, now_us);
        }
        any
    }

    /// Electrical measurements converted with the device-reported factors. Devices that do not report factors use the
    /// TS011F plug factors. Source: zigbee-herdsman-converters, src/devices/tuya.ts, model TS011F_plug_1 (configure:
    /// acCurrentDivisor 1000, seMetering divisor 100; power in W and voltage in V are not divided).
    pub fn meas(&self) -> Meas {
        let f = |x: u32, d: f64| if x != 0 { x as f64 } else { d };
        Meas {
            power_w: self.power_raw.map(|r| r as f64 * f(self.p_mul as u32, 1.0) / f(self.p_div as u32, 1.0)),
            voltage_v: self.voltage_raw.map(|r| r as f64 * f(self.v_mul as u32, 1.0) / f(self.v_div as u32, 1.0)),
            current_a: self.current_raw.map(|r| r as f64 * f(self.i_mul as u32, 1.0) / f(self.i_div as u32, 1000.0)),
            energy_kwh: self.energy_raw.map(|r| r as f64 * f(self.e_mul, 1.0) / f(self.e_div, 100.0)),
        }
    }

    /// Remaining battery in %.
    pub fn battery_pct(&self) -> Option<u8> {
        self.batt_pct2.map(|p| if p > 200 { 100 } else { p / 2 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sensor() -> Device {
        Device::new([1, 2, 3, 4, 5, 6, 7, 8], 0xF999)
    }

    #[test]
    fn climate_values() {
        let mut d = sensor();
        assert!(d.apply_frame(0x18, 0x0A, 1, CL_TEMP, &[0x00, 0x00, 0x29, 0x7c, 0x09], 5));
        assert_eq!(d.temp_c100, Some(2428));
        assert_eq!(d.sensor_us, 5);
        assert!(d.apply_frame(0x18, 0x0A, 1, CL_HUMIDITY, &[0x00, 0x00, 0x21, 0x62, 0x20], 6));
        assert_eq!(d.hum_c100, Some(8290));
        assert!(d.apply_frame(0x18, 0x0A, 1, CL_POWER, &[0x21, 0x00, 0x20, 0xc8], 7));
        assert_eq!(d.battery_pct(), Some(100));
        assert!(d.is_climate());
        // "Not measured" values are dropped
        assert!(!d.apply_frame(0x18, 0x0A, 1, CL_TEMP, &[0x00, 0x00, 0x29, 0x00, 0x80], 8));
        assert_eq!(d.temp_c100, Some(2428));
        assert!(!d.apply_frame(0x18, 0x0A, 1, CL_POWER, &[0x20, 0x00, 0x20, 0x00], 9));
        assert_eq!(d.batt_mv100, None);
    }

    #[test]
    fn hardware_temperature() {
        let mut d = plug();
        // Read Attributes Response: attribute 0x0000, success, int16, 41 °C
        assert!(d.apply_frame(0x18, 0x01, 1, CL_DEV_TEMP, &[0x00, 0x00, 0x00, 0x29, 41, 0], 7));
        assert_eq!((d.hw_temp, d.hw_us), (Some(41), 7));
        // Unknown value, or attribute not supported: keep the last one. Not a room temperature
        assert!(!d.apply_frame(0x18, 0x01, 1, CL_DEV_TEMP, &[0x00, 0x00, 0x00, 0x29, 0x00, 0x80], 8));
        assert!(!d.apply_frame(0x18, 0x01, 1, CL_DEV_TEMP, &[0x00, 0x00, 0x86], 9));
        assert_eq!((d.hw_temp, d.temp_c100, d.sensor_us), (Some(41), None, 0));
    }

    #[test]
    fn negative_temperature() {
        let mut d = sensor();
        assert!(d.apply_value(1, CL_TEMP, 0, &(-523i16).to_le_bytes(), 1));
        assert_eq!(d.temp_c100, Some(-523));
    }

    fn plug() -> Device {
        let mut d = Device::new([9; 8], 0x1234);
        d.dev_type = DevType::Router;
        let mut e = Ep::new(1);
        e.set_clusters(&[0x0000, 0x0004, 0x0005, CL_ONOFF, CL_METER, CL_ELEC], &[0x000a, 0x0019]);
        d.eps.push(e);
        d.eps_done = true;
        d
    }

    #[test]
    fn onoff_state() {
        let mut d = plug();
        assert_eq!(d.onoff(0), None);
        assert!(d.apply_value(1, CL_ONOFF, 0, &[1], 1));
        assert_eq!(d.onoff(0), Some(true));
        assert!(d.has_load());
        assert!(d.apply_value(1, CL_ONOFF, 0, &[0], 2));
        assert_eq!(d.onoff(0), Some(false));
        // Unknown endpoint
        assert!(!d.apply_value(2, CL_ONOFF, 0, &[1], 3));
    }

    #[test]
    fn power_measurements_default_factors() {
        let mut d = plug();
        assert!(d.apply_value(1, CL_ELEC, 0x050B, &60i16.to_le_bytes(), 1));
        assert!(d.apply_value(1, CL_ELEC, 0x0505, &230u16.to_le_bytes(), 1));
        assert!(d.apply_value(1, CL_ELEC, 0x0508, &261u16.to_le_bytes(), 1));
        assert!(d.apply_value(1, CL_METER, 0x0000, &[0x10, 0x27, 0, 0, 0, 0], 1));
        let m = d.meas();
        assert_eq!(m.power_w, Some(60.0));
        assert_eq!(m.voltage_v, Some(230.0));
        assert_eq!(m.current_a, Some(0.261));
        assert_eq!(m.energy_kwh, Some(100.0));
        assert_eq!(d.meas_us, 1);
    }

    #[test]
    fn power_factors_from_device() {
        let mut d = plug();
        assert!(d.apply_value(1, CL_ELEC, 0x0604, &1u16.to_le_bytes(), 1));
        assert!(d.apply_value(1, CL_ELEC, 0x0605, &10u16.to_le_bytes(), 1));
        assert!(d.apply_value(1, CL_ELEC, 0x050B, &605i16.to_le_bytes(), 1));
        assert_eq!(d.meas().power_w, Some(60.5));
        assert!(d.apply_value(1, CL_METER, 0x0302, &[0xe8, 0x03, 0x00], 1));
        assert!(d.apply_value(1, CL_METER, 0x0000, &[0xd0, 0x07, 0, 0, 0, 0], 1));
        assert_eq!(d.meas().energy_kwh, Some(2.0));
        // A factor of 0 is ignored
        assert!(d.apply_value(1, CL_ELEC, 0x0605, &0u16.to_le_bytes(), 1));
        assert_eq!(d.p_div, 10);
    }

    #[test]
    fn bind_targets_and_mains() {
        let mut d = plug();
        let mut e2 = Ep::new(2);
        e2.set_clusters(&[CL_ONOFF, CL_ELEC], &[]);
        d.eps.push(e2);
        assert_eq!(d.bind_targets(), vec![(1, CL_ONOFF), (2, CL_ONOFF), (1, CL_ELEC), (1, CL_METER)]);
        assert!(d.is_mains());
        let mut s = sensor();
        s.power_source = 3; // battery
        assert!(!s.is_mains());
        s.power_source = 0x84; // DC, bit 7 = has backup power
        assert!(s.is_mains());
    }

    #[test]
    fn remote_presses() {
        let mut d = sensor();
        d.model = "TS0043".into();
        assert!(d.is_remote());
        assert_eq!(d.remote_buttons(), 3);
        assert!(d.apply_press(2, 0x41, Press::Double, 1_000_000));
        assert_eq!(d.last_press, Some((2, Press::Double, 1_000_000)));
        // Same frame again (retry): dropped; a new sequence number or a later time counts
        assert!(!d.apply_press(2, 0x41, Press::Double, 1_500_000));
        assert!(d.apply_press(2, 0x42, Press::Double, 1_600_000));
        assert!(d.apply_press(2, 0x42, Press::Double, 4_000_000));
        // Unknown model learns its buttons from presses
        let mut g = sensor();
        assert!(!g.is_remote());
        g.apply_press(4, 1, Press::Toggle, 1);
        assert!(g.is_remote());
        assert_eq!(g.remote_buttons(), 4);
        assert_eq!(g.press_seen, 1 << Press::Toggle as u8);
    }

    #[test]
    fn ias_and_cover() {
        let mut d = sensor();
        d.dev_type = DevType::EndDevice;
        d.model = "TS0203".into();
        assert_eq!(d.ias_kind(), Some(ias::Kind::Contact));
        // Zone type read from the device wins over the model guess
        assert!(d.apply_frame(0x18, 0x01, 1, CL_IAS_ZONE, &[0x01, 0x00, 0x00, 0x31, 0x2A, 0x00], 1));
        assert_eq!(d.ias_kind(), Some(ias::Kind::Water));
        assert!(d.set_zone_status(0x0001, 10));
        assert_eq!(d.zone_us, 10);
        assert!(!d.set_zone_status(0x0001, 20));
        // Battery bit changes: status updated, alarm time kept
        assert!(d.set_zone_status(0x0009, 30));
        assert_eq!(d.zone_us, 10);
        assert!(d.set_zone_status(0x0008, 40));
        assert_eq!(d.zone_us, 40);
        // Mains repeater sharing the TS0207 name is not a sensor
        let mut r = sensor();
        r.dev_type = DevType::Router;
        r.model = "TS0207".into();
        assert_eq!(r.ias_kind(), None);
        // Cover position, and its endpoint is bound
        let mut c = plug();
        c.eps[0].set_clusters(&[0x0000, CL_COVER], &[]);
        assert!(c.has_cover());
        assert_eq!(c.bind_targets(), vec![(1, CL_COVER)]);
        assert!(c.apply_value(1, CL_COVER, ATTR_COVER_LIFT, &[30], 5));
        assert_eq!(c.cover_lift, Some(30));
        assert!(!c.apply_value(1, CL_COVER, ATTR_COVER_LIFT, &[0xFF], 6));
        assert_eq!(c.cover_open_pct(), Some(70));
        assert_eq!(c.cover_lift_for(70), 30);
        // Tuya TS130F speaks % open: 0 means closed
        c.model = "TS130F".into();
        assert_eq!(c.cover_open_pct(), Some(30));
        assert_eq!(c.cover_lift_for(70), 70);
    }

    #[test]
    fn ep_keeps_important_clusters() {
        let mut e = Ep::new(1);
        let inputs: Vec<u16> = (0x0100..0x010e).chain([CL_ONOFF, CL_ELEC]).collect(); // 16 input clusters
        e.set_clusters(&inputs, &[0x000a]);
        assert_eq!(e.n_in as usize, EP_CL_MAX);
        assert_eq!(e.n_out, 0);
        assert!(e.has_in(CL_ONOFF));
        assert!(e.has_in(CL_ELEC));
        assert_eq!(e.inputs()[0], 0x0100);
    }
}
