//! 12 V fans: 25 kHz PWM on their speed wire, and the MOSFET that switches their power. What speed to run is decided in
//! zgw_core::fan.

use esp_idf_svc::sys;
use zgw_core::fan::{FanCtl, FanMode};

const MODE: sys::ledc_mode_t = sys::ledc_mode_t_LEDC_LOW_SPEED_MODE;
const CH: sys::ledc_channel_t = sys::ledc_channel_t_LEDC_CHANNEL_0;
/// What PC fans expect
const FREQ_HZ: u32 = 25_000;
const BITS: u32 = 10;

pub struct Fan {
    power: Option<u8>,
    /// Output now, in %
    out: u8,
    speed: u8,
    pub ctl: FanCtl,
}

impl Fan {
    pub fn new(pin: u8, power: Option<u8>, mode: FanMode) -> Self {
        let t = sys::ledc_timer_config_t {
            speed_mode: MODE,
            duty_resolution: BITS,
            timer_num: sys::ledc_timer_t_LEDC_TIMER_0,
            freq_hz: FREQ_HZ,
            clk_cfg: sys::soc_periph_ledc_clk_src_legacy_t_LEDC_AUTO_CLK,
            ..Default::default()
        };
        let c = sys::ledc_channel_config_t {
            gpio_num: pin as i32,
            speed_mode: MODE,
            channel: CH,
            timer_sel: sys::ledc_timer_t_LEDC_TIMER_0,
            ..Default::default()
        };
        let e = unsafe { [sys::ledc_timer_config(&t), sys::ledc_channel_config(&c)] };
        if e != [sys::ESP_OK; 2] {
            log::warn!(target: "FAN", "No PWM on GPIO {pin}: {e:?}");
        }
        if let Some(p) = power {
            crate::io::out_init(p, false);
        }
        let ctl = FanCtl::new(mode, crate::now_ms());
        Self { power, out: 0, speed: ctl.speed(), ctl }
    }

    /// True when the speed to report changed (auto mode).
    pub fn poll(&mut self, now: u64, pm25: Option<f32>) -> bool {
        self.ctl.dust(pm25);
        let out = self.ctl.output(now);
        if out != self.out {
            self.out = out;
            // The speed wire stays low while the power is off, so that it does not feed the fan
            unsafe {
                sys::ledc_set_duty(MODE, CH, (out as u32 * (1 << BITS)) / 100);
                sys::ledc_update_duty(MODE, CH);
                if let Some(p) = self.power {
                    sys::gpio_set_level(p as i32, (out > 0) as u32);
                }
            }
            log::info!(target: "FAN", "Fan {} at {out} %", self.ctl.mode.as_str());
        }
        let speed = self.ctl.speed();
        std::mem::replace(&mut self.speed, speed) != speed
    }
}
