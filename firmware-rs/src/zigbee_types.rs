//! Types of the Zigbee layer shared by the real one (zigbee.rs) and the stand-in for chips without a Zigbee radio
//! (zigbee_none.rs), plus the event bus to the web, which Wi-Fi devices use too.

use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    /// Not started (in WiFi setup mode)
    Off,
    Starting,
    Running,
    Error,
    /// This chip has no Zigbee radio
    Unsupported,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            State::Off => "off",
            State::Starting => "starting",
            State::Running => "running",
            State::Error => "error",
            State::Unsupported => "unsupported",
        }
    }
}

#[derive(Clone)]
pub struct Join {
    pub short_addr: u16,
    /// All zeros if unknown
    pub ieee: [u8; 8],
    pub time_us: i64,
}

#[derive(Clone)]
pub struct Info {
    pub state: State,
    pub channel: u8,
    pub pan_id: u16,
    pub ext_pan_id: [u8; 8],
    pub short_addr: u16,
    pub permit_left_s: u16,
    pub permit_total_s: u16,
    /// Pairing opened only through this device (0x0000 = the gateway itself); None = through the whole network
    pub permit_via: Option<u16>,
    /// Routers told to open pairing, and those that confirmed it. A router that does not confirm never got the command,
    /// so a new device next to it cannot join through it.
    pub permit_asked: usize,
    pub permit_on: Vec<u16>,
    /// The gateway itself invites new devices right now (it takes turns with the routers)
    pub permit_gateway: bool,
    /// Newest first
    pub joins: Vec<Join>,
}

/// Something that happened in the network (a device came, was let in or turned away, left), for diagnostics
#[derive(Clone)]
pub struct Event {
    /// The last time, when it happened `count` times in a row
    pub time_us: i64,
    pub text: String,
    pub count: u32,
}

/// Transmit power the radio accepts, dBm
pub const TX_POWER_RANGE: std::ops::RangeInclusive<i8> = -15..=20;

pub enum PowerErr {
    NotRunning,
    Busy,
    /// In use now, but could not be stored for the next start
    NotSaved,
}

static EVENT_CB: OnceLock<fn(&str)> = OnceLock::new();

pub fn set_event_cb(cb: fn(&str)) {
    let _ = EVENT_CB.set(cb);
}

/// The web is up and listens to events.
pub fn has_event_cb() -> bool {
    EVENT_CB.get().is_some()
}

/// Send a JSON event to the web.
pub fn emit(json: &str) {
    if let Some(cb) = EVENT_CB.get() {
        cb(json);
    }
}

/// A beacon heard during an active scan: a router (or the gateway of another network) on some channel.
#[derive(Clone, Copy)]
pub struct Beacon {
    pub short_addr: u16,
    pub pan_id: u16,
    pub ext_pan_id: [u8; 8],
    pub channel: u8,
    pub rssi: i8,
    pub permit_join: bool,
}

#[derive(Clone, Copy)]
pub struct Neighbor {
    pub ieee: [u8; 8],
    pub short_addr: u16,
    /// 0 coordinator, 1 router, 2 end device
    pub device_type: u8,
    pub relationship: u8,
    pub lqi: u8,
    pub rssi: i8,
}

/// One reporting config entry: (attribute, type, min interval, max interval, reportable change).
pub type ReportCfg = (u16, u8, u16, u16, u64);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OnOff {
    Off = 0,
    On = 1,
    Toggle = 2,
}

impl OnOff {
    pub fn name(self) -> &'static str {
        match self {
            OnOff::Off => "off",
            OnOff::On => "on",
            OnOff::Toggle => "toggle",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cover {
    Open,
    Close,
    Stop,
    /// Go to this position in % open (100 = fully open); `devices::cover` turns it into `Lift`
    Position(u8),
    /// Go to this raw lift value, as the device counts it (ZCL: % closed)
    Lift(u8),
}

/// Rust function receiving the result and the context number attached to the request.
pub type Cb<T> = fn(Option<T>, u32);

/// Clusters of an endpoint: (input clusters, output clusters).
pub type Clusters = (Vec<u16>, Vec<u16>);

pub struct LqiEntry {
    pub ext_pan_id: [u8; 8],
    pub ieee: [u8; 8],
    pub nwk_addr: u16,
    pub device_type: u8,
    /// 0 parent, 1 child, 2 sibling, 3 other
    pub relation: u8,
    pub lqi: u8,
}

pub struct LqiRsp {
    pub entries: u8,
    pub start_index: u8,
    pub list: Vec<LqiEntry>,
}

pub struct RtgEntry {
    pub dst: u16,
    /// 0 active, 1 discovery underway, 2 discovery failed, 3 inactive
    pub status: u8,
    pub next_hop: u16,
}

pub struct RtgRsp {
    /// ZDP status: 0 success, 0x84 not supported, …
    pub status: u8,
    pub entries: u8,
    pub start_index: u8,
    pub list: Vec<RtgEntry>,
}

/// Received ZCL packet (header stripped).
pub struct Frame<'a> {
    pub src: u16,
    pub src_ep: u8,
    pub cluster: u16,
    pub fc: u8,
    pub cmd: u8,
    /// ZCL transaction sequence number
    pub tsn: u8,
    pub rssi: i8,
    pub lqi: u8,
    pub payload: &'a [u8],
}

pub enum PermitErr {
    NotRunning,
    Busy,
    Failed,
}
