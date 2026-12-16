//! Thiết bị Zigbee trong danh sách của gateway: thông tin lưu flash, trạng thái trong RAM, số đo.

use crate::zcl;

pub const DEV_MAX: usize = 40; // số thiết bị nhớ được
pub const LINK_MAX: usize = 200; // số liên kết trong bản đồ sóng
pub const EP_MAX: usize = 4; // số endpoint nhớ cho mỗi thiết bị (công tắc 3 nút dùng 3)
pub const EP_CL_MAX: usize = 12; // số cluster nhớ cho mỗi endpoint (vào trước, ra sau)
pub const NAME_MAX: usize = 31; // byte, không tính ký tự kết thúc
pub const NO_ADDR: u16 = 0xFFFF;

pub const CL_BASIC: u16 = 0x0000;
pub const CL_POWER: u16 = 0x0001;
pub const CL_ONOFF: u16 = 0x0006;
pub const CL_TEMP: u16 = 0x0402;
pub const CL_HUMIDITY: u16 = 0x0405;
pub const CL_METER: u16 = 0x0702;
pub const CL_ELEC: u16 = 0x0B04;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DevType {
    #[default]
    Unknown = 0,
    /// Cắm điện, chuyển tiếp sóng cho thiết bị khác
    Router = 1,
    /// Thường chạy pin, chỉ nói chuyện qua router cha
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

/// Endpoint của thiết bị và các cluster của nó (hỏi bằng Active_EP_req + Simple_Desc_req).
/// Bố cục giống bản C để đọc được dữ liệu đã lưu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Ep {
    pub ep: u8,
    /// Số cluster vào (server) trong `cl`, đứng đầu
    pub n_in: u8,
    /// Số cluster ra (client) trong `cl`, đứng sau
    pub n_out: u8,
    pub cl: [u16; EP_CL_MAX],
}

impl Ep {
    pub fn new(ep: u8) -> Self {
        Self { ep, ..Default::default() }
    }

    /// Endpoint có cluster vào (server) này không.
    pub fn has_in(&self, cluster: u16) -> bool {
        self.inputs().contains(&cluster)
    }

    pub fn inputs(&self) -> &[u16] {
        &self.cl[..(self.n_in as usize).min(EP_CL_MAX)]
    }

    pub fn outputs(&self) -> &[u16] {
        let a = (self.n_in as usize).min(EP_CL_MAX);
        let b = (a + self.n_out as usize).min(EP_CL_MAX);
        &self.cl[a..b]
    }

    /// Ghi danh sách cluster từ Simple Descriptor. Không đủ chỗ thì cắt bớt, nhưng cluster quan trọng (On/Off, đo
    /// điện) nằm ngoài phần nhớ được vẫn giữ lại, thay vào cuối phần cluster vào.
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
            if matches!(c, CL_ONOFF | CL_ELEC | CL_METER) && !self.has_in(c) {
                last -= 1;
                self.cl[last] = c;
            }
        }
    }
}

/// Bước thiết lập thiết bị cắm điện (hỏi endpoint, bind, cài báo cáo).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MsState {
    /// Cần làm
    #[default]
    Idle,
    Running,
    Done,
    /// Lỗi, thử lại sau
    Failed,
}

#[derive(Debug, Clone, Default)]
pub struct Device {
    // Lưu trong flash
    /// Little-endian
    pub ieee: [u8; 8],
    pub short_addr: u16,
    /// Tên anh đặt, rỗng nếu chưa đặt
    pub name: String,
    /// vd "_TZ3000_xxxx"
    pub manufacturer: String,
    /// vd "TS011F"
    pub model: String,
    /// Thuộc tính Basic 0x0007, 0xFF = chưa biết
    pub power_source: u8,
    pub dev_type: DevType,
    /// Đã đọc được hãng + model
    pub interviewed: bool,
    /// Endpoint và cluster (lưu flash, key riêng). Chỉ hỏi với thiết bị cắm điện.
    pub eps_done: bool,
    pub eps: Vec<Ep>,

    // Chỉ trong RAM
    /// 0 = chưa nghe thấy từ lúc khởi động
    pub last_seen_us: i64,
    /// Chất lượng sóng (0–255) của liên kết từ thiết bị vào mạng: tới gateway nếu nối thẳng, tới router cha nếu không
    pub lqi: Option<u8>,
    /// Chỉ có khi thiết bị nối thẳng vào gateway
    pub rssi: Option<i8>,
    /// Địa chỉ router cha, NO_ADDR = không biết
    pub parent: u16,
    pub interview_tries: u8,
    pub interview_sent_us: i64,

    // Số đo cảm biến, cập nhật khi thiết bị báo về
    /// Nhiệt độ x100 (°C)
    pub temp_c100: Option<i16>,
    /// Độ ẩm x100 (%)
    pub hum_c100: Option<u16>,
    /// Pin còn lại, đơn vị 0,5 % (thuộc tính 0x0021)
    pub batt_pct2: Option<u8>,
    /// Điện áp pin, đơn vị 100 mV (thuộc tính 0x0020)
    pub batt_mv100: Option<u8>,
    /// Lúc nhận số đo gần nhất, 0 = chưa có
    pub sensor_us: i64,
    /// Các bước bind/đọc cho cảm biến chạy pin, làm dần mỗi lần nó thức
    pub setup_step: u8,
    pub setup_sent_us: i64,

    // Thiết bị cắm điện: thiết lập và trạng thái
    pub ms_state: MsState,
    pub ms_us: i64,
    /// Bit i = đã biết trạng thái của eps[i]
    pub onoff_known: u8,
    /// Bit i = eps[i] đang bật
    pub onoff_on: u8,
    /// Không trả lời 3 lần đọc liên tiếp
    pub offline: bool,
    pub miss: u8,
    pub read_pending: bool,
    pub read_sent_us: i64,

    // Số đo điện (ổ cắm có 0x0B04 / 0x0702), giá trị thô và hệ số thiết bị báo (0 = chưa báo)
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
    /// Lúc nhận số đo điện gần nhất, 0 = chưa có
    pub meas_us: i64,
}

/// Số đo điện đã quy đổi.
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

    /// Thiết bị cắm điện (router hoặc nguồn điện lưới/DC).
    pub fn is_mains(&self) -> bool {
        let p = self.power_source & 0x7f;
        self.dev_type == DevType::Router || p == 1 || p == 2 || p == 4
    }

    /// Cảm biến nhiệt độ/độ ẩm: model đã biết, hoặc đã từng báo nhiệt độ/độ ẩm.
    pub fn is_climate(&self) -> bool {
        self.temp_c100.is_some()
            || self.hum_c100.is_some()
            || self.model.starts_with("TS0201")
            || self.model.starts_with("SNZB-02")
            || self.model.contains("weather")
            || self.model.contains("sensor_ht")
    }

    pub fn ep_index(&self, ep: u8) -> Option<usize> {
        self.eps.iter().position(|e| e.ep == ep)
    }

    pub fn has_cluster(&self, cluster: u16) -> bool {
        self.eps.iter().any(|e| e.has_in(cluster))
    }

    /// Endpoint đầu tiên có cluster vào này.
    pub fn first_ep_with(&self, cluster: u16) -> Option<u8> {
        self.eps.iter().find(|e| e.has_in(cluster)).map(|e| e.ep)
    }

    /// Các (endpoint, cluster) cần bind về gateway: mọi endpoint có On/Off, và endpoint đầu tiên có đo điện.
    pub fn bind_targets(&self) -> Vec<(u8, u16)> {
        let mut out: Vec<(u8, u16)> =
            self.eps.iter().filter(|e| e.has_in(CL_ONOFF)).map(|e| (e.ep, CL_ONOFF)).collect();
        for c in [CL_ELEC, CL_METER] {
            if let Some(ep) = self.first_ep_with(c) {
                out.push((ep, c));
            }
        }
        out
    }

    /// Trạng thái bật/tắt của endpoint thứ i (None = chưa biết).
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

    /// Đang có tải: một endpoint đang bật, hoặc công suất chưa về 0.
    pub fn has_load(&self) -> bool {
        self.onoff_on & self.onoff_known != 0 || self.power_raw.is_some_and(|p| p != 0)
    }

    /// Ghi một giá trị nhận được vào thiết bị. Trả về true nếu là số đo mình hiểu.
    pub fn apply_value(&mut self, src_ep: u8, cluster: u16, attr: u16, v: &[u8], now_us: i64) -> bool {
        if matches!(cluster, CL_ONOFF | CL_ELEC | CL_METER) {
            return self.apply_mains_value(src_ep, cluster, attr, v, now_us);
        }
        match (cluster, attr, v.len()) {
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

    /// Trạng thái On/Off và số đo điện.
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

    /// Giải mã Report Attributes / Read Attributes Response và ghi các số đo hiểu được.
    pub fn apply_frame(&mut self, fc: u8, cmd_id: u8, src_ep: u8, cluster: u16, payload: &[u8], now_us: i64) -> bool {
        let mut any = false;
        for a in zcl::parse_attrs(fc, cmd_id, payload) {
            any |= self.apply_value(src_ep, cluster, a.id, a.value, now_us);
        }
        any
    }

    /// Số đo điện đã quy đổi theo hệ số thiết bị báo. Thiết bị không báo hệ số thì dùng hệ số của ổ cắm TS011F.
    /// Nguồn: zigbee-herdsman-converters, src/devices/tuya.ts, model TS011F_plug_1 (configure: acCurrentDivisor 1000,
    /// seMetering divisor 100; công suất W và điện áp V không chia).
    pub fn meas(&self) -> Meas {
        let f = |x: u32, d: f64| if x != 0 { x as f64 } else { d };
        Meas {
            power_w: self.power_raw.map(|r| r as f64 * f(self.p_mul as u32, 1.0) / f(self.p_div as u32, 1.0)),
            voltage_v: self.voltage_raw.map(|r| r as f64 * f(self.v_mul as u32, 1.0) / f(self.v_div as u32, 1.0)),
            current_a: self.current_raw.map(|r| r as f64 * f(self.i_mul as u32, 1.0) / f(self.i_div as u32, 1000.0)),
            energy_kwh: self.energy_raw.map(|r| r as f64 * f(self.e_mul, 1.0) / f(self.e_div, 100.0)),
        }
    }

    /// Pin còn lại theo %.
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
        // Giá trị "không đo được" bị bỏ
        assert!(!d.apply_frame(0x18, 0x0A, 1, CL_TEMP, &[0x00, 0x00, 0x29, 0x00, 0x80], 8));
        assert_eq!(d.temp_c100, Some(2428));
        assert!(!d.apply_frame(0x18, 0x0A, 1, CL_POWER, &[0x20, 0x00, 0x20, 0x00], 9));
        assert_eq!(d.batt_mv100, None);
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
        // Endpoint lạ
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
        // Hệ số 0 bị bỏ qua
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
        s.power_source = 3; // pin
        assert!(!s.is_mains());
        s.power_source = 0x84; // DC, bit 7 = có nguồn dự phòng
        assert!(s.is_mains());
    }

    #[test]
    fn ep_keeps_important_clusters() {
        let mut e = Ep::new(1);
        let inputs: Vec<u16> = (0x0100..0x010e).chain([CL_ONOFF, CL_ELEC]).collect(); // 16 cluster vào
        e.set_clusters(&inputs, &[0x000a]);
        assert_eq!(e.n_in as usize, EP_CL_MAX);
        assert_eq!(e.n_out, 0);
        assert!(e.has_in(CL_ONOFF));
        assert!(e.has_in(CL_ELEC));
        assert_eq!(e.inputs()[0], 0x0100);
    }
}
