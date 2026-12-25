//! Relays, push buttons and inputs on plain GPIOs, with debouncing.

use esp_idf_svc::sys;
use zgw_core::devcfg::{Cfg, Io};
use zgw_core::wdev::{EpKind, EpState};

use crate::dust::Dust;
use crate::store::Store;

/// A level must stay this long to count (contact bounce)
const DEBOUNCE_MS: u64 = 50;
const HOLD_SETUP_MS: u64 = 5_000;
const HOLD_FORGET_MS: u64 = 10_000;

fn out_init(pin: u8, high: bool) {
    unsafe {
        sys::gpio_reset_pin(pin as i32);
        sys::gpio_set_direction(pin as i32, sys::gpio_mode_t_GPIO_MODE_OUTPUT);
        sys::gpio_set_level(pin as i32, high as u32);
    }
}

fn in_init(pin: u8) {
    unsafe {
        sys::gpio_reset_pin(pin as i32);
        sys::gpio_set_direction(pin as i32, sys::gpio_mode_t_GPIO_MODE_INPUT);
        sys::gpio_set_pull_mode(pin as i32, sys::gpio_pull_mode_t_GPIO_PULLUP_ONLY);
    }
}

fn read(pin: u8) -> bool {
    unsafe { sys::gpio_get_level(pin as i32) != 0 }
}

struct Debounce {
    pin: u8,
    raw: bool,
    stable: bool,
    since: u64,
}

impl Debounce {
    fn new(pin: u8) -> Self {
        in_init(pin);
        let v = read(pin);
        Self { pin, raw: v, stable: v, since: 0 }
    }

    /// New stable level, if it just changed
    fn poll(&mut self, now: u64) -> Option<bool> {
        let v = read(self.pin);
        if v != self.raw {
            self.raw = v;
            self.since = now;
            None
        } else if v != self.stable && now - self.since >= DEBOUNCE_MS {
            self.stable = v;
            Some(v)
        } else {
            None
        }
    }
}

/// Push button to GND: a short press toggles its relay (if any), long holds go to setup / forget the gateway.
struct Button {
    d: Debounce,
    ep: Option<u8>,
    pressed_at: Option<u64>,
}

enum Kind {
    Relay { pin: u8, on_low: bool, on: bool },
    Input { d: Debounce, active_low: bool },
    Dust(Dust),
}

struct Ep {
    ep: u8,
    kind: Kind,
}

pub enum Event {
    /// Endpoint state changed locally (button press, input change): report it
    Changed(u8),
    Setup,
    Forget,
}

pub struct Ios {
    eps: Vec<Ep>,
    buttons: Vec<Button>,
    /// Set when a relay changed by command or button: persisted after a short delay to spare flash writes
    dirty: Vec<u8>,
}

impl Ios {
    pub fn new(cfg: &Cfg, st: &Store) -> Self {
        let mut eps = Vec::new();
        let mut buttons = Vec::new();
        for e in &cfg.eps {
            match e.io {
                Io::Relay { pin, on_low, button } => {
                    let on = st.relay(e.ep).unwrap_or(false);
                    out_init(pin, on != on_low);
                    eps.push(Ep { ep: e.ep, kind: Kind::Relay { pin, on_low, on } });
                    if let Some(b) = button {
                        buttons.push(Button { d: Debounce::new(b), ep: Some(e.ep), pressed_at: None });
                    }
                }
                Io::Dust { pin } => eps.push(Ep { ep: e.ep, kind: Kind::Dust(Dust::new(pin)) }),
                Io::Input { pin, active_low } => {
                    eps.push(Ep { ep: e.ep, kind: Kind::Input { d: Debounce::new(pin), active_low } });
                }
            }
        }
        let boot = crate::boot_pin();
        let used = cfg.eps.iter().any(|e| match e.io {
            Io::Relay { pin, button, .. } => pin == boot || button == Some(boot),
            Io::Input { pin, .. } | Io::Dust { pin } => pin == boot,
        });
        if !used {
            buttons.push(Button { d: Debounce::new(boot), ep: None, pressed_at: None });
        }
        Self { eps, buttons, dirty: Vec::new() }
    }

    pub fn poll(&mut self, now: u64) -> Vec<Event> {
        let mut out = Vec::new();
        let mut toggles = Vec::new();
        for b in &mut self.buttons {
            match b.d.poll(now) {
                Some(false) => b.pressed_at = Some(now),
                Some(true) => {
                    if let Some(t) = b.pressed_at.take() {
                        let held = now - t;
                        if held >= HOLD_FORGET_MS {
                            out.push(Event::Forget);
                        } else if held >= HOLD_SETUP_MS {
                            out.push(Event::Setup);
                        } else if let Some(ep) = b.ep {
                            toggles.push(ep);
                        }
                    }
                }
                _ => {}
            }
        }
        for ep in toggles {
            let on = self.relay(ep).unwrap_or(false);
            self.set_relay(ep, !on);
            out.push(Event::Changed(ep));
        }
        for e in &mut self.eps {
            let changed = match &mut e.kind {
                Kind::Input { d, .. } => d.poll(now).is_some(),
                Kind::Dust(d) => d.poll(now),
                Kind::Relay { .. } => false,
            };
            if changed {
                out.push(Event::Changed(e.ep));
            }
        }
        out
    }

    pub fn relay(&self, ep: u8) -> Option<bool> {
        self.eps.iter().find(|e| e.ep == ep).and_then(|e| match e.kind {
            Kind::Relay { on, .. } => Some(on),
            _ => None,
        })
    }

    /// Switch a relay; false if the endpoint is not a relay.
    pub fn set_relay(&mut self, ep: u8, want: bool) -> bool {
        let Some(e) = self.eps.iter_mut().find(|e| e.ep == ep) else { return false };
        let Kind::Relay { pin, on_low, on } = &mut e.kind else { return false };
        *on = want;
        unsafe { sys::gpio_set_level(*pin as i32, (want != *on_low) as u32) };
        if !self.dirty.contains(&ep) {
            self.dirty.push(ep);
        }
        true
    }

    /// Save changed relay states (restored after a power cut).
    pub fn persist(&mut self, st: &Store) {
        for ep in std::mem::take(&mut self.dirty) {
            if let Some(on) = self.relay(ep) {
                st.set_relay(ep, on);
            }
        }
    }

    pub fn state(&self, ep: u8) -> Option<EpState> {
        let e = self.eps.iter().find(|e| e.ep == ep)?;
        let mut s = EpState::new(ep);
        match &e.kind {
            Kind::Relay { on, .. } => s.on = Some(*on),
            Kind::Input { d, active_low } => s.active = Some(d.stable != *active_low),
            Kind::Dust(d) => s.pm25 = d.value,
        }
        Some(s)
    }

    pub fn is_relay(&self, ep: u8, kind: EpKind) -> bool {
        kind == EpKind::Switch && self.relay(ep).is_some()
    }
}
