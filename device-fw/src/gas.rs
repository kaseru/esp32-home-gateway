//! MQ-2 gas sensor on an ADC pin, its 5 V output halved by two 10 kΩ resistors.

use esp_idf_svc::sys;
use log::{info, warn};
use zgw_core::gas;

use crate::store::Store;

const DIVIDER: f32 = 2.0;
const LOG_MS: u64 = 60_000;
/// The pull-up and pull-down move a wired pin by about 0.3 V, a free one by about 3 V
const FREE_SWING_MV: i32 = 1200;
/// Below this the divider is there but no powered module
const MIN_MV: i32 = 15;

/// One ADC pin (ADC1)
pub struct Adc {
    pin: i32,
    unit: sys::adc_oneshot_unit_handle_t,
    cali: sys::adc_cali_handle_t,
    ch: sys::adc_channel_t,
}

impl Adc {
    pub fn new(pin: u8) -> Option<Self> {
        let mut a = Self { pin: pin as i32, unit: std::ptr::null_mut(), cali: std::ptr::null_mut(), ch: 0 };
        let mut unit = 0;
        unsafe {
            if sys::adc_oneshot_io_to_channel(a.pin, &mut unit, &mut a.ch) != sys::ESP_OK || unit != sys::adc_unit_t_ADC_UNIT_1 {
                warn!(target: "GAS", "GPIO {pin} cannot measure a voltage");
                return None;
            }
            let u = sys::adc_oneshot_unit_init_cfg_t { unit_id: unit, ..Default::default() };
            let c = sys::adc_oneshot_chan_cfg_t {
                atten: sys::adc_atten_t_ADC_ATTEN_DB_12,
                bitwidth: sys::adc_bitwidth_t_ADC_BITWIDTH_DEFAULT,
            };
            let k = sys::adc_cali_curve_fitting_config_t {
                unit_id: unit,
                chan: a.ch,
                atten: sys::adc_atten_t_ADC_ATTEN_DB_12,
                bitwidth: sys::adc_bitwidth_t_ADC_BITWIDTH_DEFAULT,
            };
            if sys::adc_oneshot_new_unit(&u, &mut a.unit) != sys::ESP_OK
                || sys::adc_oneshot_config_channel(a.unit, a.ch, &c) != sys::ESP_OK
                || sys::adc_cali_create_scheme_curve_fitting(&k, &mut a.cali) != sys::ESP_OK
            {
                warn!(target: "GAS", "Could not start the ADC on GPIO {pin}");
                return None;
            }
        }
        Some(a)
    }

    /// Pin voltage, mean of 16 samples
    fn mv(&self) -> Option<i32> {
        let mut sum = 0;
        for _ in 0..16 {
            let mut v = 0;
            if unsafe { sys::adc_oneshot_get_calibrated_result(self.unit, self.cali, self.ch, &mut v) } != sys::ESP_OK {
                return None;
            }
            sum += v;
        }
        Some(sum / 16)
    }

    fn mv_pulled(&self, pull: sys::gpio_pull_mode_t) -> Option<i32> {
        unsafe {
            sys::gpio_set_pull_mode(self.pin, pull);
            sys::esp_rom_delay_us(300);
        }
        self.mv()
    }

    /// A powered module is wired to the pin.
    pub fn wired(&self) -> bool {
        let down = self.mv_pulled(sys::gpio_pull_mode_t_GPIO_PULLDOWN_ONLY);
        let up = self.mv_pulled(sys::gpio_pull_mode_t_GPIO_PULLUP_ONLY);
        let open = self.mv_pulled(sys::gpio_pull_mode_t_GPIO_FLOATING);
        matches!((down, up, open), (Some(d), Some(u), Some(o)) if u - d < FREE_SWING_MV && o >= MIN_MV)
    }
}

pub struct Gas {
    since: u64,
    next: u64,
    next_log: u64,
    saved: Option<f32>,
    pub g: gas::Gas,
}

impl Gas {
    pub fn new(now: u64, st: &Store) -> Self {
        let saved = st.gas_clean();
        info!(target: "GAS", "Gas sensor: warming up for {} minutes", gas::WARM_UP_MS / 60_000);
        Self { since: now, next: 0, next_log: 0, saved, g: gas::Gas::new(saved) }
    }

    /// True when the alarm state changed.
    pub fn poll(&mut self, adc: &Adc, now: u64, st: &Store) -> bool {
        if now < self.next {
            return false;
        }
        self.next = now + 1000;
        let Some(mv) = adc.mv() else { return false };
        let out = mv as f32 * DIVIDER;
        let changed = self.g.sample(out, now - self.since);
        if changed || now >= self.next_log {
            self.next_log = now + LOG_MS;
            info!(target: "GAS", "{out:.0} mV, Rs/RL {:.2}, clean air {:.2}, gas {:?}", gas::ratio(out), self.g.clean.unwrap_or(0.0), self.g.active);
        }
        // Clean air is kept over restarts; saved on 10 % change to spare the flash
        if let Some(c) = self.g.clean {
            if self.saved.is_none_or(|s| (c - s).abs() > s * 0.1) {
                st.set_gas_clean(Some(c));
                self.saved = Some(c);
            }
        }
        changed
    }
}
