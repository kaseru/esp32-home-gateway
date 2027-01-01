//! Stand-in for zigbee.rs on chips without a Zigbee radio (ESP32, S2, S3, C3): same functions, nothing ever runs.
//! The web sees the state "unsupported" and offers Wi-Fi devices only.

pub use crate::zigbee_types::*;

pub struct Lock(());

pub fn info() -> Info {
    Info {
        state: State::Unsupported,
        channel: 0,
        pan_id: 0,
        ext_pan_id: [0; 8],
        short_addr: 0,
        permit_left_s: 0,
        permit_total_s: 180,
        permit_via: None,
        permit_asked: 0,
        permit_on: Vec::new(),
        permit_gateway: false,
        joins: Vec::new(),
    }
}

pub fn start() {}

pub fn version() -> &'static str {
    ""
}

pub fn running() -> bool {
    false
}

pub fn permit_open() -> bool {
    false
}

pub fn permit_join(_seconds: u8, _via: Option<u16>) -> Result<(), PermitErr> {
    Err(PermitErr::NotRunning)
}

pub fn lock(_ms: Option<u32>) -> Option<Lock> {
    Some(Lock(()))
}

pub fn locked<R>(f: impl FnOnce() -> R) -> R {
    f()
}

pub fn tx_power() -> Option<i8> {
    None
}

pub fn set_tx_power(_dbm: i8, _save: bool) -> Result<(), PowerErr> {
    Err(PowerErr::NotRunning)
}

pub fn current_channel() -> Option<u8> {
    None
}

pub fn nwk_update_zb(_dst: u16, _channel: u8) -> bool {
    false
}

pub fn change_channel(_channel: u8) -> bool {
    false
}

pub fn move_self(_channel: u8) -> bool {
    false
}

pub fn beacons(_channels: u32) -> Option<Vec<Beacon>> {
    None
}

pub fn ext_pan_id() -> [u8; 8] {
    [0; 8]
}

pub fn ieee_by_short(_addr: u16) -> Option<[u8; 8]> {
    None
}

pub fn neighbors() -> Vec<Neighbor> {
    Vec::new()
}

pub fn routes() -> Vec<(u16, u16, u8)> {
    Vec::new()
}

pub fn route_records() -> Vec<(u16, Vec<u16>)> {
    Vec::new()
}

pub fn read_attrs(_addr: u16, _ep: u8, _cluster: u16, _attrs: &[u16]) -> bool {
    false
}

pub fn config_report(_addr: u16, _ep: u8, _cluster: u16, _recs: &[ReportCfg]) -> bool {
    false
}

pub fn onoff(_addr: u16, _ep: u8, _cmd: OnOff) -> bool {
    false
}

pub fn cover(_addr: u16, _ep: u8, _c: Cover) -> bool {
    false
}

pub fn write_cie_addr(_addr: u16, _ep: u8) -> bool {
    false
}

pub fn enroll_response(_addr: u16, _ep: u8) -> bool {
    false
}

pub fn bind_req(_addr: u16, _ieee: [u8; 8], _src_ep: u8, _cluster: u16, _cb: Cb<u8>, _ctx: u32) -> bool {
    false
}

pub fn active_ep_req(_addr: u16, _cb: Cb<Vec<u8>>, _ctx: u32) -> bool {
    false
}

pub fn simple_desc_req(_addr: u16, _ep: u8, _cb: Cb<Clusters>, _ctx: u32) -> bool {
    false
}

pub fn lqi_req(_addr: u16, _start: u8, _cb: Cb<LqiRsp>, _ctx: u32) -> bool {
    false
}

pub fn rtg_req(_addr: u16, _start: u8, _cb: Cb<RtgRsp>, _ctx: u32) -> bool {
    false
}

pub fn leave_rejoin_zb(_short_addr: u16, _ieee: [u8; 8]) -> bool {
    false
}

pub fn set_relays(_list: Vec<(u16, Vec<u16>, Option<Option<u16>>)>) {}

pub fn is_direct(_dst: u16) -> bool {
    false
}

pub fn through(_dst: u16) -> Option<u16> {
    None
}

pub fn relay_for(_dst: u16) -> Option<u16> {
    None
}

pub fn no_answer(_dst: u16) {}

pub fn set_children(_list: Vec<(u16, u16)>) {}

pub fn events() -> Vec<Event> {
    Vec::new()
}

pub fn paths() -> Vec<(zgw_core::relay::Path, zgw_core::relay::Via)> {
    Vec::new()
}

pub fn sent_counts() -> Vec<(u16, u32, u32)> {
    Vec::new()
}
