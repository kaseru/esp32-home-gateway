//! Wi-Fi devices: self-made ESP32 boards (C3, C6, S3…) that join the gateway over the home WiFi and show up as things
//! next to the Zigbee devices. Protocol for board authors: docs/WIFI_DEVICE_PROTOCOL.md.
//!
//! Shared by the gateway and the board firmware: message format, HMAC, sequence and session checks, the stored board
//! record, the online decision. Nothing here touches sockets or timers.
//!
//! A datagram is one JSON object on a single line. Once paired, a newline and 32 hex digits follow: the first 16 bytes
//! of HMAC-SHA256(device key, the JSON bytes exactly as sent).

use serde_json::{json, Map, Value};

use crate::api::Kind;
use crate::fan::FanMode;
use crate::ir::IrKey;
use crate::ias;

/// UDP port the gateway listens on
pub const PORT: u16 = 47800;
pub const MAX_DATAGRAM: usize = 1024;
/// Boards remembered by the gateway
pub const MAX_BOARDS: usize = 16;
/// Endpoints (relays, inputs, sensors) per board
pub const MAX_EPS: usize = 8;
pub const KEY_LEN: usize = 32;
pub const TAG_LEN: usize = 16;
/// A board with no authentic packet for this long is offline
pub const OFFLINE_US: i64 = 90_000_000;
/// The board sends the state of every endpoint this often
pub const HEARTBEAT_MS: u64 = 30_000;
/// `state` and `cmd` are sent again this often until acknowledged, at most RESENDS more times
pub const RESEND_MS: u64 = 300;
pub const RESENDS: u8 = 3;
/// A command not answered within this time fails
pub const CMD_TIMEOUT_MS: u64 = 3000;
/// An unpaired board says hello this often
pub const HELLO_MS: u64 = 2000;
/// "Add Wi-Fi device" window on the gateway web
pub const PAIR_WINDOW_S: u32 = 120;
/// A paired board that sent this many hellos without an authentic answer accepts a new key (the gateway forgot it)
pub const ORPHAN_HELLOS: u32 = 5;

// ---------- SHA-256 / HMAC ----------
const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01,
    0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc,
    0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147,
    0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08,
    0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208,
    0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

struct Sha256 {
    h: [u32; 8],
    buf: [u8; 64],
    n: usize,
    len: u64,
}

impl Sha256 {
    fn new() -> Self {
        Self {
            h: [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19],
            buf: [0; 64],
            n: 0,
            len: 0,
        }
    }

    fn block(&mut self) {
        let mut w = [0u32; 64];
        for (i, c) in self.buf.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([c[0], c[1], c[2], c[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = h.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (x, y) in self.h.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *x = x.wrapping_add(y);
        }
    }

    fn update(&mut self, data: &[u8]) {
        for &byte in data {
            self.buf[self.n] = byte;
            self.n += 1;
            if self.n == 64 {
                self.block();
                self.n = 0;
            }
        }
        self.len += data.len() as u64;
    }

    fn finish(mut self) -> [u8; 32] {
        let bits = self.len * 8;
        self.update(&[0x80]);
        while self.n != 56 {
            self.update(&[0]);
        }
        self.update(&bits.to_be_bytes());
        let mut out = [0u8; 32];
        for (i, v) in self.h.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&v.to_be_bytes());
        }
        out
    }
}

pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut s = Sha256::new();
    s.update(data);
    s.finish()
}

pub fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        k[..32].copy_from_slice(&sha256(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut inner = Sha256::new();
    inner.update(&k.map(|b| b ^ 0x36));
    inner.update(msg);
    let inner = inner.finish();
    let mut outer = Sha256::new();
    outer.update(&k.map(|b| b ^ 0x5c));
    outer.update(&inner);
    outer.finish()
}

/// Authentication tag of a message: the first 16 bytes of HMAC-SHA256(key, body).
pub fn tag(key: &[u8; KEY_LEN], body: &str) -> [u8; TAG_LEN] {
    let mut t = [0u8; TAG_LEN];
    t.copy_from_slice(&hmac_sha256(key, body.as_bytes())[..TAG_LEN]);
    t
}

fn tag_ok(key: &[u8; KEY_LEN], body: &str, got: &[u8; TAG_LEN]) -> bool {
    // Constant time: do not tell an attacker how many bytes matched
    tag(key, body).iter().zip(got).fold(0u8, |acc, (a, b)| acc | (a ^ b)) == 0
}

// ---------- Hex ----------
pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn unhex<const N: usize>(s: &str) -> Option<[u8; N]> {
    if s.len() != N * 2 || !s.is_ascii() {
        return None;
    }
    let mut out = [0u8; N];
    for (i, o) in out.iter_mut().enumerate() {
        *o = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

/// "aa:bb:cc:dd:ee:ff" for the UI.
pub fn mac_str(m: &[u8; 6]) -> String {
    m.iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(":")
}

/// The board's IEEE-style address (little-endian like Zigbee addresses): its WiFi MAC widened to EUI-64 with ff:fe in
/// the middle, so its thing ids look like Zigbee ones (`a0b1c2fffed3e4f5-1`).
pub fn ieee_of(mac: &[u8; 6]) -> [u8; 8] {
    let be = [mac[0], mac[1], mac[2], 0xff, 0xfe, mac[3], mac[4], mac[5]];
    let mut le = be;
    le.reverse();
    le
}

/// Inverse of `ieee_of`; None for an address that is not a widened MAC (a Zigbee device).
pub fn mac_of(ieee: &[u8; 8]) -> Option<[u8; 6]> {
    let mut be = *ieee;
    be.reverse();
    (be[3] == 0xff && be[4] == 0xfe).then(|| [be[0], be[1], be[2], be[5], be[6], be[7]])
}

// ---------- Datagram ----------
/// Datagram bytes: the body, plus "\n" + tag when a key is given.
pub fn seal(body: &str, key: Option<&[u8; KEY_LEN]>) -> String {
    match key {
        Some(k) => format!("{body}\n{}", hex(&tag(k, body))),
        None => body.to_string(),
    }
}

/// Split a datagram into its JSON body and its tag (None if it has none).
pub fn open(d: &[u8]) -> Option<(&str, Option<[u8; TAG_LEN]>)> {
    let s = std::str::from_utf8(d).ok()?;
    match s.rsplit_once('\n') {
        Some((body, t)) => Some((body, Some(unhex::<TAG_LEN>(t.trim_end())?))),
        None => Some((s.trim_end(), None)),
    }
}

// ---------- Endpoints ----------
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EpKind {
    /// Relay: on / off / toggle
    Switch,
    /// Input reporting active / inactive: door contact, water probe, motion…
    Alarm(ias::Kind),
    /// Temperature / humidity sensor
    Climate,
    /// Fine dust (PM2.5) sensor
    Dust,
    /// Fan with speeds: off, low, medium, high, auto
    Fan,
    /// Infrared remote control: sends only, has no state
    Ir,
}

impl EpKind {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "switch" => Some(Self::Switch),
            "climate" => Some(Self::Climate),
            "dust" => Some(Self::Dust),
            "fan" => Some(Self::Fan),
            "ir" => Some(Self::Ir),
            _ => ias::Kind::parse(s).map(Self::Alarm),
        }
    }

    pub fn as_str(self) -> &'static str {
        self.api().as_str()
    }

    /// Kind of the thing in the external API
    pub fn api(self) -> Kind {
        match self {
            Self::Switch => Kind::Switch,
            Self::Alarm(k) => Kind::Alarm(k),
            Self::Climate => Kind::Climate,
            Self::Dust => Kind::Dust,
            Self::Fan => Kind::Fan,
            Self::Ir => Kind::Ir,
        }
    }

    fn code(self) -> u8 {
        match self {
            Self::Switch => 0,
            Self::Climate => 1,
            Self::Dust => 2,
            Self::Fan => 3,
            Self::Ir => 4,
            Self::Alarm(k) => 0x10 + ias::Kind::ALL.iter().position(|&x| x == k).unwrap_or(7) as u8,
        }
    }

    fn from_code(c: u8) -> Option<Self> {
        match c {
            0 => Some(Self::Switch),
            1 => Some(Self::Climate),
            2 => Some(Self::Dust),
            3 => Some(Self::Fan),
            4 => Some(Self::Ir),
            0x10..=0x17 => Some(Self::Alarm(ias::Kind::ALL[(c - 0x10) as usize])),
            _ => None,
        }
    }
}

/// Longest endpoint name, in bytes
pub const EP_NAME_MAX: usize = 48;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EpInfo {
    pub ep: u8,
    pub kind: EpKind,
    /// Name given on the board's setup page ("" = none)
    pub name: String,
}

/// What a dust sensor that rests between readings is doing
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Measure {
    /// A reading now and then
    Idle,
    /// Live measuring was asked for, the sensor is starting
    Warmup,
    /// Live: a new reading every few seconds
    Live,
}

impl Measure {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Warmup => "warmup",
            Self::Live => "live",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        [Self::Idle, Self::Warmup, Self::Live].into_iter().find(|m| m.as_str() == s)
    }
}

/// Last reported state of one endpoint; fields the board did not send stay None.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct EpState {
    pub ep: u8,
    /// Switch: relay on. Fan: turning
    pub on: Option<bool>,
    /// Alarm input: triggered (door open, water, motion…)
    pub active: Option<bool>,
    pub tamper: Option<bool>,
    pub battery_low: Option<bool>,
    /// Climate: °C and % RH
    pub temperature: Option<f32>,
    pub humidity: Option<f32>,
    /// Dust: PM2.5 in µg/m³, and PM1.0 / PM10 from sensors that measure them
    pub pm25: Option<f32>,
    pub pm1: Option<f32>,
    pub pm10: Option<f32>,
    /// Dust: only from sensors that can measure live on request (command on / off)
    pub measure: Option<Measure>,
    /// Fan: chosen mode, and its speed now in %
    pub mode: Option<FanMode>,
    pub speed: Option<u8>,
}

impl EpState {
    pub fn new(ep: u8) -> Self {
        Self { ep, ..Default::default() }
    }

    /// Take every field the new report has. A dust report without a value means the sensor gives no reading any more.
    pub fn merge(&mut self, n: &EpState, kind: EpKind) {
        if kind == EpKind::Dust {
            (self.pm25, self.pm1, self.pm10, self.measure) = (n.pm25, n.pm1, n.pm10, n.measure);
        }
        macro_rules! take {
            ($($f:ident),*) => { $( if n.$f.is_some() { self.$f = n.$f; } )* };
        }
        take!(on, active, tamper, battery_low, temperature, humidity, mode, speed);
    }

    fn to_json(self) -> Value {
        let mut m = Map::new();
        m.insert("ep".into(), self.ep.into());
        let mut put = |k: &str, v: Option<Value>| {
            if let Some(v) = v {
                m.insert(k.into(), v);
            }
        };
        put("on", self.on.map(Value::from));
        put("active", self.active.map(Value::from));
        put("tamper", self.tamper.map(Value::from));
        put("battery_low", self.battery_low.map(Value::from));
        put("temperature", self.temperature.map(|x| Value::from((x as f64 * 100.0).round() / 100.0)));
        put("humidity", self.humidity.map(|x| Value::from((x as f64 * 10.0).round() / 10.0)));
        for (k, v) in [("pm25", self.pm25), ("pm1", self.pm1), ("pm10", self.pm10)] {
            put(k, v.map(|x| Value::from((x as f64 * 10.0).round() / 10.0)));
        }
        put("measure", self.measure.map(|x| x.as_str().into()));
        put("mode", self.mode.map(|x| x.as_str().into()));
        put("speed", self.speed.map(Value::from));
        Value::Object(m)
    }

    fn from_json(v: &Value) -> Option<Self> {
        let ep = v.get("ep")?.as_u64().filter(|e| (1..=240).contains(e))? as u8;
        let b = |k: &str| v.get(k).and_then(Value::as_bool);
        let f = |k: &str| v.get(k).and_then(Value::as_f64).filter(|x| x.is_finite()).map(|x| x as f32);
        Some(Self {
            ep,
            on: b("on"),
            active: b("active"),
            tamper: b("tamper"),
            battery_low: b("battery_low"),
            temperature: f("temperature"),
            humidity: f("humidity"),
            pm25: f("pm25").filter(|x| *x >= 0.0),
            pm1: f("pm1").filter(|x| *x >= 0.0),
            pm10: f("pm10").filter(|x| *x >= 0.0),
            measure: v.get("measure").and_then(Value::as_str).and_then(Measure::parse),
            mode: v.get("mode").and_then(Value::as_str).and_then(FanMode::parse),
            speed: v.get("speed").and_then(Value::as_u64).filter(|x| *x <= 100).map(|x| x as u8),
        })
    }
}

/// Hardware status of the board itself, sent with the heartbeat; fields the board did not send stay None.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Hw {
    /// Chip temperature, °C
    pub temp: Option<f32>,
    /// WiFi signal, dBm
    pub rssi: Option<i8>,
    /// Seconds since boot
    pub up: Option<u32>,
    /// Free and total RAM, bytes
    pub heap: Option<u32>,
    pub heap_total: Option<u32>,
    /// Why the board last started, in the words of `reset_reason_str`
    pub reset: Option<String>,
}

impl Hw {
    fn to_json(&self) -> Value {
        let mut m = Map::new();
        let mut put = |k: &str, v: Option<Value>| {
            if let Some(v) = v {
                m.insert(k.into(), v);
            }
        };
        put("temp", self.temp.map(|x| Value::from((x as f64 * 10.0).round() / 10.0)));
        put("rssi", self.rssi.map(Value::from));
        put("up", self.up.map(Value::from));
        put("heap", self.heap.map(Value::from));
        put("heap_total", self.heap_total.map(Value::from));
        put("reset", self.reset.as_deref().map(Value::from));
        Value::Object(m)
    }

    fn from_json(v: &Value) -> Option<Self> {
        v.as_object()?;
        Some(Self {
            temp: v.get("temp").and_then(Value::as_f64).filter(|x| (-60.0..=200.0).contains(x)).map(|x| x as f32),
            rssi: v.get("rssi").and_then(Value::as_i64).and_then(|x| i8::try_from(x).ok()).filter(|x| *x < 0),
            up: ju32(v, "up"),
            heap: ju32(v, "heap"),
            heap_total: ju32(v, "heap_total"),
            reset: v.get("reset").and_then(Value::as_str).map(|s| trunc(s, 31)),
        })
    }
}

// ---------- Messages ----------
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwitchCmd {
    On,
    Off,
    Toggle,
    /// Fans only; "off" parses as Off
    Fan(FanMode),
    /// Button of an infrared remote control
    Ir(IrKey),
}

impl SwitchCmd {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "on" => Some(Self::On),
            "off" => Some(Self::Off),
            "toggle" => Some(Self::Toggle),
            _ => FanMode::parse(s).map(Self::Fan).or_else(|| IrKey::parse(s).map(Self::Ir)),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::On => "on",
            Self::Off => "off",
            Self::Toggle => "toggle",
            Self::Fan(m) => m.as_str(),
            Self::Ir(k) => k.as_str(),
        }
    }

    /// An endpoint of this kind takes the command (dust: only sensors that can measure live)
    pub fn fits(self, kind: EpKind) -> bool {
        match kind {
            EpKind::Ir => matches!(self, Self::Ir(_)),
            EpKind::Fan => !matches!(self, Self::Ir(_)),
            EpKind::Switch | EpKind::Dust => !matches!(self, Self::Fan(_) | Self::Ir(_)),
            _ => false,
        }
    }

    /// New relay state from the current one
    pub fn apply(self, on: bool) -> bool {
        match self {
            Self::On => true,
            Self::Off => false,
            Self::Toggle => !on,
            Self::Fan(m) => m != FanMode::Off,
            Self::Ir(_) => on,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Hello {
    /// The board's WiFi MAC
    pub dev: [u8; 6],
    pub s: u32,
    pub n: u32,
    pub model: String,
    pub fw: String,
    /// Endpoints of a kind this gateway knows (others are left out)
    pub eps: Vec<EpInfo>,
}

/// `s`: session id (chosen by the board at each hello), `n`: sequence number of the sender in that session.
#[derive(Debug, Clone, PartialEq)]
pub enum Msg {
    // Board → gateway
    Hello(Hello),
    State { dev: [u8; 6], s: u32, n: u32, st: Vec<EpState>, hw: Option<Hw> },
    Result { dev: [u8; 6], s: u32, n: u32, c: u32, ok: bool, error: Option<String> },
    // Gateway → board
    Welcome { s: u32, n: u32, key: Option<[u8; KEY_LEN]> },
    Ack { s: u32, n: u32, ack: u32 },
    Cmd { s: u32, n: u32, c: u32, ep: u8, cmd: SwitchCmd },
    Bye { s: u32, n: u32 },
    /// "I have no session with you, say hello" (not authenticated: it only makes the board say hello sooner)
    Rehello,
}

fn ju32(v: &Value, k: &str) -> Option<u32> {
    v.get(k)?.as_u64().and_then(|x| u32::try_from(x).ok())
}

fn jdev(v: &Value) -> Option<[u8; 6]> {
    unhex::<6>(v.get("dev")?.as_str()?)
}

fn jstr(v: &Value, k: &str, max: usize) -> String {
    trunc(v.get(k).and_then(Value::as_str).unwrap_or(""), max)
}

/// At most `max` bytes, cut on a character boundary.
fn trunc(s: &str, max: usize) -> String {
    let mut end = s.len().min(max);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_string()
}

impl Msg {
    pub fn parse(body: &str) -> Option<Self> {
        let v: Value = serde_json::from_str(body).ok()?;
        let s = || ju32(&v, "s");
        let n = || ju32(&v, "n");
        Some(match v.get("t")?.as_str()? {
            "hello" => {
                let mut eps: Vec<EpInfo> = Vec::new();
                for e in v.get("eps").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]) {
                    let ep = e.get("ep").and_then(Value::as_u64).filter(|x| (1..=240).contains(x));
                    let kind = e.get("kind").and_then(Value::as_str).and_then(EpKind::parse);
                    if let (Some(ep), Some(kind)) = (ep, kind) {
                        if !eps.iter().any(|x| x.ep == ep as u8) && eps.len() < MAX_EPS {
                            eps.push(EpInfo { ep: ep as u8, kind, name: jstr(e, "name", EP_NAME_MAX) });
                        }
                    }
                }
                Msg::Hello(Hello {
                    dev: jdev(&v)?,
                    s: s()?,
                    n: n()?,
                    model: jstr(&v, "model", 31),
                    fw: jstr(&v, "fw", 31),
                    eps,
                })
            }
            "state" => Msg::State {
                dev: jdev(&v)?,
                s: s()?,
                n: n()?,
                st: v.get("st")?.as_array()?.iter().filter_map(EpState::from_json).take(MAX_EPS).collect(),
                hw: v.get("hw").and_then(Hw::from_json),
            },
            "result" => Msg::Result {
                dev: jdev(&v)?,
                s: s()?,
                n: n()?,
                c: ju32(&v, "c")?,
                ok: v.get("ok")?.as_bool()?,
                error: v.get("error").and_then(Value::as_str).map(|e| trunc(e, 63)),
            },
            "welcome" => Msg::Welcome {
                s: s()?,
                n: n()?,
                key: match v.get("key") {
                    None => None,
                    Some(k) => Some(unhex::<KEY_LEN>(k.as_str()?)?),
                },
            },
            "ack" => Msg::Ack { s: s()?, n: n()?, ack: ju32(&v, "ack")? },
            "cmd" => Msg::Cmd {
                s: s()?,
                n: n()?,
                c: ju32(&v, "c")?,
                ep: v.get("ep")?.as_u64().filter(|x| (1..=240).contains(x))? as u8,
                cmd: SwitchCmd::parse(v.get("cmd")?.as_str()?)?,
            },
            "bye" => Msg::Bye { s: s()?, n: n()? },
            "rehello" => Msg::Rehello,
            _ => return None,
        })
    }

    /// JSON body, on one line.
    pub fn to_json(&self) -> String {
        let v = match self {
            Msg::Hello(h) => json!({
                "t": "hello", "dev": hex(&h.dev), "s": h.s, "n": h.n, "model": h.model, "fw": h.fw,
                "eps": h.eps.iter().map(|e| {
                    let mut v = json!({ "ep": e.ep, "kind": e.kind.as_str() });
                    if !e.name.is_empty() {
                        v["name"] = e.name.as_str().into();
                    }
                    v
                }).collect::<Vec<_>>(),
            }),
            Msg::State { dev, s, n, st, hw } => {
                let st: Vec<Value> = st.iter().map(|x| x.to_json()).collect();
                let mut v = json!({ "t": "state", "dev": hex(dev), "s": s, "n": n, "st": st });
                if let Some(h) = hw {
                    v["hw"] = h.to_json();
                }
                v
            }
            Msg::Result { dev, s, n, c, ok, error } => {
                let mut v = json!({ "t": "result", "dev": hex(dev), "s": s, "n": n, "c": c, "ok": ok });
                if let Some(e) = error {
                    v["error"] = e.as_str().into();
                }
                v
            }
            Msg::Welcome { s, n, key } => {
                let mut v = json!({ "t": "welcome", "s": s, "n": n });
                if let Some(k) = key {
                    v["key"] = hex(k).into();
                }
                v
            }
            Msg::Ack { s, n, ack } => json!({ "t": "ack", "s": s, "n": n, "ack": ack }),
            Msg::Cmd { s, n, c, ep, cmd } => json!({ "t": "cmd", "s": s, "n": n, "c": c, "ep": ep, "cmd": cmd.as_str() }),
            Msg::Bye { s, n } => json!({ "t": "bye", "s": s, "n": n }),
            Msg::Rehello => json!({ "t": "rehello" }),
        };
        v.to_string()
    }

    /// Board that sent it (board → gateway messages only)
    pub fn dev(&self) -> Option<[u8; 6]> {
        match self {
            Msg::Hello(h) => Some(h.dev),
            Msg::State { dev, .. } | Msg::Result { dev, .. } => Some(*dev),
            _ => None,
        }
    }

    /// (session, sequence number)
    pub fn sn(&self) -> Option<(u32, u32)> {
        match *self {
            Msg::Hello(ref h) => Some((h.s, h.n)),
            Msg::State { s, n, .. }
            | Msg::Result { s, n, .. }
            | Msg::Welcome { s, n, .. }
            | Msg::Ack { s, n, .. }
            | Msg::Cmd { s, n, .. }
            | Msg::Bye { s, n } => Some((s, n)),
            Msg::Rehello => None,
        }
    }
}

// ---------- Gateway side ----------
/// Runtime link with one paired board (not stored).
#[derive(Debug, Clone, Default)]
pub struct Link {
    /// Session of the last authentic hello; None until the board says hello after the gateway started
    pub session: Option<u32>,
    /// Highest sequence number accepted from the board in this session
    pub rx: u32,
    /// Sequence number of the gateway's last message in this session
    pub tx: u32,
    /// Time of the last authentic packet (µs since boot, 0 = none)
    pub seen_us: i64,
}

impl Link {
    pub fn next_n(&mut self) -> u32 {
        self.tx += 1;
        self.tx
    }

    pub fn online(&self, now_us: i64) -> bool {
        self.session.is_some() && self.seen_us != 0 && now_us - self.seen_us < OFFLINE_US
    }
}

#[derive(Debug, PartialEq)]
pub enum Incoming {
    /// Hello from a board the gateway cannot authenticate: unpaired, reset, or paired with a key the gateway lost.
    /// Listed on the web while the pairing window is open.
    Candidate(Hello),
    /// Authentic, in-sequence message from paired board `i`. A hello has already started its new session.
    Authentic(usize, Msg),
    /// Authentic but from a session the gateway does not have (gateway restarted): answer with `rehello`
    NoSession(usize),
    /// Dropped, with the reason for the log
    Dropped(&'static str),
}

/// Check a datagram received by the gateway. `macs[i]` / `keys[i]` / `links[i]` describe paired board `i`.
pub fn classify(macs: &[[u8; 6]], keys: &[[u8; KEY_LEN]], links: &mut [Link], d: &[u8], now_us: i64) -> Incoming {
    let Some((body, t)) = open(d) else { return Incoming::Dropped("not text or bad tag format") };
    let Some(m) = Msg::parse(body) else { return Incoming::Dropped("not a message") };
    let Some(dev) = m.dev() else { return Incoming::Dropped("not a message for the gateway") };
    let i = macs.iter().position(|x| *x == dev);
    let (s, n) = m.sn().unwrap_or((0, 0));
    if let Msg::Hello(h) = m {
        let (Some(i), Some(t)) = (i, t) else { return Incoming::Candidate(h) };
        if !tag_ok(&keys[i], body, &t) {
            return Incoming::Dropped("hello with a wrong key");
        }
        let l = &mut links[i];
        if l.session == Some(s) {
            if n <= l.rx {
                return Incoming::Dropped("replayed hello");
            }
        } else {
            l.session = Some(s);
            l.tx = 0;
        }
        l.rx = n;
        l.seen_us = now_us;
        return Incoming::Authentic(i, Msg::Hello(h));
    }
    let Some(i) = i else { return Incoming::Dropped("unknown board") };
    let Some(t) = t else { return Incoming::Dropped("no tag") };
    if !tag_ok(&keys[i], body, &t) {
        return Incoming::Dropped("wrong key");
    }
    let l = &mut links[i];
    if l.session != Some(s) {
        return Incoming::NoSession(i);
    }
    if n <= l.rx {
        return Incoming::Dropped("replayed");
    }
    l.rx = n;
    l.seen_us = now_us;
    Incoming::Authentic(i, m)
}

// ---------- Board side ----------
/// The board's view of its link with the gateway.
#[derive(Debug, Clone)]
pub struct BoardLink {
    pub dev: [u8; 6],
    pub key: Option<[u8; KEY_LEN]>,
    /// Current session (fresh random value at each `start`)
    pub s: u32,
    /// Own sequence number
    pub tx: u32,
    /// Highest sequence number accepted from the gateway
    pub rx: u32,
    /// Hellos sent since the last authentic packet from the gateway
    pub hellos: u32,
}

impl BoardLink {
    pub fn new(dev: [u8; 6], key: Option<[u8; KEY_LEN]>, session: u32) -> Self {
        Self { dev, key, s: session, tx: 0, rx: 0, hellos: 0 }
    }

    /// Start a new session (after boot or after losing the gateway); the next message must be a hello.
    pub fn start(&mut self, session: u32) {
        self.s = session;
        self.tx = 0;
        self.rx = 0;
    }

    pub fn next_n(&mut self) -> u32 {
        self.tx += 1;
        self.tx
    }

    /// Hello for this session, sealed. Counts it toward the orphan rule.
    pub fn hello(&mut self, model: &str, fw: &str, eps: &[EpInfo]) -> String {
        self.hellos += 1;
        let n = self.next_n();
        let h = Hello { dev: self.dev, s: self.s, n, model: model.into(), fw: fw.into(), eps: eps.to_vec() };
        seal(&Msg::Hello(h).to_json(), self.key.as_ref())
    }

    /// State of some endpoints, with the board's hardware status in heartbeats.
    pub fn state(&mut self, st: &[EpState], hw: Option<Hw>) -> (u32, String) {
        let n = self.next_n();
        (n, seal(&Msg::State { dev: self.dev, s: self.s, n, st: st.to_vec(), hw }.to_json(), self.key.as_ref()))
    }

    pub fn result(&mut self, c: u32, ok: bool, error: Option<&str>) -> String {
        let n = self.next_n();
        let m = Msg::Result { dev: self.dev, s: self.s, n, c, ok, error: error.map(str::to_string) };
        seal(&m.to_json(), self.key.as_ref())
    }

    /// May a `welcome` carrying a key replace ours? Yes when unpaired, or when the gateway stopped knowing us.
    pub fn takes_new_key(&self) -> bool {
        self.key.is_none() || self.hellos >= ORPHAN_HELLOS
    }

    /// Check a datagram from the gateway. A welcome with a key stores the key. Returns the message if it is for us.
    pub fn receive(&mut self, d: &[u8]) -> Option<Msg> {
        let (body, t) = open(d)?;
        let m = Msg::parse(body)?;
        if m == Msg::Rehello {
            return Some(m);
        }
        let (s, n) = m.sn()?;
        if m.dev().is_some() || s != self.s || n <= self.rx {
            return None;
        }
        let t = t?;
        let key = match m {
            Msg::Welcome { key: Some(k), .. } if self.takes_new_key() => k,
            _ => self.key?,
        };
        if !tag_ok(&key, body, &t) {
            return None;
        }
        self.key = Some(key);
        self.rx = n;
        self.hellos = 0;
        Some(m)
    }
}

// ---------- Stored record (gateway NVS) ----------
pub const BOARDS_VERSION: u8 = 1;

/// A paired board as the gateway stores it.
#[derive(Debug, Clone, PartialEq)]
pub struct Board {
    pub mac: [u8; 6],
    pub key: [u8; KEY_LEN],
    pub model: String,
    pub fw: String,
    /// Display name set on the web ("" = use the model)
    pub name: String,
    pub eps: Vec<EpInfo>,
    /// Widgets hidden on the Widgets page (bit = endpoint position)
    pub hidden: u16,
    /// Place on the Widgets page
    pub wpos: Option<u8>,
}

fn put_str(out: &mut Vec<u8>, s: &str) {
    let b = &s.as_bytes()[..s.len().min(63)];
    out.push(b.len() as u8);
    out.extend_from_slice(b);
}

/// [count] then per board: mac[6] key[32] hidden u16 LE, wpos (0xFF = none), model, fw, name (each: len u8 + UTF-8),
/// endpoint count, then (ep, kind code) pairs. After the last board, for each board: how many endpoints have a name, then
/// ep and name of each. Records written before endpoint names existed end before that part; older firmware ignores it.
pub fn encode_boards(boards: &[Board]) -> Vec<u8> {
    let mut out = vec![boards.len().min(MAX_BOARDS) as u8];
    for b in boards.iter().take(MAX_BOARDS) {
        out.extend_from_slice(&b.mac);
        out.extend_from_slice(&b.key);
        out.extend_from_slice(&b.hidden.to_le_bytes());
        out.push(b.wpos.unwrap_or(0xFF));
        put_str(&mut out, &b.model);
        put_str(&mut out, &b.fw);
        put_str(&mut out, &b.name);
        let eps = &b.eps[..b.eps.len().min(MAX_EPS)];
        out.push(eps.len() as u8);
        for e in eps {
            out.push(e.ep);
            out.push(e.kind.code());
        }
    }
    for b in boards.iter().take(MAX_BOARDS) {
        let named: Vec<&EpInfo> = b.eps.iter().take(MAX_EPS).filter(|e| !e.name.is_empty()).collect();
        out.push(named.len() as u8);
        for e in named {
            out.push(e.ep);
            put_str(&mut out, &e.name);
        }
    }
    out
}

pub fn decode_boards(b: &[u8]) -> Option<Vec<Board>> {
    let mut p = 0usize;
    let mut take = |n: usize| -> Option<&[u8]> {
        let s = b.get(p..p + n)?;
        p += n;
        Some(s)
    };
    let count = take(1)?[0] as usize;
    let mut out = Vec::new();
    for _ in 0..count.min(MAX_BOARDS) {
        let mac: [u8; 6] = take(6)?.try_into().ok()?;
        let key: [u8; KEY_LEN] = take(KEY_LEN)?.try_into().ok()?;
        let h = take(2)?;
        let hidden = u16::from_le_bytes([h[0], h[1]]);
        let wpos = Some(take(1)?[0]).filter(|&x| x != 0xFF);
        let mut s = || -> Option<String> {
            let n = take(1)?[0] as usize;
            Some(String::from_utf8_lossy(take(n)?).into_owned())
        };
        let (model, fw, name) = (s()?, s()?, s()?);
        let ne = take(1)?[0] as usize;
        let mut eps = Vec::new();
        for _ in 0..ne {
            let e = take(2)?;
            if let Some(kind) = EpKind::from_code(e[1]) {
                eps.push(EpInfo { ep: e[0], kind, name: String::new() });
            }
        }
        out.push(Board { mac, key, model, fw, name, eps, hidden, wpos });
    }
    if p == b.len() {
        return Some(out);
    }
    let mut take = |n: usize| -> Option<&[u8]> {
        let s = b.get(p..p + n)?;
        p += n;
        Some(s)
    };
    for board in &mut out {
        for _ in 0..take(1)?[0] {
            let h = take(2)?;
            let (ep, n) = (h[0], h[1] as usize);
            let name = String::from_utf8_lossy(take(n)?).into_owned();
            if let Some(e) = board.eps.iter_mut().find(|e| e.ep == ep) {
                e.name = name;
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(ep: u8, kind: EpKind) -> EpInfo {
        EpInfo { ep, kind, name: String::new() }
    }

    fn h(s: &str) -> String {
        s.to_string()
    }

    #[test]
    fn sha256_vectors() {
        assert_eq!(hex(&sha256(b"")), h("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"));
        assert_eq!(hex(&sha256(b"abc")), h("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"));
        assert_eq!(
            hex(&sha256(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq")),
            h("248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1")
        );
        assert_eq!(
            hex(&sha256(&[b'a'; 1000])),
            h("41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3")
        );
    }

    #[test]
    fn hmac_rfc4231() {
        // Test case 2
        assert_eq!(
            hex(&hmac_sha256(b"Jefe", b"what do ya want for nothing?")),
            h("5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843")
        );
        // Test case 6: key longer than a block
        assert_eq!(
            hex(&hmac_sha256(&[0xaa; 131], b"Test Using Larger Than Block-Size Key - Hash Key First")),
            h("60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54")
        );
    }

    /// The example in docs/WIFI_DEVICE_PROTOCOL.md: key 00 01 02 … 1f
    #[test]
    fn doc_example_tag() {
        let key: [u8; 32] = std::array::from_fn(|i| i as u8);
        let body = r#"{"dev":"a0b1c2d3e4f5","n":2,"s":305419896,"st":[{"ep":1,"on":true}],"t":"state"}"#;
        let m = Msg::State { dev: [0xa0, 0xb1, 0xc2, 0xd3, 0xe4, 0xf5], s: 305419896, n: 2, st: vec![EpState { on: Some(true), ..EpState::new(1) }], hw: None };
        assert_eq!(m.to_json(), body);
        assert_eq!(seal(body, Some(&key)), format!("{body}\n{}", hex(&tag(&key, body))));
        assert_eq!(hex(&tag(&key, body)), h("ed5503e6ff3c3e243388ac1768116a94"));
    }

    #[test]
    fn ids() {
        let mac = [0xa0, 0xb1, 0xc2, 0xd3, 0xe4, 0xf5];
        let ieee = ieee_of(&mac);
        assert_eq!(crate::api::thing_id(&ieee, 1), "a0b1c2fffed3e4f5-1");
        assert_eq!(crate::eui64::format(&ieee), "a0:b1:c2:ff:fe:d3:e4:f5");
        assert_eq!(mac_of(&ieee), Some(mac));
        assert_eq!(mac_of(&[1, 2, 3, 4, 5, 6, 7, 8]), None);
        assert_eq!(mac_str(&mac), "a0:b1:c2:d3:e4:f5");
    }

    fn hello(s: u32, n: u32) -> Msg {
        Msg::Hello(Hello {
            dev: [1, 2, 3, 4, 5, 6],
            s,
            n,
            model: "C3-RELAY".into(),
            fw: "0.1.0".into(),
            eps: vec![info(1, EpKind::Switch), info(2, EpKind::Alarm(ias::Kind::Contact))],
        })
    }

    #[test]
    fn messages_roundtrip() {
        let all = [
            hello(7, 1),
            Msg::State {
                dev: [1, 2, 3, 4, 5, 6],
                s: 7,
                n: 2,
                st: vec![
                    EpState { on: Some(false), ..EpState::new(1) },
                    EpState { temperature: Some(21.5), humidity: Some(55.0), ..EpState::new(3) },
                    EpState { pm25: Some(35.5), ..EpState::new(4) },
                    EpState { pm25: Some(139.0), pm1: Some(95.0), pm10: Some(164.0), measure: Some(Measure::Live), ..EpState::new(5) },
                ],
                hw: Some(Hw { temp: Some(48.5), rssi: Some(-61), up: Some(3600), heap: Some(150_000), ..Default::default() }),
            },
            Msg::Result { dev: [1, 2, 3, 4, 5, 6], s: 7, n: 3, c: 9, ok: false, error: Some("Relay stuck".into()) },
            Msg::Welcome { s: 7, n: 1, key: Some([0xab; 32]) },
            Msg::Welcome { s: 7, n: 1, key: None },
            Msg::Ack { s: 7, n: 2, ack: 2 },
            Msg::Cmd { s: 7, n: 3, c: 9, ep: 1, cmd: SwitchCmd::Toggle },
            Msg::Bye { s: 7, n: 4 },
            Msg::Rehello,
        ];
        for m in all {
            let j = m.to_json();
            assert!(!j.contains('\n') && j.len() < MAX_DATAGRAM - 40, "{j}");
            assert_eq!(Msg::parse(&j), Some(m));
        }
    }

    #[test]
    fn endpoint_names() {
        // The longest hello still fits in one datagram, tag included
        let eps: Vec<EpInfo> = (100..100 + MAX_EPS as u8)
            .map(|ep| EpInfo { name: "ề".repeat(EP_NAME_MAX / 3), ..info(ep, EpKind::Alarm(ias::Kind::Vibration)) })
            .collect();
        let m = Msg::Hello(Hello { dev: MAC, s: u32::MAX, n: u32::MAX, model: "M".repeat(31), fw: "1".repeat(31), eps });
        let d = seal(&m.to_json(), Some(&KEY));
        assert!(d.len() <= MAX_DATAGRAM, "{}", d.len());
        assert_eq!(Msg::parse(&m.to_json()), Some(m));
        let Some(Msg::Hello(h)) = Msg::parse(&format!(
            r#"{{"t":"hello","dev":"010203040506","s":1,"n":1,"eps":[{{"ep":1,"kind":"switch","name":"{}"}}]}}"#,
            "ề".repeat(40)
        )) else { panic!() };
        assert_eq!(h.eps[0].name, "ề".repeat(16));
    }

    #[test]
    fn unknown_kind_and_fields_ignored() {
        let j = r#"{"t":"hello","dev":"010203040506","s":1,"n":1,"model":"X","fw":"1","extra":5,
            "eps":[{"ep":1,"kind":"switch"},{"ep":2,"kind":"dimmer"},{"ep":3,"kind":"water"},{"ep":1,"kind":"contact"},{"ep":0,"kind":"switch"}]}"#;
        let Some(Msg::Hello(hl)) = Msg::parse(j) else { panic!() };
        assert_eq!(hl.eps, vec![info(1, EpKind::Switch), info(3, EpKind::Alarm(ias::Kind::Water))]);
        assert_eq!(Msg::parse(r#"{"t":"party"}"#), None);
        assert_eq!(Msg::parse("not json"), None);
        assert_eq!(Msg::parse(r#"{"t":"cmd","s":1,"n":1,"c":1,"ep":1,"cmd":"dim"}"#), None);
    }

    const KEY: [u8; 32] = [7; 32];
    const MAC: [u8; 6] = [1, 2, 3, 4, 5, 6];

    fn gw() -> (Vec<[u8; 6]>, Vec<[u8; 32]>, Vec<Link>) {
        (vec![MAC], vec![KEY], vec![Link::default()])
    }

    fn state(s: u32, n: u32, key: &[u8; 32]) -> String {
        seal(&Msg::State { dev: MAC, s, n, st: vec![EpState { on: Some(true), ..EpState::new(1) }], hw: None }.to_json(), Some(key))
    }

    #[test]
    fn gateway_accepts_paired_board() {
        let (macs, keys, mut links) = gw();
        let d = seal(&hello(7, 1).to_json(), Some(&KEY));
        assert!(matches!(classify(&macs, &keys, &mut links, d.as_bytes(), 100), Incoming::Authentic(0, Msg::Hello(_))));
        assert_eq!(links[0].session, Some(7));
        assert!(links[0].online(100));
        assert!(!links[0].online(100 + OFFLINE_US));
        assert!(matches!(classify(&macs, &keys, &mut links, state(7, 2, &KEY).as_bytes(), 200), Incoming::Authentic(0, Msg::State { .. })));
        assert_eq!(links[0].seen_us, 200);
    }

    #[test]
    fn forged_and_replayed_dropped() {
        let (macs, keys, mut links) = gw();
        classify(&macs, &keys, &mut links, seal(&hello(7, 1).to_json(), Some(&KEY)).as_bytes(), 1);
        // Wrong key
        assert_eq!(classify(&macs, &keys, &mut links, state(7, 2, &[8; 32]).as_bytes(), 2), Incoming::Dropped("wrong key"));
        // Changed after sealing
        let forged = state(7, 2, &KEY).replace("true", "false");
        assert_eq!(classify(&macs, &keys, &mut links, forged.as_bytes(), 2), Incoming::Dropped("wrong key"));
        // No tag
        let bare = Msg::State { dev: MAC, s: 7, n: 2, st: vec![], hw: None }.to_json();
        assert_eq!(classify(&macs, &keys, &mut links, bare.as_bytes(), 2), Incoming::Dropped("no tag"));
        // Replay
        assert!(matches!(classify(&macs, &keys, &mut links, state(7, 2, &KEY).as_bytes(), 3), Incoming::Authentic(..)));
        assert_eq!(classify(&macs, &keys, &mut links, state(7, 2, &KEY).as_bytes(), 4), Incoming::Dropped("replayed"));
        assert_eq!(classify(&macs, &keys, &mut links, state(7, 1, &KEY).as_bytes(), 4), Incoming::Dropped("replayed"));
        assert_eq!(links[0].seen_us, 3);
        // Hello with a wrong key from a paired board: not a candidate, dropped
        let bad = seal(&hello(9, 1).to_json(), Some(&[8; 32]));
        assert_eq!(classify(&macs, &keys, &mut links, bad.as_bytes(), 5), Incoming::Dropped("hello with a wrong key"));
        assert_eq!(links[0].session, Some(7));
        let replayed_hello = seal(&hello(7, 1).to_json(), Some(&KEY));
        assert_eq!(classify(&macs, &keys, &mut links, replayed_hello.as_bytes(), 5), Incoming::Dropped("replayed hello"));
    }

    #[test]
    fn reboots_recover() {
        let (macs, keys, mut links) = gw();
        classify(&macs, &keys, &mut links, seal(&hello(7, 1).to_json(), Some(&KEY)).as_bytes(), 1);
        links[0].next_n();
        // Board reboots: new session, sequence numbers start again
        let d = seal(&hello(99, 1).to_json(), Some(&KEY));
        assert!(matches!(classify(&macs, &keys, &mut links, d.as_bytes(), 2), Incoming::Authentic(0, _)));
        assert_eq!((links[0].session, links[0].rx, links[0].tx), (Some(99), 1, 0));
        assert!(matches!(classify(&macs, &keys, &mut links, state(99, 2, &KEY).as_bytes(), 3), Incoming::Authentic(..)));
        // Gateway reboots: no session yet → ask the board for a hello
        let mut fresh = vec![Link::default()];
        assert_eq!(classify(&macs, &keys, &mut fresh, state(99, 3, &KEY).as_bytes(), 4), Incoming::NoSession(0));
        assert!(!fresh[0].online(4));
    }

    #[test]
    fn candidates() {
        let (macs, keys, mut links) = gw();
        // Unpaired board
        let other = Msg::Hello(Hello { dev: [9; 6], s: 1, n: 1, model: "M".into(), fw: "1".into(), eps: vec![] });
        assert!(matches!(classify(&macs, &keys, &mut links, other.to_json().as_bytes(), 1), Incoming::Candidate(_)));
        // Board paired with a gateway that forgot it: tagged with a key we do not have
        let tagged = seal(&other.to_json(), Some(&[3; 32]));
        assert!(matches!(classify(&macs, &keys, &mut links, tagged.as_bytes(), 1), Incoming::Candidate(_)));
        // A paired board that was reset (no key any more) can be paired again
        assert!(matches!(classify(&macs, &keys, &mut links, hello(5, 1).to_json().as_bytes(), 1), Incoming::Candidate(_)));
        assert_eq!(links[0].session, None);
        // Gateway messages and garbage
        let w = Msg::Welcome { s: 1, n: 1, key: None }.to_json();
        assert_eq!(classify(&macs, &keys, &mut links, w.as_bytes(), 1), Incoming::Dropped("not a message for the gateway"));
        assert_eq!(classify(&macs, &keys, &mut links, &[0xff, 0xfe], 1), Incoming::Dropped("not text or bad tag format"));
    }

    #[test]
    fn board_side() {
        let mut b = BoardLink::new(MAC, None, 7);
        let hello_d = b.hello("C3", "1", &[info(1, EpKind::Switch)]);
        assert!(!hello_d.contains('\n'), "unpaired hello has no tag");
        // Gateway pairs it
        let (macs, keys, mut links) = (vec![MAC], vec![[5u8; 32]], vec![Link::default()]);
        assert!(matches!(classify(&macs, &[[9; 32]], &mut links, hello_d.as_bytes(), 1), Incoming::Candidate(_)));
        links[0] = Link { session: Some(7), rx: 1, tx: 0, seen_us: 1 };
        let n = links[0].next_n();
        let welcome = seal(&Msg::Welcome { s: 7, n, key: Some(keys[0]) }.to_json(), Some(&keys[0]));
        assert!(matches!(b.receive(welcome.as_bytes()), Some(Msg::Welcome { .. })));
        assert_eq!(b.key, Some([5; 32]));
        // Replayed welcome is dropped
        assert_eq!(b.receive(welcome.as_bytes()), None);
        // State goes through the gateway check
        let (sn, d) = b.state(&[EpState { on: Some(true), ..EpState::new(1) }], None);
        assert!(matches!(classify(&macs, &keys, &mut links, d.as_bytes(), 2), Incoming::Authentic(0, Msg::State { n, .. }) if n == sn));
        // Command from the gateway
        let n = links[0].next_n();
        let cmd = seal(&Msg::Cmd { s: 7, n, c: 1, ep: 1, cmd: SwitchCmd::Off }.to_json(), Some(&keys[0]));
        assert!(matches!(b.receive(cmd.as_bytes()), Some(Msg::Cmd { c: 1, .. })));
        // A stranger cannot hand a paired board a new key
        let evil = seal(&Msg::Welcome { s: 7, n: 50, key: Some([6; 32]) }.to_json(), Some(&[6; 32]));
        assert_eq!(b.receive(evil.as_bytes()), None);
        // …unless the board is orphaned (its gateway stopped answering hellos)
        for _ in 0..ORPHAN_HELLOS {
            b.hello("C3", "1", &[]);
        }
        assert!(b.takes_new_key());
        assert!(b.receive(evil.as_bytes()).is_some());
        assert_eq!((b.key, b.hellos), (Some([6; 32]), 0));
        // Rehello needs no tag; anything else from another session is dropped
        assert_eq!(b.receive(Msg::Rehello.to_json().as_bytes()), Some(Msg::Rehello));
        let other = seal(&Msg::Bye { s: 8, n: 99 }.to_json(), Some(&[6; 32]));
        assert_eq!(b.receive(other.as_bytes()), None);
    }

    #[test]
    fn switch_cmd() {
        assert!(SwitchCmd::On.apply(false));
        assert!(!SwitchCmd::Off.apply(true));
        assert!(SwitchCmd::Toggle.apply(false));
        assert!(!SwitchCmd::Toggle.apply(true));
    }

    #[test]
    fn hw_status() {
        let parse = |hw: &str| match Msg::parse(&format!(r#"{{"t":"state","dev":"010203040506","s":1,"n":2,"st":[],"hw":{hw}}}"#)) {
            Some(Msg::State { hw, .. }) => hw,
            m => panic!("{m:?}"),
        };
        assert_eq!(parse("5"), None);
        // Nonsense values are left out, the rest is kept
        let h = parse(r#"{"temp":999,"rssi":-400,"up":-1,"heap":1000,"reset":"Brownout","new":1}"#).unwrap();
        assert_eq!(h, Hw { heap: Some(1000), reset: Some("Brownout".into()), ..Default::default() });
        // The biggest heartbeat of the board firmware fits in a datagram
        let st: Vec<EpState> = (1..=MAX_EPS as u8).map(|e| EpState { active: Some(false), ..EpState::new(e) }).collect();
        let hw = Hw { temp: Some(-10.5), rssi: Some(-100), up: Some(u32::MAX), heap: Some(9_999_999), heap_total: Some(9_999_999), reset: Some("x".repeat(31)) };
        let mut b = BoardLink::new([0xff; 6], Some([1; KEY_LEN]), u32::MAX);
        b.tx = u32::MAX - 1;
        assert!(b.state(&st, Some(hw)).1.len() <= MAX_DATAGRAM);
    }

    #[test]
    fn state_merge() {
        let mut s = EpState { on: Some(true), temperature: Some(20.0), ..EpState::new(1) };
        s.merge(&EpState { temperature: Some(21.0), ..EpState::new(1) }, EpKind::Climate);
        assert_eq!((s.on, s.temperature), (Some(true), Some(21.0)));
    }

    #[test]
    fn boards_storage() {
        let b = vec![
            Board {
                mac: MAC,
                key: KEY,
                model: "C3-RELAY".into(),
                fw: "0.1.0".into(),
                name: "Đèn sân".into(),
                eps: vec![
                    info(1, EpKind::Switch),
                    info(2, EpKind::Alarm(ias::Kind::Smoke)),
                    EpInfo { name: "Phòng khách".into(), ..info(3, EpKind::Climate) },
                ],
                hidden: 0x0102,
                wpos: Some(3),
            },
            Board { mac: [9; 6], key: [1; 32], model: String::new(), fw: String::new(), name: String::new(), eps: vec![], hidden: 0, wpos: None },
        ];
        let e = encode_boards(&b);
        assert_eq!(decode_boards(&e), Some(b.clone()));
        // Written by a firmware without endpoint names: 1 count byte per board, plus ep, length and 13 bytes of name
        let mut old = b;
        old[0].eps[2].name.clear();
        assert_eq!(decode_boards(&e[..e.len() - 2 - 2 - "Phòng khách".len()]), Some(old));
        assert_eq!(decode_boards(&e[..e.len() - 1]), None);
        assert_eq!(decode_boards(&[0]), Some(vec![]));
    }

    #[test]
    fn fan_messages() {
        let st = EpState { on: Some(true), mode: Some(FanMode::Auto), speed: Some(60), ..EpState::new(2) };
        assert_eq!(EpState::from_json(&st.to_json()), Some(st));
        let mut s = EpState::new(2);
        s.merge(&st, EpKind::Fan);
        assert_eq!(s, st);
        assert_eq!(SwitchCmd::parse("high"), Some(SwitchCmd::Fan(FanMode::High)));
        assert_eq!(SwitchCmd::parse("off"), Some(SwitchCmd::Off));
        assert_eq!(SwitchCmd::parse("turbo"), None);
        for c in crate::api::Kind::Fan.commands() {
            assert_eq!(SwitchCmd::parse(c).unwrap().as_str(), *c);
        }
        assert!(SwitchCmd::Fan(FanMode::Low).fits(EpKind::Fan) && !SwitchCmd::Fan(FanMode::Low).fits(EpKind::Switch));
        assert!(SwitchCmd::On.fits(EpKind::Switch) && !SwitchCmd::On.fits(EpKind::Climate));
        assert_eq!(EpKind::from_code(EpKind::Fan.code()), Some(EpKind::Fan));
    }

    #[test]
    fn ir_commands() {
        let p = SwitchCmd::parse("ir-power").unwrap();
        assert_eq!((p, p.as_str()), (SwitchCmd::Ir(IrKey::Power), "ir-power"));
        assert!(p.fits(EpKind::Ir) && !p.fits(EpKind::Fan) && !p.fits(EpKind::Switch));
        assert!(!SwitchCmd::On.fits(EpKind::Ir) && !SwitchCmd::parse("auto").unwrap().fits(EpKind::Ir));
        assert_eq!(EpKind::from_code(EpKind::Ir.code()), Some(EpKind::Ir));
    }

    #[test]
    fn dust_without_a_value_clears_the_reading() {
        let mut s = EpState::new(1);
        s.merge(&EpState { pm25: Some(35.0), pm1: Some(20.0), pm10: Some(41.0), ..EpState::new(1) }, EpKind::Dust);
        assert_eq!((s.pm25, s.pm1, s.pm10), (Some(35.0), Some(20.0), Some(41.0)));
        s.merge(&EpState::new(1), EpKind::Dust);
        assert_eq!((s.pm25, s.pm1, s.pm10), (None, None, None));
    }
}
