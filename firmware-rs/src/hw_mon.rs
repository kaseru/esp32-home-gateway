//! Measures CPU % and chip temperature every 5 seconds.
//! - CPU: FreeRTOS records each task's run time. The share of the 5 seconds spent in the IDLE task is idle CPU time.
//! - Temperature (all chips but the classic ESP32): the internal temperature sensor (chip core temperature, usually 10–20 °C above room temperature).

use std::sync::Mutex;
use std::time::Duration;

use esp_idf_svc::sys;

use crate::util::cstr_ptr;

pub const TOP_TASKS: usize = 6;

#[derive(Clone, Default)]
pub struct Stats {
    pub cpu_pct: Option<f32>,
    pub temp_c: Option<f32>,
    pub top: Vec<(String, f32)>,
}

static STATS: Mutex<Option<Stats>> = Mutex::new(None);

pub fn get() -> Stats {
    STATS.lock().unwrap().clone().unwrap_or_default()
}

#[cfg(not(esp32))]
struct Tsens(sys::temperature_sensor_handle_t);
#[cfg(not(esp32))]
unsafe impl Send for Tsens {}

#[cfg(not(esp32))]
impl Tsens {
    fn new() -> Self {
        let mut h: sys::temperature_sensor_handle_t = std::ptr::null_mut();
        let cfg = sys::temperature_sensor_config_t {
            range_min: -10,
            range_max: 80,
            clk_src: sys::soc_periph_temperature_sensor_clk_src_t_TEMPERATURE_SENSOR_CLK_SRC_DEFAULT,
            ..Default::default()
        };
        let ok = unsafe { sys::temperature_sensor_install(&cfg, &mut h) } == sys::ESP_OK
            && unsafe { sys::temperature_sensor_enable(h) } == sys::ESP_OK;
        if !ok {
            log::warn!(target: "HW_MON", "Could not enable the chip temperature sensor");
            h = std::ptr::null_mut();
        }
        Self(h)
    }

    fn read(&self) -> Option<f32> {
        let mut t = 0f32;
        (!self.0.is_null() && unsafe { sys::temperature_sensor_get_celsius(self.0, &mut t) } == sys::ESP_OK).then_some(t)
    }
}

/// The classic ESP32 has no usable temperature sensor.
#[cfg(esp32)]
struct Tsens;

#[cfg(esp32)]
impl Tsens {
    fn new() -> Self {
        Self
    }

    fn read(&self) -> Option<f32> {
        None
    }
}

pub fn start() {
    let ts = Tsens::new();
    crate::util::spawn(c"hw_mon", 3072, 2, move || {
        let ts = ts;
        let mut prev: Vec<(sys::TaskHandle_t, u32)> = Vec::new();
        loop {
            sample(&ts, &mut prev);
            std::thread::sleep(Duration::from_secs(5));
        }
    });
}

fn sample(ts: &Tsens, prev: &mut Vec<(sys::TaskHandle_t, u32)>) {
    let n = unsafe { sys::uxTaskGetNumberOfTasks() } as usize + 4;
    let mut tasks: Vec<sys::TaskStatus_t> = vec![Default::default(); n];
    let got = unsafe { sys::uxTaskGetSystemState(tasks.as_mut_ptr(), n as _, std::ptr::null_mut()) } as usize;
    tasks.truncate(got);

    let have_prev = !prev.is_empty();
    let mut delta: Vec<(String, u32)> = Vec::with_capacity(got);
    let (mut total, mut idle) = (0u64, 0u64);
    for t in &tasks {
        let name = cstr_ptr(t.pcTaskName).to_string();
        let d = prev.iter().find(|p| p.0 == t.xHandle).map(|p| t.ulRunTimeCounter.wrapping_sub(p.1)).unwrap_or(0);
        total += d as u64;
        if name.starts_with("IDLE") {
            idle += d as u64;
        }
        delta.push((name, d));
    }
    *prev = tasks.iter().map(|t| (t.xHandle, t.ulRunTimeCounter)).collect();

    let mut st = Stats::default();
    if have_prev && total > 0 {
        st.cpu_pct = Some(100.0 * (total - idle) as f32 / total as f32);
        delta.retain(|(n, d)| *d > 0 && !n.starts_with("IDLE"));
        delta.sort_by(|a, b| b.1.cmp(&a.1));
        st.top = delta.into_iter().take(TOP_TASKS).map(|(n, d)| (n, 100.0 * d as f32 / total as f32)).collect();
    }
    st.temp_c = ts.read();
    let mut g = STATS.lock().unwrap();
    if st.cpu_pct.is_none() {
        st.cpu_pct = g.as_ref().and_then(|s| s.cpu_pct); // first round has no previous sample to compare against
    }
    *g = Some(st);
}
