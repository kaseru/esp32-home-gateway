//! Relays, push buttons and inputs on plain GPIOs, with debouncing. On the ESP32-C3 also looks for sensors on the free
//! auto pins (devcfg::auto_eps): each becomes an endpoint when it is fitted and goes away when it is removed.

use esp_idf_svc::sys;
use zgw_core::devcfg::{Cfg, EpCfg, Io};
use zgw_core::fan::FanMode;
use zgw_core::ir::IrKey;
use zgw_core::wdev::{EpInfo, EpKind, EpState, Measure, SwitchCmd};

use crate::dht::{self, Dht};
use crate::dust::Dust;
use crate::fan::Fan;
use crate::gas::{Adc, Gas};
use crate::ir::Ir;
use crate::pms::Pms;
use crate::store::Store;

/// A level must stay this long to count (contact bounce)
const DEBOUNCE_MS: u64 = 50;
/// Look for auto sensors this often; a sensor must be there (or gone) this many times in a row to count
const PROBE_MS: u64 = 3_000;
const PROBES: u8 = 3;
const HOLD_SETUP_MS: u64 = 5_000;
const HOLD_FORGET_MS: u64 = 10_000;

pub(crate) fn out_init(pin: u8, high: bool) {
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

/// Something drives the pin. Motion sensors pull low firmly, but many drive high so weakly that the internal pull-down
/// wins: look for "high" with the pull-down just released. A free pin stays low then. Leaves both pulls off, so that a
/// weak high can be read.
fn driven(pin: u8) -> bool {
    let with = |pull, us| unsafe {
        sys::gpio_set_pull_mode(pin as i32, pull);
        sys::esp_rom_delay_us(us);
        sys::gpio_get_level(pin as i32) != 0
    };
    with(sys::gpio_pull_mode_t_GPIO_PULLDOWN_ONLY, 300);
    let high = with(sys::gpio_pull_mode_t_GPIO_FLOATING, 1000);
    let low = !high && !with(sys::gpio_pull_mode_t_GPIO_PULLUP_ONLY, 300);
    with(sys::gpio_pull_mode_t_GPIO_FLOATING, 300);
    high || low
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

    /// Auto pin, already set up by the probe
    fn probed(pin: u8) -> Self {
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
    Pms(Pms),
    Fan(Fan),
    /// None: could not start
    Ir(Option<Ir>),
    Dht(Dht),
    /// None: the pin has no ADC
    Gas(Option<Adc>, Gas),
}

struct Ep {
    ep: u8,
    pin: u8,
    info: EpKind,
    kind: Kind,
}

/// A place where a sensor may be fitted
struct Auto {
    cfg: EpCfg,
    found: bool,
    /// Probes in a row that disagree with `found`
    votes: u8,
    /// Gas only, kept here while no sensor is fitted
    adc: Option<Adc>,
}

pub enum Event {
    /// Endpoint state changed locally (button press, input change): report it
    Changed(u8),
    /// Sensors were fitted or removed
    Endpoints,
    Setup,
    Forget,
}

/// A DHT11 answers on the pin. It needs up to a second after power-on, so ask a few times.
fn dht_answers(pin: u8) -> bool {
    dht::init(pin);
    (0..3).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(1000));
        dht::read(pin).is_some()
    })
}

pub struct Ios {
    eps: Vec<Ep>,
    buttons: Vec<Button>,
    autos: Vec<Auto>,
    /// Names by GPIO
    names: Vec<(u8, String)>,
    next_probe: u64,
    /// Set when a relay changed by command or button: persisted after a short delay to spare flash writes
    dirty: Vec<u8>,
}

impl Ios {
    pub fn new(cfg: &Cfg, st: &Store) -> Self {
        let mut eps = Vec::new();
        let mut buttons = Vec::new();
        for e in &cfg.eps {
            let mut kind = e.kind;
            match e.io {
                Io::Relay { pin, on_low, button } => {
                    let on = st.relay(e.ep).unwrap_or(false);
                    out_init(pin, on != on_low);
                    eps.push(Ep { ep: e.ep, pin: e.io.pin(), info: kind, kind: Kind::Relay { pin, on_low, on } });
                    if let Some(b) = button {
                        buttons.push(Button { d: Debounce::new(b), ep: Some(e.ep), pressed_at: None });
                    }
                }
                Io::Dust { pin } => {
                    // The dust sensor may have been swapped for a DHT11 on the same pin
                    let k = if !cfg.no_auto && dht_answers(pin) {
                        log::info!(target: "IO", "GPIO {pin} is set to dust, but a DHT11 answers there: using it");
                        kind = EpKind::Climate;
                        Kind::Dht(Dht::new(pin))
                    } else {
                        Kind::Dust(Dust::new(pin))
                    };
                    eps.push(Ep { ep: e.ep, pin: e.io.pin(), info: kind, kind: k });
                }
                Io::Pms { pin, tx } => eps.push(Ep { ep: e.ep, pin, info: kind, kind: Kind::Pms(Pms::new(pin, tx)) }),
                Io::Fan { pin, power } => {
                    let mode = st.fan(e.ep).unwrap_or(FanMode::Off);
                    eps.push(Ep { ep: e.ep, pin, info: kind, kind: Kind::Fan(Fan::new(pin, power, mode)) });
                }
                Io::Ir { pin } => eps.push(Ep { ep: e.ep, pin, info: kind, kind: Kind::Ir(Ir::new(pin)) }),
                Io::Dht { pin } => eps.push(Ep { ep: e.ep, pin: e.io.pin(), info: kind, kind: Kind::Dht(Dht::new(pin)) }),
                Io::Gas { pin } => {
                    eps.push(Ep { ep: e.ep, pin: e.io.pin(), info: kind, kind: Kind::Gas(Adc::new(pin), Gas::new(crate::now_ms(), st)) });
                }
                Io::Input { pin, active_low } => {
                    eps.push(Ep { ep: e.ep, pin: e.io.pin(), info: kind, kind: Kind::Input { d: Debounce::new(pin), active_low } });
                }
            }
        }
        let boot = crate::boot_pin();
        let used = cfg.eps.iter().any(|e| match e.io {
            Io::Relay { pin, button, .. } => pin == boot || button == Some(boot),
            Io::Fan { pin, power } => pin == boot || power == Some(boot),
            _ => e.io.pin() == boot,
        });
        if !used {
            buttons.push(Button { d: Debounce::new(boot), ep: None, pressed_at: None });
        }
        // A second user of the ADC unit would fail: a gas sensor in the setup takes the place of the auto one
        let has_gas = cfg.eps.iter().any(|e| matches!(e.io, Io::Gas { .. }));
        let mut autos = Vec::new();
        if crate::chip() == "ESP32C3" {
            for c in cfg.auto_eps() {
                let adc = match c.io {
                    Io::Gas { .. } if has_gas => continue,
                    Io::Gas { pin } => match Adc::new(pin) {
                        Some(a) => Some(a),
                        None => continue,
                    },
                    Io::Dht { pin } => {
                        dht::init(pin);
                        None
                    }
                    _ => {
                        in_init(c.io.pin());
                        None
                    }
                };
                autos.push(Auto { cfg: c, found: false, votes: 0, adc });
            }
        }
        Self { eps, buttons, autos, names: cfg.names.clone(), next_probe: 0, dirty: Vec::new() }
    }

    pub fn ep_infos(&self) -> Vec<EpInfo> {
        let name = |pin| self.names.iter().find(|(p, _)| *p == pin).map(|(_, n)| n.clone()).unwrap_or_default();
        self.eps.iter().map(|e| EpInfo { ep: e.ep, kind: e.info, name: name(e.pin) }).collect()
    }

    /// What is on each GPIO in use and its state, for the setup page
    pub fn live(&self) -> Vec<(u8, EpKind, EpState)> {
        self.eps.iter().filter_map(|e| Some((e.pin, e.info, self.state(e.ep)?))).collect()
    }

    /// Look at every auto pin; true when a sensor was fitted or removed.
    fn probe(&mut self, now: u64, st: &Store) -> bool {
        let mut changed = false;
        for a in &mut self.autos {
            let at = self.eps.iter().position(|e| e.ep == a.cfg.ep);
            let pin = a.cfg.io.pin();
            // Whether it is there, and how many equal answers in a row it takes to believe that
            let (there, need) = match (&a.cfg.io, at.map(|i| &self.eps[i].kind)) {
                // In use: its own reads tell. An answer has a checksum, so one is enough
                (_, Some(Kind::Dht(d))) => (!d.lost(), 1),
                (Io::Dht { .. }, _) => (dht::read(pin).is_some(), 1),
                (_, Some(Kind::Gas(Some(adc), _))) => (adc.wired(), PROBES),
                (Io::Gas { .. }, _) => (a.adc.as_ref().is_some_and(Adc::wired), PROBES),
                _ => (driven(pin), PROBES),
            };
            a.votes = if there == a.found { 0 } else { a.votes + 1 };
            if a.votes < need {
                continue;
            }
            (a.votes, a.found, changed) = (0, there, true);
            let name = a.cfg.kind.as_str();
            log::info!(target: "IO", "Sensor {name} {} GPIO {pin}", if there { "found on" } else { "removed from" });
            if there {
                let kind = match a.cfg.io {
                    Io::Dht { pin } => Kind::Dht(Dht::new(pin)),
                    Io::Gas { .. } => Kind::Gas(a.adc.take(), Gas::new(now, st)),
                    _ => Kind::Input { d: Debounce::probed(pin), active_low: false },
                };
                self.eps.push(Ep { ep: a.cfg.ep, pin, info: a.cfg.kind, kind });
            } else if let Some(i) = at {
                if let Kind::Gas(adc, _) = self.eps.remove(i).kind {
                    a.adc = adc;
                    st.set_gas_clean(None); // the next one may be another module
                }
            }
        }
        // Same order whatever was fitted first: the gateway hides widgets by position
        self.eps.sort_by_key(|e| e.ep);
        changed
    }

    pub fn poll(&mut self, now: u64, st: &Store) -> Vec<Event> {
        let mut out = Vec::new();
        if now >= self.next_probe {
            self.next_probe = now + PROBE_MS;
            if self.probe(now, st) {
                out.push(Event::Endpoints);
            }
        }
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
        let pm25 = self.eps.iter().filter_map(|e| self.state(e.ep)?.pm25).reduce(f32::max);
        for e in &mut self.eps {
            let changed = match &mut e.kind {
                Kind::Input { d, active_low } => d.poll(now).is_some_and(|v| {
                    let on = if v != *active_low { "active" } else { "idle" };
                    log::info!(target: "IO", "{} on GPIO {}: {on}", e.info.as_str(), d.pin);
                    true
                }),
                Kind::Dust(d) => d.poll(now),
                Kind::Pms(d) => d.poll(now),
                Kind::Fan(f) => f.poll(now, pm25),
                Kind::Dht(d) => d.poll(now),
                Kind::Gas(adc, g) => adc.as_ref().is_some_and(|a| g.poll(a, now, st)),
                Kind::Relay { .. } | Kind::Ir(_) => false,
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

    /// Button or command for the fan; false if the endpoint is not a fan. The output follows at the next poll.
    pub fn fan(&mut self, ep: u8, cmd: SwitchCmd) -> bool {
        let Some(Kind::Fan(f)) = self.eps.iter_mut().find(|e| e.ep == ep).map(|e| &mut e.kind) else { return false };
        f.ctl.command(cmd, crate::now_ms());
        if !self.dirty.contains(&ep) {
            self.dirty.push(ep);
        }
        true
    }

    /// Send the signal of a remote control button; false when it did not go out.
    pub fn ir(&self, ep: u8, key: IrKey) -> bool {
        matches!(self.eps.iter().find(|e| e.ep == ep).map(|e| &e.kind), Some(Kind::Ir(Some(i))) if i.send(key))
    }

    /// Start or stop live measuring; false if the endpoint cannot do that.
    pub fn measure(&mut self, ep: u8, cmd: SwitchCmd) -> bool {
        let Some(Kind::Pms(d)) = self.eps.iter_mut().find(|e| e.ep == ep).map(|e| &mut e.kind) else { return false };
        let Some(mode) = d.ctl.mode() else { return false };
        d.ctl.live(crate::now_ms(), cmd.apply(mode != Measure::Idle));
        true
    }

    /// Save changed relay states and fan modes (restored after a power cut).
    pub fn persist(&mut self, st: &Store) {
        for ep in std::mem::take(&mut self.dirty) {
            if let Some(on) = self.relay(ep) {
                st.set_relay(ep, on);
            } else if let Some(m) = self.state(ep).and_then(|s| s.mode) {
                st.set_fan(ep, m);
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
            Kind::Ir(_) => {}
            Kind::Fan(f) => {
                (s.on, s.mode, s.speed) = (Some(f.ctl.mode != FanMode::Off), Some(f.ctl.mode), Some(f.ctl.speed()));
            }
            Kind::Pms(d) => {
                [s.pm1, s.pm25, s.pm10] = d.ctl.value.map_or([None; 3], |v| v.map(Some));
                s.measure = d.ctl.mode();
            }
            Kind::Dht(d) => (s.temperature, s.humidity) = d.value.unzip(),
            Kind::Gas(_, g) => s.active = g.g.active,
        }
        Some(s)
    }
}
