//! Wrapper over the Zigbee C library (esp-zigbee-lib 2.x), for chips with a Zigbee radio (others: zigbee_none.rs): start the Coordinator, handle signals, send ZCL/ZDO requests.
//!
//! - Form a network on first boot, reuse the existing network afterwards (same as the C build).
//! - Every request function (`*_req`, `read_attrs`, `bind_req`…) must be called while holding the Zigbee lock: inside a
//!   stack callback (already held), or after `lock()`. Lock order is always: Zigbee first, then the device list lock.
//! - ZDO callbacks return results via a Rust `fn(Option<T>, u32)`: None means error / device did not respond.

use std::collections::VecDeque;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;

use esp_idf_svc::sys;
use esp_idf_svc::sys::zb as z;
use log::{error, info, warn};
use zgw_core::eui64;
use zgw_core::relay::{self, Path, Via};

use crate::devices;
use crate::nvs::Nvs;
use crate::util::{cstr_ptr, now_us};
pub use crate::zigbee_types::*;

const TAG: &str = "ZB_GW";
/// The gateway's endpoint. Tuya and most other devices report to the coordinator's endpoint 1 by default.
pub const EP_ID: u8 = 1;
const MAX_CHILDREN: u8 = 32;
const PRIMARY_CHANNEL_MASK: u32 = 1 << 15;
const SECONDARY_CHANNEL_MASK: u32 = 0x07FF_F800;
const RECENT_JOINS: usize = 16;
/// Saved radio settings
const NS: &str = "zbradio";
static MANUFACTURER: &[u8] = b"\x05DG-lx\0";
static MODEL: &[u8] = b"\x0bC6-ZGW-0001\0";

struct InfoState {
    info: Info,
    permit_deadline_us: i64,
}

static INFO: Mutex<InfoState> = Mutex::new(InfoState {
    info: Info {
        state: State::Off,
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
    },
    permit_deadline_us: 0,
});
/// Last time each (src, dst) pair was reported to the web, to keep chatty devices from flooding the WebSocket.
static TRAFFIC_SEEN: Mutex<Vec<(u16, u16, i64)>> = Mutex::new(Vec::new());
/// Same for delivery reports: (device, 1 delivered / 0 lost).
static DELIVERY_SEEN: Mutex<Vec<(u16, u16, i64)>> = Mutex::new(Vec::new());
const TRAFFIC_GAP_US: i64 = 400_000;

/// True if the pair (a, b) was not reported in the last 400 ms (and remember it now).
fn fresh(seen: &Mutex<Vec<(u16, u16, i64)>>, a: u16, b: u16) -> bool {
    let now = now_us();
    let mut seen = seen.lock().unwrap();
    if let Some(e) = seen.iter_mut().find(|e| e.0 == a && e.1 == b) {
        if now - e.2 < TRAFFIC_GAP_US {
            return false;
        }
        e.2 = now;
    } else {
        if seen.len() >= 32 {
            seen.sort_by_key(|e| e.2);
            seen.remove(0);
        }
        seen.push((a, b, now));
    }
    true
}

/// Tell the web that a packet went from `src` to `dst` (0x0000 = the gateway), for the signal map animation.
/// The same pair is reported at most once per 400 ms.
/// Also flashes the status LED (when its traffic blink is on), broadcasts included.
fn traffic(src: u16, dst: u16) {
    if src != dst {
        crate::led::activity(dst == 0);
    }
    if !has_event_cb() || src == dst || dst >= 0xFFF8 {
        return; // no web yet, or a broadcast
    }
    if fresh(&TRAFFIC_SEEN, src, dst) {
        emit(&format!("{{\"type\":\"traffic\",\"src\":{src},\"dst\":{dst}}}"));
    }
}

/// Tell the web whether a request the gateway sent reached `dst` (it acknowledged or answered it), so the map can show
/// a tick or a cross over the device. Reported at most once per 400 ms per device and outcome.
fn delivery(dst: u16, ok: bool) {
    if !has_event_cb() || dst == 0 || dst >= 0xFFF8 {
        return;
    }
    if fresh(&DELIVERY_SEEN, dst, ok as u16) {
        emit(&format!("{{\"type\":\"delivery\",\"dst\":{dst},\"ok\":{ok}}}"));
    }
}

pub fn info() -> Info {
    let g = INFO.lock().unwrap();
    let mut i = g.info.clone();
    let left = g.permit_deadline_us - now_us();
    i.permit_gateway = g.info.state == State::Running && unsafe { real_is_permit_joining() };
    i.permit_left_s = if left > 0 { ((left + 500_000) / 1_000_000) as u16 } else { 0 };
    if i.permit_left_s == 0 {
        i.permit_via = None;
    }
    i
}

/// Pairing is open right now (cheaper than `info()`, for the status LED).
pub fn permit_open() -> bool {
    INFO.lock().unwrap().permit_deadline_us > now_us()
}

pub fn running() -> bool {
    INFO.lock().unwrap().info.state == State::Running
}

// ---------- Zigbee lock ----------
/// Zigbee lock held; released when dropped.
pub struct Lock(());

impl Drop for Lock {
    fn drop(&mut self) {
        unsafe { z::esp_zigbee_lock_release() };
    }
}

/// Take the Zigbee lock, waiting up to `ms` milliseconds (None = wait forever).
pub fn lock(ms: Option<u32>) -> Option<Lock> {
    let ticks = ms.map(|ms| ms * sys::CONFIG_FREERTOS_HZ / 1000).unwrap_or(u32::MAX);
    unsafe { z::esp_zigbee_lock_acquire(ticks) }.then_some(Lock(()))
}

/// Run `f` while holding the Zigbee lock (waits forever). Used in scheduled jobs.
pub fn locked<R>(f: impl FnOnce() -> R) -> R {
    let _g = lock(None);
    f()
}

/// Radio transmit power in dBm, if the stack is running.
pub fn tx_power() -> Option<i8> {
    if !running() {
        return None;
    }
    let _g = lock(Some(200))?;
    let mut p: i8 = 0;
    unsafe { z::ezb_get_tx_power(&mut p) };
    Some(p)
}

/// Change the transmit power at once. `save` keeps it after a restart; without it the change is only a trial.
/// Less power makes far devices stop hearing the gateway directly, so they answer through a repeater instead of
/// straight to the gateway with a signal too weak to arrive.
pub fn set_tx_power(dbm: i8, save: bool) -> Result<(), PowerErr> {
    if !running() {
        return Err(PowerErr::NotRunning);
    }
    {
        let _g = lock(Some(2000)).ok_or(PowerErr::Busy)?;
        unsafe { z::ezb_set_tx_power(dbm) };
    }
    info!(target: TAG, "Transmit power {dbm} dBm{}", if save { "" } else { " (until restart)" });
    if save {
        Nvs::open(NS, true)
            .and_then(|h| {
                h.set_u8("tx_dbm", dbm as u8)?;
                h.commit()
            })
            .map_err(|_| PowerErr::NotSaved)?;
    }
    Ok(())
}

/// Network channel the stack is on right now (also refreshes the copy shown in the status).
pub fn current_channel() -> Option<u8> {
    if !running() {
        return None;
    }
    let _g = lock(Some(1000))?;
    let ch = unsafe { z::ezb_nwk_get_current_channel() };
    INFO.lock().unwrap().info.channel = ch;
    Some(ch)
}

/// Ask `dst` (0xFFFF = everyone, 0x0000 = the gateway itself) to switch to `channel`. Zigbee lock held. A battery device's
/// parent keeps a unicast for it until its next poll (a few seconds), so send it right after hearing from the device.
pub fn nwk_update_zb(dst: u16, channel: u8) -> bool {
    use_path(dst);
    let mut req = z::ezb_zdo_nwk_mgmt_nwk_update_req_t::default();
    req.dst_nwk_addr = dst;
    req.field.scan_channels = 1 << channel;
    req.field.scan_duration = 0xFE; // 0xFE = change channel
    req.field.nwk_update_id = unsafe { z::ezb_nwk_get_update_id() }.wrapping_add(1);
    req.field.nwk_mgmt_addr = 0x0000;
    req.cb = None;
    req.user_ctx = std::ptr::null_mut();
    let err = unsafe { z::ezb_zdo_nwk_mgmt_nwk_update_req(&req) };
    if err != z::EZB_ERR_NONE as i32 {
        error!(target: TAG, "Channel change request to 0x{dst:04x} failed (0x{err:04x})");
        return false;
    }
    traffic(0, dst);
    true
}

/// Move the whole network to `channel`. Broadcast Mgmt_NWK_Update_req (scan duration 0xFE = channel change) to every
/// device; their parents hold it for sleepy devices. The stack does not apply its own broadcast to the gateway, so
/// after the devices have had time to receive it (they switch ~9 s after hearing it) send the same request to ourselves.
pub fn change_channel(channel: u8) -> bool {
    if !running() || !(11..=26).contains(&channel) {
        return false;
    }
    {
        let Some(_g) = lock(Some(2000)) else { return false };
        if !nwk_update_zb(0xFFFF, channel) {
            return false;
        }
    }
    info!(target: TAG, "Moving the Zigbee network to channel {channel}");
    crate::sched::after(10_000, move || {
        locked(|| {
            if unsafe { z::ezb_nwk_get_current_channel() } != channel {
                nwk_update_zb(0x0000, channel);
            }
        })
    });
    true
}

/// Move only the gateway (used to go back if no device followed a channel change).
pub fn move_self(channel: u8) -> bool {
    running() && (11..=26).contains(&channel) && locked(|| nwk_update_zb(0x0000, channel))
}

/// Active scan: every router in range answers with a beacon. Takes the gateway off its own channel for ~0.15 s per
/// channel scanned, so only for diagnostics (is pairing really open on that router, which routers are on which channel).
pub fn beacons(channels: u32) -> Option<Vec<Beacon>> {
    use std::sync::mpsc;
    unsafe extern "C" fn cb(r: *mut z::ezb_nwk_active_scan_result_t, user: *mut c_void) {
        let tx = &*(user as *const mpsc::Sender<Option<Beacon>>);
        let b = r.as_ref().map(|r| Beacon {
            short_addr: r.shortaddr,
            pan_id: r.panid,
            ext_pan_id: eui(&r.extpanid),
            channel: r.channel_number,
            rssi: r.rssi,
            permit_join: r.permit_join(),
        });
        let _ = tx.send(b); // None = scan finished
    }
    if !running() {
        return None;
    }
    let (tx, rx) = mpsc::channel::<Option<Beacon>>();
    let tx = Box::into_raw(Box::new(tx));
    let mut req = z::ezb_nwk_scan_req_t::default();
    req.scan_type = z::ezb_nwk_scan_type_e_EZB_NWK_SCAN_TYPE_ACTIVE as _;
    req.scan_duration = 3; // (2^3 + 1) × 15.36 ms per channel
    req.scan_channels = channels & 0x07FF_F800;
    req.__bindgen_anon_1.active_scan_cb = Some(cb);
    req.user_ctx = tx as *mut c_void;
    let err = match lock(Some(2000)) {
        Some(_g) => unsafe { z::ezb_nwk_scan(&req) },
        None => -1,
    };
    if err != z::EZB_ERR_NONE as i32 {
        drop(unsafe { Box::from_raw(tx) });
        return None;
    }
    let mut out = Vec::new();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        match rx.recv_timeout(left) {
            Ok(Some(b)) => out.push(b),
            Ok(None) => break,
            // The stack never reported the end: keep the sender alive (it may still be called), leak it
            Err(_) => return Some(out),
        }
    }
    drop(unsafe { Box::from_raw(tx) });
    Some(out)
}

// ---------- Addresses, network ----------
fn eui(e: &z::ezb_eui64_s) -> [u8; 8] {
    unsafe { e.__bindgen_anon_1.u8_ }
}

fn short_dst(addr: u16) -> z::ezb_address_t {
    use_path(addr);
    let mut a = z::ezb_address_t::default();
    a.addr_mode = z::ezb_addr_mode_e_EZB_ADDR_MODE_SHORT as _;
    a.u.short_addr = addr;
    a
}

pub fn ext_pan_id() -> [u8; 8] {
    let mut e = z::ezb_extpanid_t::default();
    unsafe { z::ezb_nwk_get_extended_panid(&mut e) };
    eui(&e)
}

pub fn ieee_by_short(addr: u16) -> Option<[u8; 8]> {
    let mut e = z::ezb_extaddr_t::default();
    (unsafe { z::ezb_address_extended_by_short(addr, &mut e) } == z::EZB_ERR_NONE as i32).then(|| eui(&e))
}

/// The gateway's own neighbor table (direct links, with RSSI).
pub fn neighbors() -> Vec<Neighbor> {
    let mut out = Vec::new();
    let mut it: z::ezb_nwk_info_iterator_t = std::ptr::null_mut();
    let mut nb = z::ezb_nwk_neighbor_info_t::default();
    while unsafe { z::ezb_nwk_get_next_neighbor(&mut it, &mut nb) } == z::EZB_ERR_NONE as i32 {
        out.push(Neighbor {
            ieee: eui(&nb.ieee_addr),
            short_addr: nb.short_addr,
            device_type: nb.device_type,
            relationship: nb.relationship,
            lqi: nb.lqi,
            rssi: nb.rssi,
        });
    }
    out
}

// ---------- Relays for devices with a weak direct link ----------
// Internal functions of esp-zigbee-lib, checked against 2.1.1 (the public switch for this, `use_route_for_neighbor` of
// ezb_cert_set_route_cost_policy, does nothing in that version). Check them again when the library is updated.
extern "C" {
    fn nwk_neighbor_table_get_by_short(short_addr: u16) -> *mut c_void;
    fn nwk_neighbor_get_shortaddr(neighbor: *mut c_void) -> u16;
    fn nwk_neighbor_get_outgoing_cost(neighbor: *mut c_void) -> u8;
    /// Cost 0 = "the neighbor does not hear us": the library then uses its routing table for it, and ignores route
    /// requests coming straight from it, so the neighbor picks a way through another router too. Setting 0 also drops
    /// the routes to and through the neighbor.
    #[link_name = "__real_nwk_neighbor_set_outgoing_cost"]
    fn real_set_outgoing_cost(neighbor: *mut c_void, cost: u8);
    #[link_name = "__real_nwk_route_table_add_rev_route"]
    fn real_add_rev_route(dst: u16, next_hop: u16, many_to_one: u8) -> i32;
    fn nwk_route_table_remove_by_dst(dst: u16);
    fn nwk_route_table_remove_by_next_hop(next_hop: u16);
    #[link_name = "__real_nwk_frame_write_hdr"]
    fn real_frame_write_hdr(msg: *mut c_void, src: u16, dst: u16, radius: u8, cmd: bool, secure: bool, discover: bool) -> i32;
    #[link_name = "__real_aps_secur_tc_setup_key_pair"]
    fn real_tc_setup_key_pair(pair: *mut u8) -> i32;
    #[link_name = "__real_aps_forget_device"]
    fn real_forget_device(short_addr: u16, ieee: *const [u8; 8], rejoin: bool);
    fn zdo_tc_joiner_list_find_by_extaddr(ieee: *const [u8; 8]) -> *mut u8;
    fn zdo_tc_handle_tick();
    fn apsme_update_device_indication(ind: *const UpdateDevice);
    fn nwk_address_extended_by_short(short_addr: u16, ieee: *mut [u8; 8]) -> i32;
    #[link_name = "__real_aps_check_duplicates"]
    fn real_check_duplicates(packet: *const u8) -> bool;
    #[link_name = "__real_aps_send_frame_confirm"]
    fn real_send_frame_confirm(msg: *mut c_void, status: i32);
    fn zmsg_get_offset(msg: *mut c_void) -> u16;
    fn zmsg_get_length(msg: *mut c_void) -> u16;
    fn zmsg_read_bytes(msg: *mut c_void, offset: u16, len: u16, out: *mut u8) -> u16;
    fn zmsg_remove_header(msg: *mut c_void, len: u16);
    fn zmsg_prepend_bytes(msg: *mut c_void, len: u16, data: *const u8) -> i32;
}

/// The library calls this instead of its own function (`--wrap` in build.rs) for every link status it hears, i.e.
/// every 15 s per router. Without it the direct way would open again each time, and what the library sends by itself
/// (acknowledgements, default responses) would take it. Runs in the Zigbee task.
///
/// A router that does not hear the gateway reports cost 0 every time, and the library then drops the route to it every
/// time, also the one through a relay: its packets stay unacknowledged and it sends each of them over and over.
#[no_mangle]
unsafe extern "C" fn __wrap_nwk_neighbor_set_outgoing_cost(nb: *mut c_void, cost: u8) {
    let dst = nwk_neighbor_get_shortaddr(nb);
    let direct = via(dst).is_none_or(|v| v == Via::Direct);
    if cost == 0 && nwk_neighbor_get_outgoing_cost(nb) == 0 {
        nwk_route_table_remove_by_next_hop(dst); // closed already: only routes through it are of no use
    } else if cost == 0 || direct {
        real_set_outgoing_cost(nb, cost);
    }
    // Also for the routers it does not hear at all: nothing else puts a lost route back before their next packet, whose
    // acknowledgement would then fail
    let all: Vec<u16> = PATHS.lock().unwrap().iter().map(|p| p.dst).collect();
    all.into_iter().for_each(use_path);
}

/// The library notes here how to reach a device, among others a new one that just joined through router `next_hop`: the
/// keys and the first questions to it go that way. If the gateway reaches that router only through a relay, so must they.
#[no_mangle]
unsafe extern "C" fn __wrap_nwk_route_table_add_rev_route(dst: u16, next_hop: u16, many_to_one: u8) -> i32 {
    let hop = relay_for(next_hop).filter(|&r| r != dst).unwrap_or(next_hop);
    real_add_rev_route(dst, hop, many_to_one)
}

/// A device joined through a router (usually a battery device, which has no path of its own).
struct Child {
    addr: u16,
    /// None = found by a map scan
    ieee: Option<[u8; 8]>,
    parent: u16,
    /// The last packet with the way written into it was lost: let the relay find the parent itself this time
    plain: bool,
}

/// Never held while calling the library.
static CHILDREN: Mutex<Vec<Child>> = Mutex::new(Vec::new());
const CHILDREN_MAX: usize = 128;

fn set_child(addr: u16, parent: u16, ieee: Option<[u8; 8]>) {
    let mut g = CHILDREN.lock().unwrap();
    g.retain(|c| c.addr != addr);
    if parent != 0x0000 && parent != addr {
        g.insert(0, Child { addr, ieee, parent, plain: false });
        g.truncate(CHILDREN_MAX);
    }
}

/// A device joined as `now` again: forget the addresses it had before. It gets a new one with every join, and
/// the routes to the old ones would fill the routing table that the other devices need. Zigbee task.
fn drop_old_addresses(ieee: [u8; 8], now: u16) {
    let mut old = Vec::new();
    CHILDREN.lock().unwrap().retain(|c| {
        let keep = c.ieee != Some(ieee) || c.addr == now;
        if !keep {
            old.push(c.addr);
        }
        keep
    });
    for addr in old {
        unsafe { nwk_route_table_remove_by_dst(addr) };
    }
}

/// (device, its parent router) as found by a map scan. Devices the scan did not find keep the parent they joined through.
pub fn set_children(list: Vec<(u16, u16)>) {
    for (addr, parent) in list {
        if !CHILDREN.lock().unwrap().iter().any(|c| c.addr == addr && c.parent == parent) {
            set_child(addr, parent, None);
        }
    }
}

/// The routers from the gateway to a device (first to last) if the whole way has to be written into its packets: it is
/// behind a router the gateway reaches only through a relay, or a router with a better parent than its relays know.
/// True = not this time, see `Child::plain`. Zigbee lock held.
fn full_path(dst: u16) -> Option<(Vec<u16>, bool)> {
    match via(dst) {
        Some(Via::Through(_)) => return Some((way_to(dst, WAY_MAX), false)),
        Some(_) => return None,
        None => {}
    }
    let (parent, plain) = CHILDREN.lock().unwrap().iter().find(|c| c.addr == dst).map(|c| (c.parent, c.plain))?;
    if unsafe { !nwk_neighbor_table_get_by_short(dst).is_null() } {
        return None; // the gateway's own child
    }
    let mut way = way_to(parent, WAY_MAX);
    if way.is_empty() || way.contains(&dst) {
        return None;
    }
    way.push(parent);
    Some((way, plain))
}

/// Routers in a row at most
const WAY_MAX: u8 = 3;

/// The routers that carry packets to router `dst`, first to last, as far as known. Empty = straight to it.
/// Zigbee lock held.
fn way_to(dst: u16, max: u8) -> Vec<u16> {
    match via(dst) {
        None | Some(Via::Direct) => Vec::new(),
        Some(Via::Relay(r)) => vec![r],
        Some(Via::Discover) => route_hop(dst).filter(|&h| h != dst).into_iter().collect(),
        Some(Via::Through(p)) => {
            let mut way = if max > 1 { way_to(p, max - 1) } else { Vec::new() };
            way.retain(|&r| r != dst && r != p);
            way.push(p);
            way
        }
    }
}

/// The library prepares the link key of a device that joins. For one that joined before, it keeps the counter of the
/// last packet it got with that key. A device that was reset counts from 0 again, so its request for a new key would be
/// dropped as a replay, and it leaves and joins over and over.
#[no_mangle]
unsafe extern "C" fn __wrap_aps_secur_tc_setup_key_pair(pair: *mut u8) -> i32 {
    /// Offset of the incoming frame counter (u32) in the library's key pair
    const COUNTER_IN: usize = 12;
    let err = real_tc_setup_key_pair(pair);
    pair.add(COUNTER_IN).cast::<u32>().write(0);
    err
}

/// Where each device joined last: (device, its address, when). Never held while calling the library.
static JOINED: Mutex<Vec<([u8; 8], u16, i64)>> = Mutex::new(Vec::new());
const JOINED_MAX: usize = 32;

fn set_joined(ieee: [u8; 8], addr: u16) {
    let mut g = JOINED.lock().unwrap();
    g.retain(|j| j.0 != ieee);
    g.insert(0, (ieee, addr, now_us()));
    g.truncate(JOINED_MAX);
}

/// What a router tells about a device that joined through it (the library's layout).
#[repr(C)]
struct UpdateDevice {
    parent: [u8; 8],
    ieee: [u8; 8],
    short_addr: u16,
    status: u8,
    tlvs: *const u8,
}

/// The library ignores a new join while the one before is unfinished, for about 14 s: the device gets no network key
/// however often it tries. It only starts over when it gave up the earlier join, so end that one and take the new one.
fn retry_join(ieee: [u8; 8], short_addr: u16, parent: u16) {
    /// The same join reported twice, not a new try
    const REPEAT_US: i64 = 2_000_000;
    /// Offsets in the library's entry of a joining device: seconds left, outcome when they are over, flags
    const LEFT: usize = 10;
    const OUTCOME: usize = 11;
    const FLAGS: usize = 14;
    const NOT_STARTED: u8 = 1;
    let now = now_us();
    if JOINED.lock().unwrap().iter().any(|j| j.0 == ieee && j.1 == short_addr && now - j.2 < REPEAT_US) {
        return;
    }
    // Not from inside the library's own call
    crate::sched::after(0, move || {
        locked(|| unsafe {
            let joiner = zdo_tc_joiner_list_find_by_extaddr(&ieee);
            let mut ind = UpdateDevice { parent: own_ieee(), ieee, short_addr, status: 1, tlvs: std::ptr::null() };
            if joiner.is_null() || parent != 0x0000 && nwk_address_extended_by_short(parent, &mut ind.parent) != 0 {
                return;
            }
            *joiner.add(LEFT) = 0;
            *joiner.add(OUTCOME) = 0; // accepted, or the library would send the device away
            *joiner.add(FLAGS) &= !NOT_STARTED;
            zdo_tc_handle_tick();
            log_event(format!("{} tries again as 0x{short_addr:04x}, earlier join ended", eui64::format(&ieee)));
            apsme_update_device_indication(&ind);
        })
    });
}

/// A device left: the library deletes its keys. The news about its old address may come late, when it has joined again
/// through another router, and the keys are the new ones by then.
#[no_mangle]
unsafe extern "C" fn __wrap_aps_forget_device(short_addr: u16, ieee: *const [u8; 8], rejoin: bool) {
    if !ieee.is_null() && JOINED.lock().unwrap().iter().any(|j| j.0 == *ieee && j.1 != short_addr) {
        log_event(format!("{} left its old address 0x{short_addr:04x}, keys kept", eui64::format(&*ieee)));
        return;
    }
    real_forget_device(short_addr, ieee, rejoin)
}

/// The library calls this for every packet it received. Note the key messages of a joining device for diagnostics.
#[no_mangle]
unsafe extern "C" fn __wrap_aps_check_duplicates(packet: *const u8) -> bool {
    /// Offsets in the library's packet description, which starts with the sender
    const FCF: usize = 12;
    const CMD: usize = 14;
    let repeated = real_check_duplicates(packet);
    if *packet.add(FCF) & 3 == 1 && !repeated {
        let src = u16::from_le_bytes([*packet, *packet.add(1)]);
        match *packet.add(CMD) {
            0x08 => log_event(format!("0x{src:04x} asks for its own key")),
            0x0f => log_event(format!("0x{src:04x} got its own key")),
            _ => {}
        }
    }
    repeated
}

/// The library finished sending an acknowledged packet. It tells nobody when one of its own key messages got lost,
/// which makes the device give up joining, so note it for diagnostics.
#[no_mangle]
unsafe extern "C" fn __wrap_aps_send_frame_confirm(msg: *mut c_void, status: i32) {
    if !msg.is_null() {
        let (mut fcf, mut cmd) = (0u8, 0u8);
        zmsg_read_bytes(msg, 0, 1, &mut fcf);
        zmsg_read_bytes(msg, zmsg_get_offset(msg), 1, &mut cmd);
        if fcf & 3 == 1 {
            match status {
                0 => log_event(format!("Key message 0x{cmd:02x} delivered")),
                _ => log_event(format!("Key message 0x{cmd:02x} was not delivered, error {status}")),
            }
        }
    }
    real_send_frame_confirm(msg, status)
}

/// The library calls this for every packet it is about to send. A route search cannot find a device whose parent has a
/// weak link to the gateway: the parent hears the search well and answers straight to the gateway, where the answer
/// gets lost or is ignored. So the way is written into the packet (source routing): relay, parent, device.
/// Runs in the Zigbee task.
#[no_mangle]
unsafe extern "C" fn __wrap_nwk_frame_write_hdr(
    msg: *mut c_void,
    src: u16,
    dst: u16,
    radius: u8,
    cmd: bool,
    secure: bool,
    discover: bool,
) -> i32 {
    /// Longest packet the library itself still adds a source route to
    const MAX_LEN: u16 = 104;
    const HAS_SOURCE_ROUTE: u16 = 0x0400;
    let err = real_frame_write_hdr(msg, src, dst, radius, cmd, secure, discover);
    if err != 0 || cmd {
        return err;
    }
    let Some((way, false)) = full_path(dst) else { return err };
    // Header (frame control first), then the source route, then the rest
    let mut hdr = [0u8; 32];
    zmsg_read_bytes(msg, 0, 2, hdr.as_mut_ptr());
    let fcf = u16::from_le_bytes([hdr[0], hdr[1]]);
    // Frame control, both addresses, radius, sequence number; then the IEEE addresses and the multicast byte if present
    let n = 8 + [(0x0800, 8), (0x1000, 8), (0x0100, 1)].iter().filter(|(bit, _)| fcf & bit != 0).map(|(_, len)| len).sum::<u16>();
    let route = zgw_core::relay::source_route(&way);
    if fcf & HAS_SOURCE_ROUTE != 0 || zmsg_get_length(msg) + route.len() as u16 > MAX_LEN {
        return err;
    }
    zmsg_read_bytes(msg, 0, n, hdr.as_mut_ptr());
    hdr[..2].copy_from_slice(&(fcf | HAS_SOURCE_ROUTE).to_le_bytes());
    zmsg_remove_header(msg, n);
    match zmsg_prepend_bytes(msg, route.len() as u16, route.as_ptr()) {
        0 => zmsg_prepend_bytes(msg, n, hdr.as_ptr()),
        e => e,
    }
}

/// The way to each router (see `zgw_core::relay`). Never held while calling the library.
static PATHS: Mutex<Vec<Path>> = Mutex::new(Vec::new());
/// Destinations that lost a packet: drop their route before the next one
static STALE: Mutex<Vec<u16>> = Mutex::new(Vec::new());
/// Packets that arrived / got lost per device since start, for diagnostics.
static SENT: Mutex<Vec<(u16, u32, u32)>> = Mutex::new(Vec::new());

fn near() -> Vec<(u16, i8)> {
    neighbors().iter().map(|n| (n.short_addr, n.rssi)).collect()
}

/// The paths as they are in flash
static SAVED: Mutex<Vec<Path>> = Mutex::new(Vec::new());

/// Relays known before the restart, so weak routers are reachable at once instead of after the first map scan.
fn load_relays() {
    let Some(b) = Nvs::open(NS, false).ok().and_then(|h| h.get_blob("relays")) else { return };
    let Some(list) = relay::decode(&b) else { return };
    *PATHS.lock().unwrap() = list.clone();
    *SAVED.lock().unwrap() = list;
}

fn save_relays() {
    let now = PATHS.lock().unwrap().clone();
    let mut saved = SAVED.lock().unwrap();
    if relay::same_relays(&now, &saved) {
        return;
    }
    let r = Nvs::open(NS, true).and_then(|h| {
        h.set_blob("relays", &relay::encode(&now))?;
        h.commit()
    });
    match r {
        Ok(()) => *saved = now,
        Err(e) => warn!(target: TAG, "Failed to save the relays: {e}"),
    }
}

/// All routers of the network with the relays a map scan found for each (none = the library finds a path itself when
/// needed). Zigbee lock held, or the stack not started yet.
/// The third value: see `zgw_core::relay::better_parent`.
pub fn set_relays(list: Vec<(u16, Vec<u16>, Option<Option<u16>>)>) {
    let near = if running() { near() } else { Vec::new() };
    let mut g = PATHS.lock().unwrap();
    g.retain(|p| list.iter().any(|(d, ..)| *d == p.dst));
    for (dst, relays, parent) in list {
        let i = g.iter().position(|p| p.dst == dst).unwrap_or_else(|| {
            g.push(Path::new(dst));
            g.len() - 1
        });
        // Only for a router that loses packets: some answer with an incomplete table and work fine
        if let Some(p) = parent.filter(|p| p.is_none() || g[i].through.is_some() || is_lossy(dst)) {
            g[i].set_through(p);
        }
        g[i].set_relays(relays, near.iter().find(|n| n.0 == dst).map_or(127, |n| n.1));
    }
    drop(g);
    crate::sched::after(0, save_relays);
}

/// For diagnostics: each router's path and the way it uses now. Zigbee lock held.
pub fn paths() -> Vec<(Path, Via)> {
    let near = near();
    PATHS.lock().unwrap().iter_mut().map(|p| (p.via(&near), p.clone())).map(|(v, p)| (p, v)).collect()
}

pub fn sent_counts() -> Vec<(u16, u32, u32)> {
    SENT.lock().unwrap().clone()
}

/// Do many packets to `dst` get lost?
fn is_lossy(dst: u16) -> bool {
    SENT.lock().unwrap().iter().any(|&(d, ok, lost)| d == dst && relay::is_lossy(ok, lost))
}

/// How packets for router `dst` leave now; None = not a known router. Zigbee lock held.
fn via(dst: u16) -> Option<Via> {
    let near = near();
    PATHS.lock().unwrap().iter_mut().find(|p| p.dst == dst).map(|p| p.via(&near))
}

/// Next hop of the active route to `dst`.
fn route_hop(dst: u16) -> Option<u16> {
    routes().iter().find(|r| r.0 == dst && r.2 == 0).map(|r| r.1)
}

/// The router that carries packets to router `dst`; None = they go straight to it, or no path is known yet.
/// Zigbee lock held.
pub fn relay_for(dst: u16) -> Option<u16> {
    way_to(dst, WAY_MAX).first().copied()
}

/// Does the gateway hear router `dst` well and send straight to it? Zigbee lock held.
pub fn is_direct(dst: u16) -> bool {
    via(dst) == Some(Via::Direct) && near().iter().any(|n| n.0 == dst && !relay::is_weak(n.1))
}

/// The router next to `dst` that hands the packets to it, if the gateway picked one itself. Zigbee lock held.
pub fn through(dst: u16) -> Option<u16> {
    match via(dst)? {
        Via::Through(p) => Some(p),
        _ => None,
    }
}

/// Call before every packet to `dst`: make the library send it the way chosen for it. Zigbee lock held.
fn use_path(dst: u16) {
    let stale = {
        let mut g = STALE.lock().unwrap();
        let n = g.len();
        g.retain(|&d| d != dst);
        g.len() < n
    };
    if stale {
        unsafe { nwk_route_table_remove_by_dst(dst) };
    }
    let Some(way) = via(dst) else {
        if let Some((way, _)) = full_path(dst) {
            if route_hop(dst) != Some(way[0]) {
                unsafe { real_add_rev_route(dst, way[0], 0) };
            }
        }
        return;
    };
    if way == Via::Direct {
        return;
    }
    unsafe {
        let nb = nwk_neighbor_table_get_by_short(dst);
        if !nb.is_null() && nwk_neighbor_get_outgoing_cost(nb) != 0 {
            real_set_outgoing_cost(nb, 0);
        }
        if let Some(r) = (way != Via::Discover).then(|| relay_for(dst)).flatten() {
            if route_hop(dst) != Some(r) {
                real_add_rev_route(dst, r, 0);
            }
        }
    }
}

/// The switch count of the path to `dst`, to hand back to `count_sent` with the outcome.
fn path_gen(dst: u16) -> u16 {
    PATHS.lock().unwrap().iter().find(|p| p.dst == dst).map_or(0, |p| p.gen)
}

/// Count the outcome of a packet; after a loss the next one takes another way.
fn count_sent(dst: u16, ok: bool, gen: u16) {
    {
        let mut g = SENT.lock().unwrap();
        let i = g.iter().position(|c| c.0 == dst).unwrap_or_else(|| {
            g.push((dst, 0, 0));
            g.len() - 1
        });
        if ok { g[i].1 += 1 } else { g[i].2 += 1 }
    }
    // A battery device has no path of its own, but it may have moved to another parent: look for it again
    let switched = PATHS.lock().unwrap().iter_mut().find(|p| p.dst == dst).map_or(!ok, |p| p.sent(ok, gen));
    if switched {
        let mut g = STALE.lock().unwrap();
        if !g.contains(&dst) {
            g.push(dst);
        }
    }
}

/// A request to `dst` was given up before the library reported its outcome: take another way for the next one.
pub fn no_answer(dst: u16) {
    count_sent(dst, false, path_gen(dst));
}

/// The gateway's own routing table: (destination, next hop, status 0 active … 3 inactive). Zigbee lock held.
pub fn routes() -> Vec<(u16, u16, u8)> {
    let mut out = Vec::new();
    let mut it: z::ezb_nwk_info_iterator_t = std::ptr::null_mut();
    let mut r = z::ezb_nwk_route_info_t::default();
    while unsafe { z::ezb_nwk_get_next_route(&mut it, &mut r) } == z::EZB_ERR_NONE as i32 {
        out.push((r.dest_addr, r.next_hop_addr, r.flags.status() as u8));
    }
    out
}

/// The gateway's route records (source routes): (device, relays from the gateway out to the device). Zigbee lock held.
pub fn route_records() -> Vec<(u16, Vec<u16>)> {
    let mut out = Vec::new();
    let mut it: z::ezb_nwk_info_iterator_t = std::ptr::null_mut();
    let mut r = z::ezb_nwk_route_record_info_t::default();
    while unsafe { z::ezb_nwk_get_next_route_record(&mut it, &mut r) } == z::EZB_ERR_NONE as i32 {
        let n = (r.relay_count as usize).min(r.path.len());
        out.push((r.dest_address, r.path[..n].to_vec()));
    }
    out
}

// ---------- Sending ZCL commands ----------
/// Result of sending a unicast request to `addr`; shows the packet on the map when it went out.
fn sent(addr: u16, err: z::ezb_err_t) -> bool {
    let ok = err == z::EZB_ERR_NONE as i32;
    if ok {
        traffic(0, addr);
    }
    ok
}

/// The stack finished sending a unicast ZCL command (Zigbee task). Status 0 = the device acknowledged it (for a
/// sleeping device: it picked the packet up when it woke); otherwise it never got there (no route, no answer after the
/// retries, or a sleeping device that did not wake in time). `user` carries the device address and
/// the switch count of its path.
unsafe extern "C" fn zcl_confirm(cnf: *mut z::ezb_af_user_cnf_t, user: *mut c_void) {
    let (dst, gen) = (user as usize as u16, (user as usize >> 16) as u16);
    let ok = cnf.as_ref().is_some_and(|c| c.status == 0);
    count_sent(dst, ok, gen);
    delivery(dst, ok);
}

/// Ask the stack to report whether the command reached `addr` (see `zcl_confirm`).
fn confirm_ctx(addr: u16) -> z::ezb_zcl_cmd_cnf_ctx_t {
    z::ezb_zcl_cmd_cnf_ctx_t { cb: Some(zcl_confirm), user_ctx: (addr as usize | (path_gen(addr) as usize) << 16) as *mut c_void }
}

fn cmd_ctrl(addr: u16, ep: u8, cluster: u16) -> z::ezb_zcl_cmd_ctrl_t {
    let mut c = z::ezb_zcl_cmd_ctrl_t::default();
    c.dst_addr = short_dst(addr);
    c.dst_ep = ep;
    c.src_ep = EP_ID;
    c.cluster_id = cluster;
    c.cnf_ctx = confirm_ctx(addr);
    c
}

/// Read attributes. Returns false if sending failed.
pub fn read_attrs(addr: u16, ep: u8, cluster: u16, attrs: &[u16]) -> bool {
    let mut buf = attrs.to_vec();
    let mut cmd = z::ezb_zcl_read_attr_cmd_t::default();
    cmd.cmd_ctrl = cmd_ctrl(addr, ep, cluster);
    cmd.payload.attr_number = buf.len() as u8;
    cmd.payload.attr_field = buf.as_mut_ptr();
    sent(addr, unsafe { z::ezb_zcl_read_attr_cmd_req(&cmd) })
}

pub fn config_report(addr: u16, ep: u8, cluster: u16, recs: &[ReportCfg]) -> bool {
    let mut rec: Vec<z::ezb_zcl_config_report_record_t> = recs
        .iter()
        .map(|&(attr, typ, min, max, change)| {
            let mut r = z::ezb_zcl_config_report_record_t::default();
            r.direction = z::EZB_ZCL_REPORTING_SEND as u8;
            r.attr_id = attr;
            r.__bindgen_anon_1.client.attr_type = typ;
            r.__bindgen_anon_1.client.min_interval = min;
            r.__bindgen_anon_1.client.max_interval = max;
            r.__bindgen_anon_1.client.reportable_change.u64_ = change;
            r
        })
        .collect();
    let mut cmd = z::ezb_zcl_config_report_cmd_t::default();
    cmd.cmd_ctrl = cmd_ctrl(addr, ep, cluster);
    cmd.payload.record_number = rec.len() as u16;
    cmd.payload.record_field = rec.as_mut_ptr();
    sent(addr, unsafe { z::ezb_zcl_config_report_cmd_req(&cmd) })
}

/// On/off/toggle, requesting a Default Response to know the device received it.
pub fn onoff(addr: u16, ep: u8, cmd: OnOff) -> bool {
    let mut c = z::ezb_zcl_on_off_cmd_t::default();
    c.cmd_ctrl = cluster_ctrl(addr, ep);
    let err = unsafe {
        match cmd {
            OnOff::On => z::ezb_zcl_on_off_on_cmd_req(&c),
            OnOff::Off => z::ezb_zcl_on_off_off_cmd_req(&c),
            OnOff::Toggle => z::ezb_zcl_on_off_toggle_cmd_req(&c),
        }
    };
    sent(addr, err)
}

/// The gateway's own IEEE address (little-endian).
pub fn own_ieee() -> [u8; 8] {
    let mut e = z::ezb_extaddr_t::default();
    unsafe { z::ezb_get_extended_address(&mut e) };
    eui(&e)
}

fn cluster_ctrl(addr: u16, ep: u8) -> z::ezb_zcl_cluster_cmd_ctrl_t {
    let mut c = z::ezb_zcl_cluster_cmd_ctrl_t::default();
    c.dst_addr = short_dst(addr);
    c.dst_ep = ep;
    c.src_ep = EP_ID;
    c.dis_default_rsp = false;
    c.cnf_ctx = confirm_ctx(addr);
    c
}

/// IAS Zone: write the gateway's address into IAS_CIE_Address (0x0010) so the sensor enrolls with it.
pub fn write_cie_addr(addr: u16, ep: u8) -> bool {
    let mut ieee = own_ieee();
    let mut attr = z::ezb_zcl_attribute_t::default();
    attr.id = 0x0010;
    attr.data.type_ = 0xF0; // EUI64
    attr.data.size = 8;
    attr.data.value = ieee.as_mut_ptr() as *mut c_void;
    let mut cmd = z::ezb_zcl_write_attr_cmd_t::default();
    cmd.cmd_ctrl = cmd_ctrl(addr, ep, 0x0500);
    cmd.payload.attr_number = 1;
    cmd.payload.attr_field = &mut attr;
    sent(addr, unsafe { z::ezb_zcl_write_attr_cmd_req(&cmd) })
}

/// IAS Zone: answer a Zone Enroll Request with "success", zone id 1.
pub fn enroll_response(addr: u16, ep: u8) -> bool {
    let mut cmd = z::ezb_zcl_ias_zone_enroll_rsp_cmd_t::default();
    cmd.cmd_ctrl = cluster_ctrl(addr, ep);
    cmd.payload.enroll_rsp_code = 0;
    cmd.payload.zone_id = 1;
    sent(addr, unsafe { z::ezb_zcl_ias_zone_enroll_cmd_resp(&cmd) })
}

/// Window covering command (Up/Open 0x00, Down/Close 0x01, Stop 0x02, Go To Lift Percentage 0x05).
pub fn cover(addr: u16, ep: u8, c: Cover) -> bool {
    let mut cmd = z::ezb_zcl_window_covering_movement_cmd_t::default();
    cmd.cmd_ctrl = cluster_ctrl(addr, ep);
    cmd.cmd_id = match c {
        Cover::Open => 0,
        Cover::Close => 1,
        Cover::Stop => 2,
        Cover::Lift(p) | Cover::Position(p) => {
            // Position should have become Lift in devices::cover; if not, send it the ZCL way
            cmd.payload.lift_percentage = if matches!(c, Cover::Position(_)) { 100 - p.min(100) } else { p.min(100) };
            5
        }
    };
    sent(addr, unsafe { z::ezb_zcl_window_covering_movement_cmd_req(&cmd) })
}

// ---------- Sending ZDO requests (with callback) ----------
/// The device answered a ZDO request (`r` is the stack's result pointer).
macro_rules! answered {
    ($r:expr) => {
        $r.as_ref().is_some_and(|r| r.error == z::EZB_ERR_NONE as i32 && !r.rsp.is_null())
    };
}

/// Callback context: (callback, caller's number, device the request went to, switch count of its path).
type Ctx<T> = (Cb<T>, u32, u16, u16);

fn pack<T>(cb: Cb<T>, ctx: u32, addr: u16) -> *mut c_void {
    Box::into_raw(Box::new((cb, ctx, addr, path_gen(addr)))) as *mut c_void
}

/// Take back the context in the stack's callback: mark the request as delivered or lost on the map, and when the
/// device answered, show its reply travelling back. `must` = every device answers this request, so silence is a loss.
unsafe fn unpack<T>(p: *mut c_void, answered: bool, must: bool) -> (Cb<T>, u32) {
    let (cb, ctx, addr, gen) = *Box::from_raw(p as *mut Ctx<T>);
    if answered || must {
        count_sent(addr, answered, gen);
    }
    delivery(addr, answered);
    if answered {
        traffic(addr, 0);
    }
    (cb, ctx)
}

/// Send the request; on send failure the context is freed (the callback will not be called).
fn send(addr: u16, err: z::ezb_err_t, ctx: *mut c_void, free: unsafe fn(*mut c_void)) -> bool {
    if err != z::EZB_ERR_NONE as i32 {
        unsafe { free(ctx) };
        return false;
    }
    traffic(0, addr);
    true
}

/// The request was never sent: just free the context.
unsafe fn free_ctx<T>(p: *mut c_void) {
    drop(Box::from_raw(p as *mut Ctx<T>));
}

/// Bind cluster `cluster` on the device's endpoint `src_ep` to the gateway's endpoint. Result: response status.
pub fn bind_req(addr: u16, ieee: [u8; 8], src_ep: u8, cluster: u16, cb: Cb<u8>, ctx: u32) -> bool {
    unsafe extern "C" fn tramp(r: *const z::ezb_zdp_bind_req_result_t, user: *mut c_void) {
        let (cb, ctx) = unpack::<u8>(user, answered!(r), true);
        let res = r.as_ref().filter(|r| r.error == z::EZB_ERR_NONE as i32 && !r.rsp.is_null()).map(|r| (*r.rsp).status);
        cb(res, ctx);
    }
    let mut req = z::ezb_zdo_bind_req_t::default();
    use_path(addr);
    req.dst_nwk_addr = addr;
    req.field.src_addr.__bindgen_anon_1.u8_ = ieee;
    req.field.src_ep = src_ep;
    req.field.cluster_id = cluster;
    req.field.dst_addr_mode = 0x03;
    req.field.dst_ep = EP_ID;
    unsafe { z::ezb_get_extended_address(&mut req.field.dst_addr.extended_addr) };
    req.cb = Some(tramp);
    req.user_ctx = pack(cb, ctx, addr);
    let user = req.user_ctx;
    send(addr, unsafe { z::ezb_zdo_bind_req(&req) }, user, free_ctx::<u8>)
}

/// Request the endpoint list. Result: the endpoints (None on error or non-zero status).
pub fn active_ep_req(addr: u16, cb: Cb<Vec<u8>>, ctx: u32) -> bool {
    unsafe extern "C" fn tramp(r: *const z::ezb_zdo_active_ep_req_result_t, user: *mut c_void) {
        let (cb, ctx) = unpack::<Vec<u8>>(user, answered!(r), true);
        let res = r
            .as_ref()
            .filter(|r| r.error == z::EZB_ERR_NONE as i32 && !r.rsp.is_null())
            .map(|r| &*r.rsp)
            .filter(|rsp| rsp.status == 0)
            .map(|rsp| {
                if rsp.active_ep_list.is_null() {
                    Vec::new()
                } else {
                    std::slice::from_raw_parts(rsp.active_ep_list, rsp.active_ep_count as usize).to_vec()
                }
            });
        cb(res, ctx);
    }
    let mut req = z::ezb_zdo_active_ep_req_t::default();
    use_path(addr);
    req.dst_nwk_addr = addr;
    req.field.nwk_addr_of_interest = addr;
    req.cb = Some(tramp);
    req.user_ctx = pack(cb, ctx, addr);
    let user = req.user_ctx;
    send(addr, unsafe { z::ezb_zdo_active_ep_req(&req) }, user, free_ctx::<Vec<u8>>)
}

pub fn simple_desc_req(addr: u16, ep: u8, cb: Cb<Clusters>, ctx: u32) -> bool {
    unsafe extern "C" fn tramp(r: *const z::ezb_zdo_simple_desc_req_result_t, user: *mut c_void) {
        let (cb, ctx) = unpack::<Clusters>(user, answered!(r), true);
        let res = r
            .as_ref()
            .filter(|r| r.error == z::EZB_ERR_NONE as i32 && !r.rsp.is_null())
            .map(|r| &*r.rsp)
            .filter(|rsp| rsp.status == 0)
            .map(|rsp| {
                let d = &rsp.desc;
                let (ni, no) = (d.app_input_cluster_count as usize, d.app_output_cluster_count as usize);
                if d.app_cluster_list.is_null() {
                    return (Vec::new(), Vec::new());
                }
                let all = std::slice::from_raw_parts(d.app_cluster_list, ni + no);
                (all[..ni].to_vec(), all[ni..].to_vec())
            });
        cb(res, ctx);
    }
    let mut req = z::ezb_zdo_simple_desc_req_t::default();
    use_path(addr);
    req.dst_nwk_addr = addr;
    req.field.nwk_addr_of_interest = addr;
    req.field.endpoint = ep;
    req.cb = Some(tramp);
    req.user_ctx = pack(cb, ctx, addr);
    let user = req.user_ctx;
    send(addr, unsafe { z::ezb_zdo_simple_desc_req(&req) }, user, free_ctx::<Clusters>)
}

/// Mgmt_Lqi_req: request a router's neighbor table (from index `start`).
pub fn lqi_req(addr: u16, start: u8, cb: Cb<LqiRsp>, ctx: u32) -> bool {
    unsafe extern "C" fn tramp(r: *const z::ezb_zdo_nwk_mgmt_lqi_req_result_t, user: *mut c_void) {
        let (cb, ctx) = unpack::<LqiRsp>(user, answered!(r), true);
        let res = r
            .as_ref()
            .filter(|r| r.error == z::EZB_ERR_NONE as i32 && !r.rsp.is_null())
            .map(|r| &*r.rsp)
            .filter(|rsp| rsp.status == 0)
            .map(|rsp| {
                let list = if rsp.neighbor_table_list.is_null() {
                    &[][..]
                } else {
                    std::slice::from_raw_parts(rsp.neighbor_table_list, rsp.neighbor_table_list_count as usize)
                };
                LqiRsp {
                    entries: rsp.neighbor_table_entries,
                    start_index: rsp.start_index,
                    list: list
                        .iter()
                        .map(|e| LqiEntry {
                            ext_pan_id: eui(&e.extended_pan_id),
                            ieee: eui(&e.extended_addr),
                            nwk_addr: e.nwk_addr,
                            device_type: e.device_type(),
                            relation: e.affinity(),
                            lqi: e.lqa,
                        })
                        .collect(),
                }
            });
        cb(res, ctx);
    }
    let mut req = z::ezb_zdo_nwk_mgmt_lqi_req_t::default();
    use_path(addr);
    req.dst_nwk_addr = addr;
    req.field.start_index = start;
    req.cb = Some(tramp);
    req.user_ctx = pack(cb, ctx, addr);
    let user = req.user_ctx;
    send(addr, unsafe { z::ezb_zdo_nwk_mgmt_lqi_req(&req) }, user, free_ctx::<LqiRsp>)
}

/// Mgmt_Rtg_req: request a router's routing table (from index `start`): for each destination, the next hop.
pub fn rtg_req(addr: u16, start: u8, cb: Cb<RtgRsp>, ctx: u32) -> bool {
    unsafe extern "C" fn tramp(r: *const z::ezb_zdo_nwk_mgmt_rtg_req_result_t, user: *mut c_void) {
        let (cb, ctx) = unpack::<RtgRsp>(user, answered!(r), false); // many routers ignore it
        let res = r
            .as_ref()
            .filter(|r| r.error == z::EZB_ERR_NONE as i32 && !r.rsp.is_null())
            .map(|r| &*r.rsp)
            .map(|rsp| {
                let list = if rsp.status != 0 || rsp.routing_table_list.is_null() {
                    &[][..]
                } else {
                    std::slice::from_raw_parts(rsp.routing_table_list, rsp.routing_table_list_count as usize)
                };
                RtgRsp {
                    status: rsp.status,
                    entries: rsp.routing_table_entries,
                    start_index: rsp.start_index,
                    list: list
                        .iter()
                        .map(|e| RtgEntry { dst: e.dst_addr, status: e.route_status() as u8, next_hop: e.next_hop_addr })
                        .collect(),
                }
            });
        cb(res, ctx);
    }
    let mut req = z::ezb_zdo_nwk_mgmt_rtg_req_t::default();
    use_path(addr);
    req.dst_nwk_addr = addr;
    req.field.start_index = start;
    req.cb = Some(tramp);
    req.user_ctx = pack(cb, ctx, addr);
    let user = req.user_ctx;
    send(addr, unsafe { z::ezb_zdo_nwk_mgmt_rtg_req(&req) }, user, free_ctx::<RtgRsp>)
}

// ---------- Receiving packets ----------
unsafe extern "C" fn raw_frame_handler(f: *const z::ezb_zcl_raw_frame_t) -> bool {
    let Some(f) = f.as_ref() else { return false };
    let Some(h) = f.header.as_ref() else { return false };
    if h.src_addr.addr_mode as u32 != z::ezb_addr_mode_e_EZB_ADDR_MODE_SHORT {
        return false;
    }
    let payload =
        if f.payload.is_null() { &[][..] } else { std::slice::from_raw_parts(f.payload, f.payload_length as usize) };
    traffic(h.src_addr.u.short_addr, 0);
    use_path(h.src_addr.u.short_addr); // the library's answer to this packet must find the way back
    devices::on_frame(&Frame {
        src: h.src_addr.u.short_addr,
        src_ep: h.src_ep,
        cluster: h.cluster_id,
        fc: h.fc,
        cmd: h.cmd_id,
        tsn: h.tsn,
        rssi: h.rssi,
        lqi: h.lqi,
        payload,
    });
    false // let the stack continue processing as usual
}

unsafe extern "C" fn zcl_action_handler(id: z::ezb_zcl_core_action_callback_id_t, msg: *mut c_void) {
    if id != z::ezb_zcl_core_action_callback_id_e_EZB_ZCL_CORE_READ_ATTR_RSP_CB_ID {
        return;
    }
    let Some(m) = (msg as *mut z::ezb_zcl_cmd_read_attr_rsp_message_t).as_mut() else { return };
    m.out.result = 0; // EZB_ZCL_STATUS_SUCCESS
    let Some(h) = m.in_.header.as_ref() else { return };
    if m.info.cluster_id != z::ezb_zcl_cluster_id_e_EZB_ZCL_CLUSTER_ID_BASIC as u16
        || h.src_addr.addr_mode as u32 != z::ezb_addr_mode_e_EZB_ADDR_MODE_SHORT
    {
        return;
    }
    let (mut manuf, mut model, mut power) = (String::new(), String::new(), None);
    let mut v = m.in_.variables;
    while let Some(var) = v.as_ref() {
        if var.status == 0 && !var.attr_value.is_null() {
            let p = var.attr_value as *const u8;
            let zstr = || {
                let n = *p as usize;
                let n = if n == 0xff { 0 } else { n };
                zgw_core::zcl::zcl_string(std::slice::from_raw_parts(p, n + 1), 32)
            };
            match var.attr_id {
                0x0004 => manuf = zstr(),
                0x0005 => model = zstr(),
                0x0007 => power = Some(*p),
                _ => {}
            }
        }
        v = var.next;
    }
    devices::on_basic_rsp(h.src_addr.u.short_addr, &manuf, &model, power);
}

// ---------- Stack signals ----------
const EVENTS: usize = 40;
static EVENT_LOG: Mutex<VecDeque<Event>> = Mutex::new(VecDeque::new());

fn log_event(text: String) {
    info!(target: TAG, "{text}");
    let mut g = EVENT_LOG.lock().unwrap();
    if let Some(e) = g.front_mut().filter(|e| e.text == text) {
        e.time_us = now_us();
        e.count += 1;
        return;
    }
    g.truncate(EVENTS - 1);
    g.push_front(Event { time_us: now_us(), text, count: 1 });
}

/// Newest first.
pub fn events() -> Vec<Event> {
    EVENT_LOG.lock().unwrap().iter().cloned().collect()
}

fn record_join(short_addr: u16, ieee: [u8; 8]) {
    {
        let mut g = INFO.lock().unwrap();
        let j = &mut g.info.joins;
        // One entry per device: it gets a new address each time it joins
        j.retain(|x| x.ieee != ieee && x.short_addr != short_addr);
        j.insert(0, Join { short_addr, ieee, time_us: now_us() });
        j.truncate(RECENT_JOINS);
    }
    emit(&format!("{{\"type\":\"device_joined\",\"short_addr\":{short_addr},\"ieee\":\"{}\"}}", eui64::format(&ieee)));
}

fn emit_permit(seconds: u8) {
    let i = info();
    emit(
        &serde_json::json!({
            "type": "permit_join",
            "seconds": seconds,
            "total": i.permit_total_s,
            "via": i.permit_via,
            "asked": i.permit_asked,
            "on": i.permit_on,
        })
        .to_string(),
    );
}

/// The library opened or closed the gateway's own invitation. While pairing is open that is only a turn of ours.
fn record_permit(duration: u8) {
    if permit_open() {
        return;
    }
    if duration > 0 {
        // Another device of the network opened pairing
        let mut g = INFO.lock().unwrap();
        g.permit_deadline_us = now_us() + duration as i64 * 1_000_000;
        g.info.permit_total_s = duration as u16;
    }
    info!(target: TAG, "Pairing {}", if duration > 0 { "opened by another device" } else { "closed" });
    emit_permit(duration);
}

/// Called in the Zigbee task: copy the network parameters.
fn update_network_info(prefix: &str) {
    let ext = ext_pan_id();
    let (channel, pan, short) =
        unsafe { (z::ezb_nwk_get_current_channel(), z::ezb_nwk_get_panid(), z::ezb_nwk_get_short_address()) };
    {
        let mut g = INFO.lock().unwrap();
        g.info.state = State::Running;
        g.info.channel = channel;
        g.info.pan_id = pan;
        g.info.short_addr = short;
        g.info.ext_pan_id = ext;
    }
    on_network_ready();
    info!(
        target: TAG,
        "{prefix}: PAN ID 0x{pan:04x}, Ext PAN ID 0x{:016x}, channel {channel}, address 0x{short:04x}",
        u64::from_le_bytes(ext)
    );
}

fn on_network_ready() {
    static DONE: std::sync::Once = std::sync::Once::new();
    DONE.call_once(|| {
        unsafe {
            z::ezb_zcl_core_action_handler_register(Some(zcl_action_handler));
            z::ezb_zcl_raw_command_handler_register(Some(raw_frame_handler));
        }
        let saved = Nvs::open(NS, false).ok().and_then(|h| h.get_u8("tx_dbm")).map(|v| v as i8);
        if let Some(p) = saved.filter(|p| TX_POWER_RANGE.contains(p)) {
            unsafe { z::ezb_set_tx_power(p) };
            info!(target: TAG, "Transmit power {p} dBm (saved setting)");
        }
        load_relays();
        devices::on_network_ready();
    });
}

/// New network: pick the channel with the least WiFi on it before forming. The WiFi scan blocks for a few seconds,
/// so it runs in its own task; this is the only time a channel can be chosen without devices having to follow.
fn form_on_quiet_channel(mode: u8) {
    crate::util::spawn(c"zb_form", 4096, 4, move || {
        let ch = crate::wifi::scan_channels().map(|aps| zgw_core::channel::best(&aps)).unwrap_or(15);
        info!(target: TAG, "Forming the network on channel {ch} (least WiFi)");
        locked(|| unsafe {
            z::ezb_bdb_set_primary_channel_set(1 << ch);
            z::ezb_bdb_start_top_level_commissioning(mode);
        });
    });
}

fn commissioning_retry(mode: u8) {
    crate::sched::after(1000, move || {
        locked(|| unsafe { z::ezb_bdb_start_top_level_commissioning(mode) });
    });
}

fn signal_name(t: z::ezb_app_signal_type_t) -> &'static str {
    cstr_ptr(unsafe { z::ezb_app_signal_to_string(t) })
}

unsafe extern "C" fn app_signal_handler(sig: *const z::ezb_app_signal_t) -> bool {
    let t = z::ezb_app_signal_get_type(sig);
    let params = z::ezb_app_signal_get_params(sig);
    const INIT: u8 = z::ezb_bdb_comm_mode_e_EZB_BDB_MODE_INITIALIZATION as u8;
    const FORM: u8 = z::ezb_bdb_comm_mode_e_EZB_BDB_MODE_NETWORK_FORMATION as u8;
    match t as u32 {
        z::ezb_app_signal_type_e_EZB_ZDO_SIGNAL_SKIP_STARTUP => {
            info!(target: TAG, "Initializing Zigbee stack");
            z::ezb_bdb_start_top_level_commissioning(INIT);
        }
        z::ezb_app_signal_type_e_EZB_BDB_SIGNAL_DEVICE_FIRST_START | z::ezb_app_signal_type_e_EZB_BDB_SIGNAL_DEVICE_REBOOT => {
            let status = *(params as *const u8);
            if status != 0 {
                warn!(target: TAG, "{} failed (0x{status:02x}), retrying in 1 second", signal_name(t));
                commissioning_retry(INIT);
            } else if z::ezb_bdb_is_factory_new() {
                info!(target: TAG, "No network yet, forming a new network");
                form_on_quiet_channel(FORM);
            } else {
                // Do not open pairing automatically on restart: only when the user asks
                update_network_info("Reusing existing network");
            }
        }
        z::ezb_app_signal_type_e_EZB_BDB_SIGNAL_FORMATION => {
            let status = *(params as *const u8);
            if status == 0 {
                update_network_info("New network formed");
            } else {
                warn!(target: TAG, "Network formation failed (0x{status:02x}), retrying in 1 second");
                commissioning_retry(FORM);
            }
        }
        z::ezb_app_signal_type_e_EZB_ZDO_SIGNAL_DEVICE_ANNCE => {
            let p = &*(params as *const z::ezb_zdo_signal_device_annce_params_t);
            let ieee = eui(&p.device_addr);
            log_event(format!("{} announced itself as 0x{:04x}, capability 0x{:02x}", eui64::format(&ieee), p.short_addr, p.capability));
            set_joined(ieee, p.short_addr);
            record_join(p.short_addr, ieee);
            devices::on_announce(p.short_addr, ieee);
        }
        z::ezb_app_signal_type_e_EZB_ZDO_SIGNAL_DEVICE_UPDATE => {
            let p = &*(params as *const z::ezb_zdo_signal_device_update_params_t);
            let how = match p.status as u32 {
                0 => "rejoined with the network key",
                1 => "joined as new",
                2 => "left",
                3 => "rejoined without the network key",
                _ => "updated",
            };
            let ieee = eui(&p.device_addr);
            if p.status == 2 {
                // The message about the old address may come after the device joined again under a new one
                set_child(p.short_addr, 0x0000, None);
                nwk_route_table_remove_by_dst(p.short_addr);
            } else {
                set_child(p.short_addr, p.parent_short, Some(ieee));
                drop_old_addresses(ieee, p.short_addr);
                match p.tc_action as u32 {
                    z::ezb_zdo_tc_action_e_EZB_ZDO_TC_ACTION_ACCEPT => set_joined(ieee, p.short_addr),
                    z::ezb_zdo_tc_action_e_EZB_ZDO_TC_ACTION_IGNORE if p.status == 1 && permit_open() => {
                        retry_join(ieee, p.short_addr, p.parent_short)
                    }
                    _ => {}
                }
            }
            log_event(format!(
                "{} {how} as 0x{:04x} through 0x{:04x}, pairing {}, action {}",
                eui64::format(&ieee),
                p.short_addr,
                p.parent_short,
                if permit_open() { "open" } else { "closed" },
                p.tc_action as u32
            ));
        }
        z::ezb_app_signal_type_e_EZB_ZDO_SIGNAL_DEVICE_AUTHORIZED => {
            let p = &*(params as *const z::ezb_zdo_signal_device_authorized_params_t);
            log_event(format!(
                "{} 0x{:04x} authorization type {} status {}",
                eui64::format(&eui(&p.device_addr)),
                p.short_addr,
                p.type_ as u32,
                p.status as u32
            ));
        }
        z::ezb_app_signal_type_e_EZB_ZDO_SIGNAL_LEAVE_INDICATION => {
            let p = &*(params as *const z::ezb_zdo_signal_leave_indication_params_t);
            log_event(format!("{} 0x{:04x} said it leaves (type {})", eui64::format(&eui(&p.device_addr)), p.short_addr, p.leave_type as u32));
        }
        z::ezb_app_signal_type_e_EZB_ZDO_SIGNAL_DEVICE_UNAVAILABLE => {
            let p = &*(params as *const z::ezb_zdo_signal_device_unavailable_params_t);
            if let Some(c) = CHILDREN.lock().unwrap().iter_mut().find(|c| c.addr == p.short_addr) {
                c.plain = !c.plain;
            }
            log_event(format!("0x{:04x} could not be reached", p.short_addr));
        }
        z::ezb_app_signal_type_e_EZB_NWK_SIGNAL_PERMIT_JOIN_STATUS => {
            record_permit(*(params as *const u8));
        }
        z::ezb_app_signal_type_e_EZB_NWK_SIGNAL_NETWORK_STATUS => {
            let p = &*(params as *const z::ezb_nwk_signal_network_status_params_t);
            log_event(format!("Path problem reported: code 0x{:02x} about 0x{:04x}", p.status, { p.network_addr }));
        }
        _ => log_event(format!("Zigbee signal: {} (0x{t:02x})", signal_name(t))),
    }
    true
}

fn create_gateway_endpoint() -> Result<(), &'static str> {
    unsafe {
        let dev = z::ezb_af_create_device_desc();
        let mut cfg = z::ezb_zha_custom_gateway_config_t::default();
        cfg.basic_cfg.zcl_version = z::EZB_ZCL_BASIC_ZCL_VERSION_DEFAULT_VALUE as u8;
        cfg.basic_cfg.power_source = z::EZB_ZCL_BASIC_POWER_SOURCE_DEFAULT_VALUE as u8;
        cfg.identify_cfg.identify_time = z::EZB_ZCL_IDENTIFY_IDENTIFY_TIME_DEFAULT_VALUE as u16;
        let ep = z::ezb_zha_create_custom_gateway(EP_ID, &cfg);
        let basic = z::ezb_af_endpoint_get_cluster_desc(
            ep,
            z::ezb_zcl_cluster_id_e_EZB_ZCL_CLUSTER_ID_BASIC as u16,
            z::EZB_ZCL_CLUSTER_SERVER as u8,
        );
        z::ezb_zcl_basic_cluster_desc_add_attr(basic, 0x0004, MANUFACTURER.as_ptr() as *const c_void);
        z::ezb_zcl_basic_cluster_desc_add_attr(basic, 0x0005, MODEL.as_ptr() as *const c_void);
        if z::ezb_af_device_add_endpoint_desc(dev, ep) != z::EZB_ERR_NONE as i32 {
            return Err("Failed to add endpoint");
        }
        if z::ezb_af_device_desc_register(dev) != z::EZB_ERR_NONE as i32 {
            return Err("Failed to register device");
        }
    }
    Ok(())
}

fn zigbee_task() {
    let mut cfg = z::esp_zigbee_config_t::default();
    cfg.device_config.device_type = z::ezb_nwk_device_type_t_EZB_NWK_DEVICE_TYPE_COORDINATOR;
    cfg.device_config.install_code_policy = false;
    cfg.device_config.__bindgen_anon_1.zczr_config = z::esp_zigbee_zczr_config_s { max_children: MAX_CHILDREN };
    // Zigbee stores network data in the shared NVS partition (same as the C build)
    cfg.platform_config.storage_partition_name = c"nvs".as_ptr();
    cfg.platform_config.radio_config.radio_mode = z::esp_zigbee_radio_mode_t_ESP_ZIGBEE_RADIO_MODE_NATIVE;

    if unsafe { z::esp_zigbee_init(&cfg) } != sys::ESP_OK {
        error!(target: TAG, "Zigbee initialization failed");
        INFO.lock().unwrap().info.state = State::Error;
        return;
    }
    unsafe {
        z::ezb_aps_secur_enable_distributed_security(false);
        // Devices that lost the network (missed a channel change, parent gone) come back with a Trust Center rejoin.
        // Most Tuya devices hold only the well-known link key, so without this they could only come back by re-pairing.
        z::ezb_secur_tcpol_set_allow_rejoins_with_well_known_key(true);
        // By default a new device that has not got its own link key after about 14 s is thrown out again. Behind a weak
        // router that is often too short, and the device joined and was reset over and over. It still gets the key
        // whenever it asks.
        z::ezb_secur_set_tclk_exchange_required(false);
        assert_eq!(z::ezb_bdb_set_primary_channel_set(PRIMARY_CHANNEL_MASK), 0);
        assert_eq!(z::ezb_bdb_set_secondary_channel_set(SECONDARY_CHANNEL_MASK), 0);
        assert_eq!(z::ezb_app_signal_add_handler(Some(app_signal_handler)), 0);
    }
    if let Err(e) = create_gateway_endpoint() {
        error!(target: TAG, "{e}");
        INFO.lock().unwrap().info.state = State::Error;
        return;
    }
    unsafe {
        sys::esp!(z::esp_zigbee_start(false)).expect("esp_zigbee_start");
        z::esp_zigbee_launch_mainloop();
        z::esp_zigbee_deinit();
    }
}

/// Start the Zigbee stack as Coordinator in a dedicated task.
pub fn start() {
    INFO.lock().unwrap().info.state = State::Starting;
    crate::util::spawn(c"zigbee_main", 6144, 5, zigbee_task);
}

// ---------- Pairing ----------
/// Counts the times pairing was opened or closed: jobs left from an earlier one stop
static PAIRING: AtomicU32 = AtomicU32::new(0);
/// The gateway itself invites new devices right now
static INVITING: AtomicBool = AtomicBool::new(false);

extern "C" {
    /// Opens / closes the gateway's own invitation only.
    fn nwk_permit_joining(seconds: u8) -> i32;
    #[link_name = "__real_nwk_is_permit_joining"]
    fn real_is_permit_joining() -> bool;
}

/// The library asks this when a router reports a new device, and turns the device away on "no". Its own answer is
/// whether the gateway itself invites devices; ours is whether pairing is open at all.
#[no_mangle]
unsafe extern "C" fn __wrap_nwk_is_permit_joining() -> bool {
    permit_open() || real_is_permit_joining()
}

/// Open pairing for `seconds` seconds (max 254), 0 to close. Every router is asked one by one and has to confirm, the
/// gateway itself takes turns (see `zgw_core::pairing`). `via`: open only on this device (a router, or 0x0000 for the
/// gateway itself) so a new device has no choice but to take it as its parent.
pub fn permit_join(seconds: u8, via: Option<u16>) -> Result<(), PermitErr> {
    if !running() {
        return Err(PermitErr::NotRunning);
    }
    let routers: Vec<u16> = match via {
        _ if seconds == 0 => Vec::new(),
        Some(0x0000) => Vec::new(),
        Some(v) => vec![v],
        None => PATHS.lock().unwrap().iter().map(|p| p.dst).collect(),
    };
    let zb = lock(Some(2000)).ok_or(PermitErr::Busy)?;
    let id = PAIRING.fetch_add(1, Ordering::SeqCst) + 1;
    {
        let mut g = INFO.lock().unwrap();
        g.permit_deadline_us = if seconds > 0 { now_us() + seconds as i64 * 1_000_000 } else { 0 };
        g.info.permit_via = via.filter(|_| seconds > 0);
        g.info.permit_asked = routers.len();
        g.info.permit_on.clear();
        if seconds > 0 {
            g.info.permit_total_s = seconds as u16;
        }
    }
    // Close everywhere (broadcast): to stop, or so that only `via` is open
    if seconds == 0 || via.is_some() {
        let err = unsafe { z::ezb_bdb_close_network() };
        if err != z::EZB_ERR_NONE as i32 {
            error!(target: TAG, "Closing pairing failed (0x{err:04x})");
            INFO.lock().unwrap().permit_deadline_us = 0;
            return Err(PermitErr::Failed);
        }
    }
    unsafe { nwk_permit_joining(0) };
    INVITING.store(false, Ordering::SeqCst);
    drop(zb);
    if seconds > 0 {
        info!(target: TAG, "Pairing open for {seconds} seconds, asking {} routers", routers.len());
        invite_turn(id);
        // Let the broadcast spread, or the "close" could reach the chosen router after its "open"
        let wait = if via.is_some() { 1500 } else { 0 };
        let routers: Vec<_> = routers.into_iter().map(|r| (r, is_lossy(r))).collect();
        for (i, (r, after_s)) in zgw_core::pairing::open_after_s(&routers).into_iter().enumerate() {
            let ms = wait + after_s as u64 * 1000 + i as u64 * PERMIT_GAP_MS;
            crate::sched::after(ms, move || ask_permit(id, r, PERMIT_TRIES));
        }
    }
    emit_permit(seconds);
    Ok(())
}

const PERMIT_TRIES: u8 = 3;
const PERMIT_GAP_MS: u64 = 200;

/// Every second while pairing is open: let the gateway itself invite devices when it is its turn.
fn invite_turn(id: u32) {
    if PAIRING.load(Ordering::SeqCst) != id {
        return;
    }
    let i = info();
    let want = i.permit_left_s > 0
        && match i.permit_via {
            Some(v) => v == 0x0000,
            None => {
                let elapsed = i.permit_total_s.saturating_sub(i.permit_left_s);
                zgw_core::pairing::gateway_invites(elapsed, i.permit_asked, i.permit_on.len())
            }
        };
    if INVITING.swap(want, Ordering::SeqCst) != want {
        locked(|| unsafe { nwk_permit_joining(if want { i.permit_left_s.min(254) as u8 } else { 0 }) });
    }
    if i.permit_left_s > 0 {
        crate::sched::after(1000, move || invite_turn(id));
    } else {
        info!(target: TAG, "Pairing closed");
        emit_permit(0);
    }
}

/// What a pairing request carries to its answer: pairing number, router, tries left, switch count of its path.
type PermitCtx = (u32, u16, u8, u16);

/// Ask router `dst` to open pairing for the time left (Mgmt_Permit_Joining_req).
fn ask_permit(id: u32, dst: u16, tries: u8) {
    let left = info().permit_left_s.min(254) as u8;
    if PAIRING.load(Ordering::SeqCst) != id || left == 0 || tries == 0 {
        return;
    }
    let sent = locked(|| unsafe {
        use_path(dst);
        let ctx: PermitCtx = (id, dst, tries - 1, path_gen(dst));
        let mut req = z::ezb_zdo_nwk_mgmt_permit_joining_req_t::default();
        req.dst_nwk_addr = dst;
        req.field.permit_duration = left;
        req.field.tc_significance = 1;
        req.cb = Some(permit_rsp);
        req.user_ctx = Box::into_raw(Box::new(ctx)) as *mut c_void;
        let user = req.user_ctx;
        let err = z::ezb_zdo_nwk_mgmt_permit_joining_req(&req);
        if err != z::EZB_ERR_NONE as i32 {
            drop(Box::from_raw(user as *mut PermitCtx)); // the callback will not come
        }
        sent(dst, err)
    });
    if !sent {
        crate::sched::after(1000, move || ask_permit(id, dst, tries - 1));
    }
}

/// A router answered the request to open pairing, or it timed out.
unsafe extern "C" fn permit_rsp(r: *const z::ezb_zdo_nwk_mgmt_permit_joining_req_result_t, user: *mut c_void) {
    let (id, dst, tries, gen) = *Box::from_raw(user as *mut PermitCtx);
    let answered = answered!(r);
    count_sent(dst, answered, gen);
    delivery(dst, answered);
    if PAIRING.load(Ordering::SeqCst) != id {
        return;
    }
    if !answered {
        warn!(target: TAG, "0x{dst:04x} did not confirm opening pairing ({tries} tries left)");
        crate::sched::after(500, move || ask_permit(id, dst, tries));
        return;
    }
    traffic(dst, 0);
    if (*(*r).rsp).status != 0 {
        warn!(target: TAG, "0x{dst:04x} refused to open pairing");
        return;
    }
    info!(target: TAG, "0x{dst:04x} confirmed pairing is open");
    {
        let on = &mut INFO.lock().unwrap().info.permit_on;
        if !on.contains(&dst) {
            on.push(dst);
        }
    }
    let left = info().permit_left_s;
    if left > 0 {
        emit_permit(left.min(254) as u8);
    }
}

/// Ask a device to leave and immediately rejoin: it scans again and takes the best parent it hears now. Zigbee lock
/// held. A sleepy device's parent keeps the request only until its next poll (a few seconds), so send it right after
/// hearing from the device.
pub fn leave_rejoin_zb(short_addr: u16, ieee: [u8; 8]) -> bool {
    use_path(short_addr);
    let mut req = z::ezb_zdo_nwk_mgmt_leave_req_t::default();
    req.dst_nwk_addr = short_addr;
    req.field.device_addr.__bindgen_anon_1.u8_ = ieee;
    req.field.remove_children = false;
    req.field.rejoin = true;
    req.cb = None;
    req.user_ctx = std::ptr::null_mut();
    let err = unsafe { z::ezb_zdo_nwk_mgmt_leave_req(&req) };
    if err != z::EZB_ERR_NONE as i32 {
        error!(target: TAG, "Leave-and-rejoin request to 0x{short_addr:04x} failed (0x{err:04x})");
        return false;
    }
    traffic(0, short_addr);
    info!(target: TAG, "Asked 0x{short_addr:04x} to leave and rejoin (pick a new parent)");
    true
}

pub fn version() -> &'static str {
    cstr_ptr(unsafe { z::esp_zigbee_get_version_string() })
}
