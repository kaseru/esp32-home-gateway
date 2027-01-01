//! Device list and signal map (Rust version of zb_devices.c).
//!
//! - Interview: when a device joins (or the gateway hears it for the first time), read a batch of Basic cluster
//!   attributes in one command, like the Tuya gateway does: many Tuya devices only work properly after this read.
//! - Signal map: read the gateway's neighbor table, then ask each router in turn (Mgmt_Lqi_req) which devices it hears
//!   and at what link quality (LQI 0–255). Battery devices do not answer this request; they show up via their parent router.
//! - Functions with the `_zb` suffix must run while holding the Zigbee lock (stack callback, or `zigbee::locked`).
//!   Lock order is always: Zigbee first, then `ST`.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;

use log::{info, warn};
use zgw_core::device::*;
use zgw_core::ias::{self, CL_IAS_ZONE};
use zgw_core::remote::{self, Cmd, Press, Rule};
use zgw_core::{eui64, gw_lqi, store, zcl};

use crate::nvs::Nvs;
use crate::sched;
use crate::util::now_us;
use crate::zigbee::{self, Cover, Frame, LqiRsp, OnOff, RtgRsp};

const TAG: &str = "ZB_DEV";
const NS: &str = "zbdev";
const INTERVIEW_TRIES: u8 = 5;
const INTERVIEW_GAP_US: i64 = 20_000_000;
const MAP_FIRST_MS: u64 = 20_000;
/// Only 1–2 small packets per router, so scan often to keep signal numbers fresh
const MAP_PERIOD_MS: u64 = 5 * 60 * 1000;
const MAP_REQ_TIMEOUT_MS: u64 = 6000;
/// A router not placed by a scan keeps its earlier parent for this many scans
const KEEP_PARENT_SCANS: u8 = 3;
const TICK_MS: u64 = 30_000;
const SETUP_GAP_US: i64 = 3_000_000;
/// If a setup step gets no answer, drop the device and retry later
const MS_STEP_TIMEOUT_MS: u64 = 8000;
const MS_RETRY_US: i64 = 5 * 60 * 1_000_000;
/// Re-read the state of mains-powered devices that stay silent too long
const POLL_STALE_US: i64 = 60_000_000;
/// Ask a device for its own temperature this often
const HW_ASK_US: i64 = 120_000_000;
/// Wait for the answer to a periodic read
const READ_WAIT_US: i64 = 10_000_000;
const OFFLINE_MISSES: u8 = 3;
const CMD_TIMEOUT_MS: u64 = 3000;
const CMD_SLOTS: usize = 8;
pub const FRAME_LOG: usize = 32;
pub const FRAME_BYTES: usize = 24;

const READ_ONOFF: &[u16] = &[0x0000];
const READ_ELEC: &[u16] = &[0x050B, 0x0505, 0x0508];
const READ_ELEC_DIV: &[u16] = &[0x0604, 0x0605, 0x0600, 0x0601, 0x0602, 0x0603];
const READ_METER: &[u16] = &[0x0000];
const READ_METER_DIV: &[u16] = &[0x0301, 0x0302];
const T_BOOL: u8 = 0x10;
const T_UINT8: u8 = 0x20;
const T_UINT16: u8 = 0x21;
const T_UINT48: u8 = 0x25;
const T_INT16: u8 = 0x29;

#[derive(Clone, Copy)]
pub struct Link {
    /// Measuring device (router/coordinator)
    pub from: u16,
    /// Device it hears
    pub to: u16,
    /// 0–255, higher is better
    pub lqi: u8,
    /// 0 parent, 1 child, 2 sibling, 3 other
    pub relation: u8,
}

/// One routing table entry of a router: to reach `dst` it sends to `next_hop` (status 0 active … 3 inactive)
#[derive(Clone, Copy)]
pub struct RtgRow {
    pub router: u16,
    pub dst: u16,
    pub next_hop: u16,
    pub status: u8,
}

#[derive(Clone, Copy, Default)]
pub struct MapInfo {
    pub scanning: bool,
    /// When the last scan finished, 0 = never scanned
    pub scanned_us: i64,
    pub routers_total: u8,
    /// Routers that did not respond
    pub routers_failed: u8,
}

/// Recently received ZCL packets (for debugging unknown devices via the web)
#[derive(Clone)]
pub struct FrameLog {
    pub us: i64,
    pub src: u16,
    pub src_ep: u8,
    pub cluster: u16,
    pub cmd: u8,
    pub fc: u8,
    pub tsn: u8,
    pub rssi: i8,
    pub lqi: u8,
    /// Actual payload length; `data` holds at most FRAME_BYTES
    pub len: u16,
    pub data: Vec<u8>,
}

/// Mains-powered device being set up (one device at a time)
#[derive(Default)]
struct Ms {
    busy: bool,
    addr: u16,
    /// 0 query endpoints, 1 bind
    phase: u8,
    step: usize,
    /// Guards against callbacks / timeouts of stale requests
    seq: u32,
}

#[derive(Clone, Copy)]
struct PendingCmd {
    addr: u16,
    ep: u8,
    cmd: OnOff,
    seq: u32,
    ieee: [u8; 8],
}

struct St {
    devs: Vec<Device>,
    links: Vec<Link>,
    map: MapInfo,
    /// Routers to query in the current scan
    queue: Vec<u16>,
    queue_pos: usize,
    /// The router being queried already missed one request (each gets a second try, over another path)
    retried: bool,
    req_seq: u32,
    /// Routers that did not return their neighbor table in the last scan
    failed: Vec<u16>,
    /// From each router's routing table: (router, next hop toward the gateway). Routers have no parent in Zigbee, so the
    /// next hop of the route they actually use to reach the gateway is shown as their parent on the map.
    routes: Vec<(u16, u16)>,
    /// What each router said about its routing table in the current / last scan (diagnostics on the map API):
    /// (router, outcome, entries in its table)
    rtg_info: Vec<(u16, String, u8)>,
    /// Every routing table entry the routers gave in the current / last scan
    rtg_tables: Vec<RtgRow>,
    /// Routers whose parent was carried over from an earlier scan: (router, scans in a row)
    kept: Vec<(u16, u8)>,
    /// Device parent and signal before the scan: children of routers that did not respond keep their old values
    prev: Vec<([u8; 8], u16, Option<u8>)>,
    frames: VecDeque<FrameLog>,
    ms: Ms,
    cmds: [Option<PendingCmd>; CMD_SLOTS],
    cmd_seq: u32,
    /// Actions assigned to remote buttons (stored in flash)
    rules: Vec<Rule>,
    /// Battery devices asked to pick their parent again, with the outcome (kept in memory only)
    rejoins: Vec<Rejoin>,
    /// When the current / last map scan started
    scan_started_us: i64,
}

static ST: Mutex<St> = Mutex::new(St {
    devs: Vec::new(),
    links: Vec::new(),
    map: MapInfo { scanning: false, scanned_us: 0, routers_total: 0, routers_failed: 0 },
    queue: Vec::new(),
    queue_pos: 0,
    retried: false,
    req_seq: 0,
    failed: Vec::new(),
    routes: Vec::new(),
    rtg_info: Vec::new(),
    rtg_tables: Vec::new(),
    kept: Vec::new(),
    prev: Vec::new(),
    frames: VecDeque::new(),
    ms: Ms { busy: false, addr: 0, phase: 0, step: 0, seq: 0 },
    cmds: [None; CMD_SLOTS],
    cmd_seq: 0,
    rules: Vec::new(),
    rejoins: Vec::new(),
    scan_started_us: 0,
});

fn st() -> std::sync::MutexGuard<'static, St> {
    ST.lock().unwrap()
}

fn emit_simple(t: &str) {
    zigbee::emit(&format!("{{\"type\":\"{t}\"}}"));
}

// ---------- Flash save / load ----------
static SAVE_GEN: AtomicU32 = AtomicU32::new(0);

/// Save after 2 seconds (coalescing consecutive changes into a single flash write).
fn schedule_save() {
    let g = SAVE_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    sched::after(2000, move || {
        if SAVE_GEN.load(Ordering::SeqCst) == g {
            save();
        }
    });
}

fn save() {
    let (devs, eps, rules, zones, hidden, wpos) = {
        let s = st();
        let devs = &s.devs;
        (store::encode_devs(devs), store::encode_eps(devs), remote::encode_rules(&s.rules), ias::encode_types(devs), store::encode_hidden(devs), store::encode_wpos(devs))
    };
    let Ok(h) = Nvs::open(NS, true) else { return };
    let _ = h.set_u8("ver", store::DEVS_VERSION);
    let r = if devs.is_empty() { h.erase_key("devs") } else { h.set_blob("devs", &devs) };
    let _ = h.set_u8("eps_ver", store::EPS_VERSION);
    if let Err(e) = if eps.is_empty() { h.erase_key("eps") } else { h.set_blob("eps", &eps) } {
        warn!(target: TAG, "Failed to save endpoints: {e}");
    }
    let _ = h.set_u8("ias_ver", ias::IAS_VERSION);
    if let Err(e) = if zones.is_empty() { h.erase_key("ias") } else { h.set_blob("ias", &zones) } {
        warn!(target: TAG, "Failed to save alarm sensor types: {e}");
    }
    let _ = h.set_u8("hide_ver", store::HIDE_VERSION);
    if let Err(e) = if hidden.is_empty() { h.erase_key("hide") } else { h.set_blob("hide", &hidden) } {
        warn!(target: TAG, "Failed to save hidden widgets: {e}");
    }
    let _ = h.set_u8("wpos_ver", store::WPOS_VERSION);
    if let Err(e) = if wpos.is_empty() { h.erase_key("wpos") } else { h.set_blob("wpos", &wpos) } {
        warn!(target: TAG, "Failed to save the widget order: {e}");
    }
    let _ = h.set_u8("rules_ver", remote::RULES_VERSION);
    if let Err(e) = if rules.is_empty() { h.erase_key("rules") } else { h.set_blob("rules", &rules) } {
        warn!(target: TAG, "Failed to save button actions: {e}");
    }
    match r {
        Ok(()) => {
            let _ = h.commit();
        }
        Err(e) => warn!(target: TAG, "Failed to save device list: {e}"),
    }
}

/// Sensor values are kept in flash this often, if they changed. Alarm sensors (door, leak…) sooner after a change, as
/// they may not report again for days.
const LAST_PERIOD_MS: u64 = 30 * 60 * 1000;
const LAST_ALARM_MS: u64 = 10_000;
/// What is in flash now
static LAST_SAVED: Mutex<Vec<u8>> = Mutex::new(Vec::new());
static LAST_SOON: AtomicBool = AtomicBool::new(false);

/// Keep the last sensor values in flash, to show them after a restart. Also called right before a planned restart.
pub fn save_last() {
    let b = store::encode_last(&st().devs);
    let mut saved = LAST_SAVED.lock().unwrap();
    if *saved == b {
        return;
    }
    let Ok(h) = Nvs::open(NS, true) else { return };
    let r = h
        .set_u8("last_ver", store::LAST_VERSION)
        .and_then(|_| if b.is_empty() { h.erase_key("last") } else { h.set_blob("last", &b) })
        .and_then(|_| h.commit());
    match r {
        Ok(()) => *saved = b,
        Err(e) => warn!(target: TAG, "Failed to save the last sensor values: {e}"),
    }
}

fn save_last_soon() {
    if !LAST_SOON.swap(true, Ordering::SeqCst) {
        sched::after(LAST_ALARM_MS, || {
            LAST_SOON.store(false, Ordering::SeqCst);
            save_last();
        });
    }
}

fn save_last_timer() {
    save_last();
    sched::after(LAST_PERIOD_MS, save_last_timer);
}

/// Call before starting Zigbee: load the saved list.
pub fn init() {
    let mut s = st();
    if let Ok(h) = Nvs::open(NS, false) {
        if h.get_u8("ver") == Some(store::DEVS_VERSION) {
            if let Some(d) = h.get_blob("devs").and_then(|b| store::decode_devs(&b)) {
                s.devs = d;
            }
            // Entries saved by older builds for devices whose address a router did not know (all 0xFF), or for the
            // gateway itself (network address 0x0000, added when it heard its own frames)
            let n = s.devs.len();
            s.devs.retain(|d| eui64::is_valid(&d.ieee) && d.short_addr != 0x0000);
            if s.devs.len() < n {
                warn!(target: TAG, "Dropped {} saved devices with an invalid address", n - s.devs.len());
                schedule_save();
            }
        }
        if h.get_u8("eps_ver") == Some(store::EPS_VERSION) {
            for (ieee, eps) in h.get_blob("eps").and_then(|b| store::decode_eps(&b)).unwrap_or_default() {
                if let Some(d) = s.devs.iter_mut().find(|d| d.ieee == ieee) {
                    d.eps_done = true;
                    d.eps = eps;
                }
            }
        }
        if h.get_u8("ias_ver") == Some(ias::IAS_VERSION) {
            for (ieee, t) in h.get_blob("ias").and_then(|b| ias::decode_types(&b)).unwrap_or_default() {
                if let Some(d) = s.devs.iter_mut().find(|d| d.ieee == ieee) {
                    d.zone_type = Some(t);
                }
            }
        }
        if h.get_u8("hide_ver") == Some(store::HIDE_VERSION) {
            for (ieee, m) in h.get_blob("hide").and_then(|b| store::decode_hidden(&b)).unwrap_or_default() {
                if let Some(d) = s.devs.iter_mut().find(|d| d.ieee == ieee) {
                    d.hidden = m;
                }
            }
        }
        if h.get_u8("wpos_ver") == Some(store::WPOS_VERSION) {
            for (ieee, p) in h.get_blob("wpos").and_then(|b| store::decode_wpos(&b)).unwrap_or_default() {
                if let Some(d) = s.devs.iter_mut().find(|d| d.ieee == ieee) {
                    d.wpos = Some(p);
                }
            }
        }
        if h.get_u8("last_ver") == Some(store::LAST_VERSION) {
            let b = h.get_blob("last").unwrap_or_default();
            for (ieee, l) in store::decode_last(&b).unwrap_or_default() {
                if let Some(d) = s.devs.iter_mut().find(|d| d.ieee == ieee) {
                    d.saved = l;
                }
            }
            *LAST_SAVED.lock().unwrap() = b;
        }
        if h.get_u8("rules_ver") == Some(remote::RULES_VERSION) {
            s.rules = h.get_blob("rules").and_then(|b| remote::decode_rules(&b)).unwrap_or_default();
        }
    }
    info!(target: TAG, "Loaded {} saved devices, {} button actions", s.devs.len(), s.rules.len());
    sched::after(LAST_PERIOD_MS, save_last_timer);
}

// ---------- Device table ----------
impl St {
    fn find_short(&self, a: u16) -> Option<usize> {
        self.devs.iter().position(|d| d.short_addr == a)
    }

    fn find_ieee(&self, ieee: &[u8; 8]) -> Option<usize> {
        self.devs.iter().position(|d| &d.ieee == ieee)
    }

    /// Add or update a device by IEEE. None if full or if the address is the gateway's own (0x0000). `changed` = something needs saving.
    fn upsert(&mut self, ieee: [u8; 8], short_addr: u16, typ: DevType, changed: &mut bool) -> Option<usize> {
        if short_addr == 0x0000 {
            return None; // the gateway itself (coordinator), never a device in the list
        }
        let i = match self.find_ieee(&ieee) {
            Some(i) => i,
            None => {
                if self.devs.len() >= DEV_MAX {
                    return None;
                }
                self.devs.push(Device::new(ieee, short_addr));
                *changed = true;
                self.devs.len() - 1
            }
        };
        if self.devs[i].short_addr != short_addr {
            // Short address changed (device rejoined): drop any old entry with the same address
            if let Some(o) = self.find_short(short_addr).filter(|&o| o != i) {
                self.devs[o].short_addr = NO_ADDR;
            }
            self.devs[i].short_addr = short_addr;
            *changed = true;
        }
        if typ != DevType::Unknown && self.devs[i].dev_type != typ {
            self.devs[i].dev_type = typ;
            *changed = true;
        }
        Some(i)
    }
}

fn map_nwk_type(t: u8) -> DevType {
    match t {
        1 => DevType::Router,
        2 => DevType::EndDevice,
        _ => DevType::Unknown,
    }
}

// ---------- Interview (read the Basic cluster) ----------
fn send_interview_zb(d: &mut Device) {
    // Read several attributes at once like the Tuya gateway: manufacturer, ZCL version, app version, model, power source,
    // 0xFFFE (Tuya-specific attribute it often asks for)
    d.interview_tries += 1;
    d.interview_sent_us = now_us();
    let ok = zigbee::read_attrs(d.short_addr, 1, CL_BASIC, &[0x0004, 0x0000, 0x0001, 0x0005, 0x0007, 0xFFFE]);
    info!(
        target: TAG,
        "Interviewing device 0x{:04x} (attempt {}){}",
        d.short_addr,
        d.interview_tries,
        if ok { "" } else { ": send failed" }
    );
}

fn interview_due(d: &Device) -> bool {
    !d.interviewed
        && d.short_addr != NO_ADDR
        && d.interview_tries < INTERVIEW_TRIES
        && now_us() - d.interview_sent_us > INTERVIEW_GAP_US
}

// ---------- Battery sensors: bind and read initial values ----------
/// One step each time the sensor wakes up (sleepy devices cannot take many queued commands).
#[derive(Clone, Copy)]
enum Step {
    /// Bind the cluster to the gateway so the sensor sends its reports here (waits for the answer)
    Bind(u16),
    /// Read attributes; values are handled whenever they arrive, and the device also reports periodically
    Read(u16, &'static [u16]),
    /// IAS Zone: write the gateway's address so the sensor enrolls with it
    WriteCie,
}

const CLIMATE_STEPS: &[Step] = &[
    Step::Bind(CL_TEMP),
    Step::Bind(CL_HUMIDITY),
    Step::Bind(CL_POWER),
    Step::Read(CL_TEMP, &[0x0000]),
    Step::Read(CL_HUMIDITY, &[0x0000]),
    Step::Read(CL_POWER, &[0x0021, 0x0020]),
];
/// Remotes: only the battery level (presses reach the gateway without a bind)
const REMOTE_STEPS: &[Step] = &[Step::Bind(CL_POWER), Step::Read(CL_POWER, &[0x0021, 0x0020])];
/// Alarm sensors: enroll, read what the sensor is and its current state, then the battery
const IAS_STEPS: &[Step] = &[
    Step::WriteCie,
    Step::Read(CL_IAS_ZONE, &[ias::ATTR_ZONE_TYPE, ias::ATTR_ZONE_STATUS]),
    Step::Bind(CL_POWER),
    Step::Read(CL_POWER, &[0x0021, 0x0020]),
];

fn setup_steps(d: &Device) -> &'static [Step] {
    if d.is_climate() {
        CLIMATE_STEPS
    } else if d.is_remote() {
        REMOTE_STEPS
    } else if d.ias_kind().is_some() {
        IAS_STEPS
    } else {
        &[]
    }
}

fn bind_rsp_cb(res: Option<u8>, ctx: u32) {
    let addr = (ctx & 0xFFFF) as u16;
    let step = (ctx >> 16) as u8;
    let mut s = st();
    let Some(i) = s.find_short(addr) else { return };
    let d = &mut s.devs[i];
    if d.setup_step != step {
        return;
    }
    let Some(&Step::Bind(cluster)) = setup_steps(d).get(step as usize) else { return };
    match res {
        Some(status) => {
            info!(target: TAG, "Bind cluster 0x{cluster:04x} of 0x{addr:04x}: status 0x{status:02x}");
            d.setup_step += 1; // even if the device reports unsupported: skip this step
            d.setup_sent_us = 0; // it is awake: do the next step right away
            setup_next_zb(d);
        }
        None => warn!(target: TAG, "Bind cluster 0x{cluster:04x} of 0x{addr:04x} got no answer, retrying at next wake-up"),
    }
}

/// Call while holding the Zigbee lock and ST, right after hearing from the device (it is awake).
fn setup_next_zb(d: &mut Device) {
    if !d.interviewed || d.dev_type != DevType::EndDevice || now_us() - d.setup_sent_us < SETUP_GAP_US {
        return;
    }
    let Some(&step) = setup_steps(d).get(d.setup_step as usize) else { return };
    d.setup_sent_us = now_us();
    let a = d.short_addr;
    match step {
        Step::Bind(cluster) => {
            let ctx = a as u32 | (d.setup_step as u32) << 16;
            let ok = zigbee::bind_req(a, d.ieee, 1, cluster, bind_rsp_cb, ctx);
            info!(target: TAG, "Bind cluster 0x{cluster:04x} of 0x{a:04x} to gateway{}", if ok { "" } else { ": send failed" });
        }
        Step::Read(cluster, attrs) => {
            zigbee::read_attrs(a, 1, cluster, attrs);
            info!(target: TAG, "Reading cluster 0x{cluster:04x} of 0x{a:04x}");
            d.setup_step += 1;
        }
        Step::WriteCie => {
            let ok = zigbee::write_cie_addr(a, 1);
            info!(target: TAG, "Enrolling alarm sensor 0x{a:04x}{}", if ok { "" } else { ": send failed" });
            d.setup_step += 1; // the sensor answers with an Enroll Request, handled in on_frame
        }
    }
}

// ---------- Mains-powered devices: endpoints, bind, reporting ----------
// Switches and plugs are always awake, so all steps run in one go, one device at a time:
// 1. Endpoints unknown: Active_EP_req, then Simple_Desc_req for each endpoint, save to flash.
// 2. Every endpoint with On/Off, and the first endpoint with 0x0B04 / 0x0702: bind to the gateway, configure reporting,
//    read initial values. Redone on every gateway boot so the web has the state right away.

fn send_read_zb(addr: u16, ep: u8, cluster: u16, attrs: &[u16]) {
    if !zigbee::read_attrs(addr, ep, cluster, attrs) {
        warn!(target: TAG, "Failed to send read of cluster 0x{cluster:04x} to 0x{addr:04x}/{ep}");
    }
}

fn send_report_cfg_zb(addr: u16, ep: u8, cluster: u16, recs: &[zigbee::ReportCfg]) {
    if !zigbee::config_report(addr, ep, cluster, recs) {
        warn!(target: TAG, "Failed to send configure reporting of cluster 0x{cluster:04x} to 0x{addr:04x}/{ep}");
    }
}

/// Configure reporting and read initial values of a cluster (after bind)
fn configure_cluster_zb(addr: u16, ep: u8, cluster: u16) {
    match cluster {
        CL_ONOFF => {
            send_report_cfg_zb(addr, ep, cluster, &[(0x0000, T_BOOL, 0, 600, 0)]);
            send_read_zb(addr, ep, cluster, READ_ONOFF);
        }
        CL_ELEC => {
            // Thresholds are in the device's raw units (TS011F: 1 W, 1 V, 1 mA)
            send_report_cfg_zb(
                addr,
                ep,
                cluster,
                &[(0x050B, T_INT16, 5, 300, 1), (0x0505, T_UINT16, 5, 300, 2), (0x0508, T_UINT16, 5, 300, 10)],
            );
            send_read_zb(addr, ep, cluster, READ_ELEC_DIV);
            send_read_zb(addr, ep, cluster, READ_ELEC);
        }
        CL_COVER => {
            send_report_cfg_zb(addr, ep, cluster, &[(ATTR_COVER_LIFT, T_UINT8, 1, 600, 1)]);
            send_read_zb(addr, ep, cluster, &[ATTR_COVER_LIFT]);
        }
        CL_METER => {
            send_report_cfg_zb(addr, ep, cluster, &[(0x0000, T_UINT48, 10, 600, 1)]);
            send_read_zb(addr, ep, cluster, READ_METER_DIV);
            send_read_zb(addr, ep, cluster, READ_METER);
        }
        _ => {}
    }
}

fn ms_fail(s: &mut St, i: usize, why: &str) {
    let d = &mut s.devs[i];
    warn!(target: TAG, "Setup of device 0x{:04x} stopped: {why}, retrying in 5 minutes", d.short_addr);
    d.ms_state = MsState::Failed;
    d.ms_us = now_us();
    s.ms.busy = false;
}

fn ms_timeout(seq: u32) {
    zigbee::locked(|| {
        let mut s = st();
        if s.ms.busy && s.ms.seq == seq {
            if let Some(i) = s.find_short(s.ms.addr) {
                ms_fail(&mut s, i, "no answer");
            }
            s.ms.busy = false;
            ms_kick_zb(&mut s);
        }
    });
}

/// Send the current step of the device being set up. false if the device is done / stopped (ms.busy = false).
fn ms_step_zb(s: &mut St, i: usize) -> bool {
    s.ms.seq += 1;
    let ctx = s.ms.seq;
    let addr = s.devs[i].short_addr;
    let mut ok = true;
    if s.ms.phase == 0 {
        let step = s.ms.step;
        if step == 0 {
            ok = zigbee::active_ep_req(addr, active_ep_cb, ctx);
            info!(target: TAG, "Querying endpoints of 0x{addr:04x}");
        } else if step - 1 < s.devs[i].eps.len() {
            ok = zigbee::simple_desc_req(addr, s.devs[i].eps[step - 1].ep, simple_desc_cb, ctx);
        } else {
            let d = &mut s.devs[i];
            d.eps_done = true;
            info!(
                target: TAG,
                "Device 0x{addr:04x}: {} endpoints, On/Off {}, metering {}",
                d.eps.len(),
                if d.has_cluster(CL_ONOFF) { "yes" } else { "no" },
                if d.has_cluster(CL_ELEC) || d.has_cluster(CL_METER) { "yes" } else { "no" }
            );
            schedule_save();
            emit_simple("devices");
            s.ms.phase = 1;
            s.ms.step = 0;
        }
    }
    if s.ms.phase == 1 {
        let t = s.devs[i].bind_targets();
        if s.ms.step >= t.len() {
            s.devs[i].ms_state = MsState::Done;
            s.ms.busy = false;
            info!(target: TAG, "Setup of device 0x{addr:04x} done");
            return false;
        }
        let (ep, cluster) = t[s.ms.step];
        ok = zigbee::bind_req(addr, s.devs[i].ieee, ep, cluster, ms_bind_cb, ctx);
        info!(target: TAG, "Bind cluster 0x{cluster:04x} endpoint {ep} of 0x{addr:04x} to gateway");
    }
    if !ok {
        ms_fail(s, i, "send failed");
        return false;
    }
    sched::after(MS_STEP_TIMEOUT_MS, move || ms_timeout(ctx));
    true
}

/// Start setting up the next mains-powered device if idle. Call while holding the Zigbee lock and ST.
fn ms_kick_zb(s: &mut St) {
    let now = now_us();
    while !s.ms.busy {
        let Some(i) = s.devs.iter().position(|x| {
            x.interviewed
                && x.short_addr != NO_ADDR
                && x.is_mains()
                && (x.ms_state == MsState::Idle || (x.ms_state == MsState::Failed && now - x.ms_us > MS_RETRY_US))
        }) else {
            return;
        };
        s.ms = Ms { busy: true, addr: s.devs[i].short_addr, phase: if s.devs[i].eps_done { 1 } else { 0 }, step: 0, seq: s.ms.seq };
        s.devs[i].ms_state = MsState::Running;
        s.devs[i].ms_us = now;
        ms_step_zb(s, i);
    }
}

/// The device being set up, if the callback still matches the pending request.
fn ms_current(s: &mut St, ctx: u32) -> Option<usize> {
    if !s.ms.busy || ctx != s.ms.seq {
        return None;
    }
    let i = s.find_short(s.ms.addr);
    if i.is_none() {
        s.ms.busy = false;
    }
    i
}

fn ms_continue_zb(s: &mut St, i: usize) {
    if !ms_step_zb(s, i) {
        ms_kick_zb(s);
    }
}

fn active_ep_cb(res: Option<Vec<u8>>, ctx: u32) {
    let mut s = st();
    let Some(i) = ms_current(&mut s, ctx) else {
        if !s.ms.busy {
            ms_kick_zb(&mut s);
        }
        return;
    };
    match res {
        None => {
            ms_fail(&mut s, i, "no answer to endpoint list");
            ms_kick_zb(&mut s);
        }
        Some(list) => {
            let d = &mut s.devs[i];
            // 242 is Green Power, unused
            d.eps = list.iter().filter(|&&ep| (1..=240).contains(&ep)).take(EP_MAX).map(|&ep| Ep::new(ep)).collect();
            if list.len() > EP_MAX {
                warn!(target: TAG, "Device 0x{:04x} has {} endpoints, only keeping {EP_MAX}", d.short_addr, list.len());
            }
            s.ms.step = 1;
            ms_continue_zb(&mut s, i);
        }
    }
}

fn simple_desc_cb(res: Option<zigbee::Clusters>, ctx: u32) {
    let mut s = st();
    let Some(i) = ms_current(&mut s, ctx) else {
        if !s.ms.busy {
            ms_kick_zb(&mut s);
        }
        return;
    };
    match res {
        None => {
            ms_fail(&mut s, i, "no answer to endpoint clusters");
            ms_kick_zb(&mut s);
        }
        Some((inputs, outputs)) => {
            let k = s.ms.step - 1;
            let d = &mut s.devs[i];
            if let Some(e) = d.eps.get_mut(k) {
                e.set_clusters(&inputs, &outputs);
                info!(
                    target: TAG,
                    "Endpoint {} of 0x{:04x}: {} input clusters, {} output clusters",
                    e.ep,
                    d.short_addr,
                    inputs.len(),
                    outputs.len()
                );
            }
            s.ms.step += 1;
            ms_continue_zb(&mut s, i);
        }
    }
}

fn ms_bind_cb(res: Option<u8>, ctx: u32) {
    let mut s = st();
    let Some(i) = ms_current(&mut s, ctx) else {
        if !s.ms.busy {
            ms_kick_zb(&mut s);
        }
        return;
    };
    match res {
        None => {
            ms_fail(&mut s, i, "no answer to bind");
            ms_kick_zb(&mut s);
        }
        Some(status) => {
            let t = s.devs[i].bind_targets();
            if let Some(&(ep, cluster)) = t.get(s.ms.step) {
                let addr = s.devs[i].short_addr;
                info!(target: TAG, "Bind cluster 0x{cluster:04x} endpoint {ep} of 0x{addr:04x}: status 0x{status:02x}");
                // Even if the device reports bind unsupported: still configure reporting and read initial values
                configure_cluster_zb(addr, ep, cluster);
            }
            s.ms.step += 1;
            ms_continue_zb(&mut s, i);
        }
    }
}

/// Periodic: re-read mains-powered devices that have been silent long, count missed answers. true if a device just went offline.
fn poll_mains_zb(s: &mut St) -> bool {
    let now = now_us();
    let mut changed = false;
    for d in s.devs.iter_mut() {
        if d.ms_state != MsState::Done || d.short_addr == NO_ADDR || d.eps.is_empty() {
            continue;
        }
        if d.read_pending && now - d.read_sent_us > READ_WAIT_US {
            d.read_pending = false;
            d.miss += 1;
            if d.miss >= OFFLINE_MISSES && !d.offline {
                d.offline = true;
                changed = true;
                warn!(
                    target: TAG,
                    "Device 0x{:04x} missed {OFFLINE_MISSES} consecutive reads: offline",
                    d.short_addr
                );
            }
        }
        let mut sent = false;
        if !d.read_pending && (d.last_seen_us == 0 || now - d.last_seen_us >= POLL_STALE_US) {
            for e in d.eps.iter().filter(|e| e.is_switch()) {
                send_read_zb(d.short_addr, e.ep, CL_ONOFF, READ_ONOFF);
                sent = true;
            }
            for e in d.eps.iter().filter(|e| e.has_in(CL_COVER)) {
                send_read_zb(d.short_addr, e.ep, CL_COVER, &[ATTR_COVER_LIFT]);
                sent = true;
            }
        }
        // Metering plug: re-read when on (or power not yet 0) and no new measurement for a long time
        if d.has_load() && !d.offline && (d.meas_us == 0 || now - d.meas_us >= POLL_STALE_US) {
            if let Some(ep) = d.first_ep_with(CL_ELEC) {
                send_read_zb(d.short_addr, ep, CL_ELEC, READ_ELEC);
                sent = true;
            }
            if let Some(ep) = d.first_ep_with(CL_METER) {
                send_read_zb(d.short_addr, ep, CL_METER, READ_METER);
                sent = true;
            }
        }
        // Devices that measure their own temperature. Not counted as a missed read: it is only extra information
        if let Some(ep) = d.first_ep_with(CL_DEV_TEMP).filter(|_| !d.offline && (d.hw_ask_us == 0 || now - d.hw_ask_us >= HW_ASK_US)) {
            send_read_zb(d.short_addr, ep, CL_DEV_TEMP, &[0x0000]);
            d.hw_ask_us = now;
        }
        if sent && !d.read_pending {
            d.read_pending = true;
            d.read_sent_us = now;
        }
    }
    changed
}

// ---------- On/off commands ----------
fn emit_onoff_result(ieee: &[u8; 8], ep: u8, ok: bool, error: &str) {
    zigbee::emit(
        &serde_json::json!({"type": "onoff_result", "ieee": eui64::format(ieee), "ep": ep, "ok": ok, "error": error})
            .to_string(),
    );
}

fn cmd_timeout(seq: u32) {
    let found = {
        let mut s = st();
        let slot = s.cmds.iter_mut().find(|c| c.is_some_and(|c| c.seq == seq));
        slot.and_then(|c| c.take())
    };
    if let Some(c) = found {
        warn!(target: TAG, "Device 0x{:04x} endpoint {} did not answer the on/off command within {CMD_TIMEOUT_MS} ms", c.addr, c.ep);
        emit_onoff_result(&c.ieee, c.ep, false, "Device did not respond");
    }
}

/// The device answered the pending command for (addr, ep): remove it from the pending list.
fn take_cmd(s: &mut St, addr: u16, ep: u8) -> Option<PendingCmd> {
    s.cmds.iter_mut().find(|c| c.is_some_and(|c| c.addr == addr && c.ep == ep)).and_then(|c| c.take())
}

pub enum CmdErr {
    NotFound,
    NotSupported,
    /// Waiting for answers to too many commands
    Full,
    Busy,
    Failed,
}

/// Send on/off/toggle to an endpoint. Returns as soon as it is sent; the result is pushed via the "onoff_result" event,
/// with an error if there is no answer within 3 seconds.
pub fn onoff(ieee: &[u8; 8], ep: u8, cmd: OnOff) -> Result<(), CmdErr> {
    let Some(_zb) = zigbee::lock(Some(2000)) else { return Err(CmdErr::Busy) };
    let mut s = st();
    let ret = (|| {
        let i = s.find_ieee(ieee).filter(|&i| s.devs[i].short_addr != NO_ADDR).ok_or(CmdErr::NotFound)?;
        let d = &s.devs[i];
        let addr = d.short_addr;
        if !d.ep_index(ep).is_some_and(|k| d.eps[k].has_in(CL_ONOFF)) {
            return Err(CmdErr::NotSupported);
        }
        // A new command replaces an older unanswered one
        let slot = s
            .cmds
            .iter()
            .position(|c| c.is_some_and(|c| c.addr == addr && c.ep == ep))
            .or_else(|| s.cmds.iter().position(|c| c.is_none()))
            .ok_or(CmdErr::Full)?;
        if !zigbee::onoff(addr, ep, cmd) {
            s.cmds[slot] = None;
            return Err(CmdErr::Failed);
        }
        s.cmd_seq += 1;
        let seq = s.cmd_seq;
        s.cmds[slot] = Some(PendingCmd { addr, ep, cmd, seq, ieee: *ieee });
        sched::after(CMD_TIMEOUT_MS, move || cmd_timeout(seq));
        Ok(addr)
    })();
    drop(s);
    match ret {
        Ok(addr) => {
            info!(target: TAG, "Sent {} command to 0x{addr:04x} endpoint {ep}", cmd.name());
            Ok(())
        }
        Err(e) => {
            warn!(target: TAG, "Could not send {} command to endpoint {ep}", cmd.name());
            Err(e)
        }
    }
}

// ---------- Received packets ----------
fn log_frame(s: &mut St, f: &Frame) {
    if s.frames.len() >= FRAME_LOG {
        s.frames.pop_back();
    }
    s.frames.push_front(FrameLog {
        us: now_us(),
        src: f.src,
        src_ep: f.src_ep,
        cluster: f.cluster,
        cmd: f.cmd,
        fc: f.fc,
        tsn: f.tsn,
        rssi: f.rssi,
        lqi: f.lqi,
        len: f.payload.len() as u16,
        data: f.payload[..f.payload.len().min(FRAME_BYTES)].to_vec(),
    });
}

/// Every received ZCL packet (in the Zigbee task): update "last seen", signal if directly linked, interview if not yet done.
pub fn on_frame(f: &Frame) {
    let src = f.src;
    let direct = zigbee::neighbors().into_iter().find(|n| n.short_addr == src);
    let (mut changed, mut added) = (false, false);
    let mut result: Option<(PendingCmd, bool, String)> = None; // on/off command that just got an answer
    let mut values = false;
    let ep = f.src_ep;
    let mut press: Option<([u8; 8], Press)> = None;
    let mut zone: Option<([u8; 8], Option<ias::Kind>, u16)> = None; // alarm sensor state that just changed
    let (zone_before, type_before); // alarm sensor state before this frame
    let mut action: Option<Rule> = None;

    let mut s = st();
    let mut idx = s.find_short(src);
    if idx.is_none() {
        if let Some(ieee) = zigbee::ieee_by_short(src).filter(eui64::is_valid) {
            let typ = direct.map(|n| map_nwk_type(n.device_type)).unwrap_or(DevType::Unknown);
            idx = s.upsert(ieee, src, typ, &mut changed);
            added = idx.is_some();
        }
    }
    log_frame(&mut s, f);
    if let Some(i) = idx {
        let now = now_us();
        let general = zcl::is_general(f.fc);
        {
            let d = &mut s.devs[i];
            zone_before = d.zone_status;
            type_before = d.zone_type;
            values = d.apply_frame(f.fc, f.cmd, ep, f.cluster, f.payload, now);
            d.last_seen_us = now;
            d.miss = 0;
            d.read_pending = false;
            if d.offline {
                d.offline = false;
                values = true;
                info!(target: TAG, "Device 0x{src:04x} is responding again");
            }
        }
        if general && f.cmd == 0x07 && !f.payload.is_empty() {
            // Configure Reporting Response: some Tuya models reject it but still report on their own after bind
            if f.payload[0] == 0 {
                info!(target: TAG, "0x{src:04x}/{ep} accepted reporting config for cluster 0x{:04x}", f.cluster);
            } else {
                info!(
                    target: TAG,
                    "0x{src:04x}/{ep} rejected reporting config for cluster 0x{:04x} (code 0x{:02x}), still waiting for it to report on its own",
                    f.cluster,
                    f.payload[0]
                );
            }
        }
        if f.cluster == CL_IAS_ZONE {
            let d = &mut s.devs[i];
            if let Some(t) = ias::decode_enroll_request(f.fc, f.cmd, f.payload) {
                let ok = zigbee::enroll_response(src, ep);
                info!(target: TAG, "0x{src:04x} asked to enroll (zone type 0x{t:04x}){}", if ok { "" } else { ": answer failed" });
                d.zone_type = Some(t);
            }
            if let Some(b) = ias::decode_notification(f.fc, f.cmd, f.payload) {
                d.set_zone_status(b, now);
            }
            let mut trigger = None; // alarm turned on or off: run the action set for it
            if let Some(b) = d.zone_status.filter(|&b| zone_before != Some(b)) {
                info!(target: TAG, "0x{src:04x} alarm sensor status 0x{b:04x}");
                zone = Some((d.ieee, d.ias_kind(), b));
                values = true;
                let was = zone_before.map(|x| ias::decode_status(x).alarm);
                trigger = remote::zone_press(was, ias::decode_status(b).alarm).map(|p| (d.ieee, p));
            }
            if d.zone_type != type_before {
                changed = true; // learned what the sensor is: save it
                values = true;
            }
            if let Some((ieee, p)) = trigger {
                action = remote::find_rule(&s.rules, &ieee, 1, p);
            }
        }
        if f.cluster == CL_ONOFF {
            if let Some(p) = remote::decode_press(f.fc, f.cmd, f.payload) {
                let d = &mut s.devs[i];
                if d.apply_press(ep, f.tsn, p, now) {
                    let ieee = d.ieee;
                    info!(target: TAG, "0x{src:04x} button {ep}: {}", p.as_str());
                    press = Some((ieee, p));
                    action = remote::find_rule(&s.rules, &ieee, ep, p);
                    values = true;
                }
            }
        }
        if f.cluster == CL_ONOFF && general {
            if f.cmd == 0x0B && f.payload.len() >= 2 && f.payload[0] <= 0x02 {
                // Default Response to the Off(0)/On(1)/Toggle(2) commands
                if let Some(c) = take_cmd(&mut s, src, ep) {
                    let d = &mut s.devs[i];
                    if f.payload[1] == 0 {
                        if let Some(k) = d.ep_index(ep) {
                            match (c.cmd, d.onoff(k)) {
                                (OnOff::Toggle, Some(on)) => d.set_onoff(k, !on),
                                (OnOff::Toggle, None) => send_read_zb(src, ep, CL_ONOFF, READ_ONOFF),
                                (cmd, _) => d.set_onoff(k, cmd == OnOff::On),
                            }
                            values = true;
                        }
                        result = Some((c, true, String::new()));
                    } else {
                        result = Some((c, false, format!("Device rejected the command (code 0x{:02x})", f.payload[1])));
                    }
                }
            } else if values {
                // The device reports the new state instead of a Default Response
                result = take_cmd(&mut s, src, ep).map(|c| (c, true, String::new()));
            }
        }
        // Heard directly, but too weakly to use: its packets go through a relay, which is its parent on the map
        let direct = direct.filter(|_| s.devs[i].dev_type != DevType::Router || zigbee::relay_for(src).is_none());
        let d = &mut s.devs[i];
        let mut measured = None;
        if let Some(n) = direct {
            if let Some(l) = gw_lqi(n.rssi, n.lqi) {
                d.lqi = Some(l);
                d.rssi = (n.rssi < 0 && n.rssi > -128).then_some(n.rssi); // 127 = no recent frame from it
                measured = Some(l);
            }
            d.parent = 0x0000;
        }
        if let Some(l) = measured {
            // Keep the map in step: a sleeping device is often unmeasured during the scan, so its link is only known now
            let rel = direct.map_or(1, |n| n.relationship);
            add_link(&mut s, 0x0000, src, l, rel);
        }
        let d = &mut s.devs[i];
        if interview_due(d) {
            send_interview_zb(d);
        } else {
            setup_next_zb(d);
        }
    }
    let heard = idx.map(|i| s.devs[i].ieee);
    let rejoin = heard.and_then(|ieee| rejoin_heard_zb(&mut s, ieee, src));
    drop(s);
    if let Some(ieee) = heard {
        crate::chan::on_heard(&ieee, src); // a battery device is awake right now
    }
    if let Some(r) = rejoin {
        emit_rejoin(&r);
    }
    if changed {
        schedule_save();
    }
    if let Some((c, ok, err)) = result {
        emit_onoff_result(&c.ieee, ep, ok, &err);
    }
    if let Some((ieee, kind, bits)) = zone {
        if !matches!(kind, Some(ias::Kind::Motion | ias::Kind::Vibration)) {
            save_last_soon();
        }
        let st = ias::decode_status(bits);
        zigbee::emit(
            &serde_json::json!({
                "type": "zone",
                "ieee": eui64::format(&ieee),
                "kind": kind.map(ias::Kind::as_str),
                "alarm": st.alarm,
                "tamper": st.tamper,
                "battery_low": st.battery_low,
            })
            .to_string(),
        );
    }
    if let Some((ieee, p)) = press {
        zigbee::emit(
            &serde_json::json!({"type": "button", "ieee": eui64::format(&ieee), "button": ep, "press": p.as_str()})
                .to_string(),
        );
    }
    if let Some(r) = action {
        // Runs outside this callback: onoff() takes the Zigbee lock, which this task holds right now
        sched::after(0, move || run_action(r));
    }
    if added || values {
        emit_simple("devices");
    }
}

/// Basic cluster read response (in the Zigbee task).
pub fn on_basic_rsp(src: u16, manuf: &str, model: &str, power: Option<u8>) {
    let mut changed = false;
    let mut s = st();
    if let Some(i) = s.find_short(src) {
        let d = &mut s.devs[i];
        if !manuf.is_empty() && d.manufacturer != manuf {
            d.manufacturer = manuf.to_string();
            changed = true;
        }
        if !model.is_empty() && d.model != model {
            d.model = model.to_string();
            changed = true;
        }
        if let Some(p) = power.filter(|&p| p != 0xFF && p != d.power_source) {
            d.power_source = p;
            changed = true;
        }
        if !d.interviewed && (!d.manufacturer.is_empty() || !d.model.is_empty()) {
            d.interviewed = true;
            changed = true;
        }
        setup_next_zb(d); // it just answered, so it is awake
        ms_kick_zb(&mut s); // mains-powered device: query endpoints, bind, read state
    }
    drop(s);
    info!(
        target: TAG,
        "Device 0x{src:04x}: manufacturer \"{manuf}\", model \"{model}\", power source 0x{:02x}",
        power.unwrap_or(0xFF)
    );
    if changed {
        schedule_save();
        emit_simple("devices");
    }
}

// ---------- Signal map ----------
fn add_link(s: &mut St, from: u16, to: u16, lqi: u8, relation: u8) {
    if let Some(l) = s.links.iter_mut().find(|l| l.from == from && l.to == to) {
        l.lqi = lqi;
        l.relation = relation;
    } else if s.links.len() < LINK_MAX {
        s.links.push(Link { from, to, lqi, relation });
    }
}

fn enqueue_router(s: &mut St, a: u16) {
    if a != 0x0000 && !s.queue.contains(&a) && s.queue.len() < DEV_MAX + 1 {
        s.queue.push(a);
    }
}

/// LQI of the link between a and b: the weaker direction if both were measured.
fn link_lqi(links: &[Link], a: u16, b: u16) -> Option<u8> {
    links.iter().filter(|l| (l.from == a && l.to == b) || (l.from == b && l.to == a)).map(|l| l.lqi).min()
}

/// Scan finished: compute the signal of each device not directly linked to the gateway (via parent / best router).
fn finish_scan_zb(s: &mut St) {
    // If a router does not respond, its children are unknown: a device previously linked via that router that nobody
    // claims as a child this time keeps its old parent and signal, so the map does not draw it hanging off the gateway.
    let prev = std::mem::take(&mut s.prev);
    let failed = s.failed.clone();
    let mut kept = 0;
    for d in s.devs.iter_mut().filter(|d| d.parent == NO_ADDR && d.short_addr != NO_ADDR) {
        if let Some(&(_, p, lqi)) = prev.iter().find(|(ieee, p, _)| *ieee == d.ieee && failed.contains(p)) {
            d.parent = p;
            if d.lqi.is_none() {
                d.lqi = lqi;
            }
            kept += 1;
        }
    }
    if kept > 0 {
        info!(target: TAG, "Kept the old links of {kept} devices (parent router did not respond)");
    }
    // Routers: the next hop of their route to the gateway is their parent (the gateway, or a router that is not
    // itself routed back through this one)
    let routes = std::mem::take(&mut s.routes);
    let mut routed = Vec::new();
    for &(r, hop) in &routes {
        let ok = hop == 0x0000
            || (s.devs.iter().any(|d| d.short_addr == hop && d.dev_type == DevType::Router)
                && !routes.iter().any(|&(r2, h2)| r2 == hop && h2 == r));
        if let (true, Some(i)) = (ok, s.find_short(r)) {
            s.devs[i].parent = hop;
            routed.push(r);
        }
    }
    // A router with no route entry for the gateway but the gateway in its own neighbor table sends to it directly.
    // LQI 0 there means it has not heard the gateway lately: not a usable link.
    for d in s.devs.iter_mut().filter(|d| d.dev_type == DevType::Router && d.parent == NO_ADDR && d.short_addr != NO_ADDR) {
        if s.links.iter().any(|l| l.from == d.short_addr && l.to == 0x0000 && l.lqi > 0) {
            d.parent = 0x0000;
            routed.push(d.short_addr);
        }
    }
    // Routers that keep their routing table to themselves (Tuya: no reply or "not supported"): follow the route other
    // routers use to reach them, starting from the one closest to the gateway. The last router before the device on
    // that path is its parent.
    // The gateway's own routing table counts too: it is the closest starting point there is
    let mut tables = s.rtg_tables.clone();
    tables.extend(zigbee::routes().into_iter().map(|(dst, next_hop, status)| RtgRow { router: 0x0000, dst, next_hop, status }));
    // A router without a table of its own that the gateway sends straight to is next to it, whatever others know
    for d in s.devs.iter_mut().filter(|d| d.dev_type == DevType::Router && d.short_addr != NO_ADDR) {
        if !routed.contains(&d.short_addr) && zigbee::is_direct(d.short_addr) {
            d.parent = 0x0000;
            routed.push(d.short_addr);
        }
    }
    let found = parents_from_paths(&s.devs, &tables, &routed);
    for &(x, p) in &found {
        if let Some(i) = s.find_short(x) {
            s.devs[i].parent = p;
            routed.push(x);
        }
    }
    // In the gateway's neighbor table but too weak to use directly: the parent is the relay that carries its packets
    update_relays(s);
    for i in 0..s.devs.len() {
        let d = &s.devs[i];
        if d.dev_type != DevType::Router || d.short_addr == NO_ADDR {
            continue;
        }
        let sa = d.short_addr;
        let Some(relay) = zigbee::relay_for(sa) else { continue };
        s.devs[i].rssi = None; // show the link to the relay, not the unused direct one
        let through = zigbee::through(sa);
        let parent = through.unwrap_or(relay);
        let unplaced = s.devs[i].parent == 0x0000 && !routed.contains(&sa);
        if (unplaced || through.is_some()) && depth(&s.devs, parent, sa).is_some() {
            s.devs[i].parent = parent;
            if !routed.contains(&sa) {
                routed.push(sa);
            }
        }
    }
    // Routers this scan could not place (a router on their path did not answer): keep the parent of the previous
    // scan for up to KEEP_PARENT_SCANS scans, routes in a home rarely change within minutes
    let mut kept_now = Vec::new();
    for i in 0..s.devs.len() {
        let d = &s.devs[i];
        if d.dev_type != DevType::Router || d.short_addr == NO_ADDR || routed.contains(&d.short_addr) {
            continue;
        }
        let (sa, ieee) = (d.short_addr, d.ieee);
        let Some(&(_, p, _)) = prev.iter().find(|(e, p, _)| *e == ieee && *p != NO_ADDR && *p != sa) else { continue };
        let n = s.kept.iter().find(|k| k.0 == sa).map_or(0, |k| k.1) + 1;
        if n <= KEEP_PARENT_SCANS {
            s.devs[i].parent = p;
            kept_now.push((sa, n));
        }
    }
    s.kept = kept_now;
    // Never leave a loop (A under B under A): a router whose chain does not reach the gateway and that has no parent
    // from its own tables loses its parent, and the map shows it as guessed
    for i in 0..s.devs.len() {
        let d = &s.devs[i];
        if d.dev_type == DevType::Router && d.parent != NO_ADDR && !routed.contains(&d.short_addr) {
            if depth(&s.devs, d.short_addr, NO_ADDR).is_none_or(|n| n == 99) && looped(&s.devs, d.short_addr) {
                s.devs[i].parent = NO_ADDR;
            }
        }
    }
    if !routed.is_empty() {
        info!(
            target: TAG,
            "Parent from the routing / neighbor tables for {} routers ({} from other routers' routes)",
            routed.len(),
            found.len()
        );
    }
    let links = s.links.clone();
    for d in s.devs.iter_mut().filter(|d| d.short_addr != NO_ADDR) {
        let by_route = routed.contains(&d.short_addr) && link_lqi(&links, d.short_addr, d.parent).is_some();
        let best = if (d.dev_type == DevType::EndDevice || by_route) && d.parent != NO_ADDR {
            link_lqi(&links, d.short_addr, d.parent)
        } else {
            // Router: best link to another router or the gateway
            links
                .iter()
                .filter(|l| l.from == d.short_addr || l.to == d.short_addr)
                .filter_map(|l| link_lqi(&links, l.from, l.to))
                .max()
        };
        if let Some(b) = best {
            if !(d.rssi.is_some() && d.parent == 0x0000) {
                d.lqi = Some(b);
            }
        }
    }
    let children = s.devs.iter().filter(|d| d.dev_type == DevType::EndDevice && d.parent != NO_ADDR && d.short_addr != NO_ADDR);
    zigbee::set_children(children.map(|d| (d.short_addr, d.parent)).collect());
    s.map.scanning = false;
    s.map.scanned_us = now_us();
    s.map.routers_total = s.queue.len() as u8;
    info!(
        target: TAG,
        "Map scan done: {} devices, {} links, {}/{} routers did not respond",
        s.devs.len(),
        s.links.len(),
        s.map.routers_failed,
        s.map.routers_total
    );
    emit_simple("map");
    // Mains-powered devices not yet interviewed: query them now
    for d in s.devs.iter_mut() {
        if d.dev_type != DevType::EndDevice && interview_due(d) {
            send_interview_zb(d);
        }
    }
    rejoin_after_scan(s);
}

/// Tell the radio side which routers there are, and which others can carry packets to each (from the last map scan).
fn update_relays(s: &St) {
    let routes: Vec<zgw_core::relay::Route> = s
        .rtg_tables
        .iter()
        .filter(|e| e.status == 0)
        .map(|e| zgw_core::relay::Route { router: e.router, dst: e.dst, next_hop: e.next_hop })
        .collect();
    let near: Vec<(u16, i8)> = zigbee::neighbors().iter().map(|n| (n.short_addr, n.rssi)).collect();
    let links: Vec<(u16, u16, u8)> = s.links.iter().map(|l| (l.from, l.to, l.lqi)).collect();
    let is_router = |d: &&Device| d.dev_type == DevType::Router && d.short_addr != NO_ADDR;
    let routers: Vec<u16> = s.devs.iter().filter(is_router).map(|d| d.short_addr).collect();
    let list = s
        .devs
        .iter()
        .filter(is_router)
        .map(|d| {
            let mut relays = zgw_core::relay::candidates(d.short_addr, &routes, &near);
            let parent = zgw_core::relay::better_parent(d.short_addr, relays.first().copied(), &routes, &links, &routers);
            let spare = zgw_core::relay::spare_relays(d.short_addr, &links, &near);
            relays.extend(spare.into_iter().filter(|r| !relays.contains(r)).collect::<Vec<_>>());
            (d.short_addr, relays, parent)
        })
        .collect();
    zigbee::set_relays(list);
}

/// Hops from router `a` up to the gateway through the parents known so far: None if the chain goes through `avoid`
/// (a is behind it), 99 if the chain breaks or loops.
fn depth(devs: &[Device], a: u16, avoid: u16) -> Option<u8> {
    let mut x = a;
    for n in 0..16u8 {
        if x == 0x0000 {
            return Some(n);
        }
        if x == avoid {
            return None;
        }
        match devs.iter().find(|d| d.short_addr == x).map(|d| d.parent) {
            Some(p) if p != NO_ADDR => x = p,
            _ => return Some(99),
        }
    }
    Some(99)
}

/// Does the parent chain from `a` come back to a device it already passed?
fn looped(devs: &[Device], a: u16) -> bool {
    let mut seen = vec![a];
    let mut x = a;
    for _ in 0..16 {
        match devs.iter().find(|d| d.short_addr == x).map(|d| d.parent) {
            Some(p) if p == 0x0000 || p == NO_ADDR => return false,
            Some(p) if seen.contains(&p) => return true,
            Some(p) => {
                seen.push(p);
                x = p;
            }
            None => return false,
        }
    }
    true
}

/// For each router without a parent from its own tables: the router that hands packets to it on the route from the
/// gateway side, found by walking other routers' routing tables. Returns (router, parent).
fn parents_from_paths(devs: &[Device], tables: &[RtgRow], routed: &[u16]) -> Vec<(u16, u16)> {
    let hop = |r: u16, dst: u16| tables.iter().find(|e| e.router == r && e.dst == dst && e.status == 0).map(|e| e.next_hop);
    let mut out = Vec::new();
    for x in devs.iter().filter(|d| d.dev_type == DevType::Router && d.short_addr != NO_ADDR && !routed.contains(&d.short_addr)) {
        let x = x.short_addr;
        // Starting points: the gateway and routers that know a route to x (and are not behind x themselves), nearest
        // the gateway first. Take the first whose path can be followed all the way to x.
        let mut starts: Vec<(u8, u16)> = tables
            .iter()
            .filter(|e| e.dst == x && e.status == 0 && e.router != x && (e.router == 0x0000 || routed.contains(&e.router)))
            .filter_map(|e| depth(devs, e.router, x).map(|d| (d, e.router)))
            .collect();
        starts.sort();
        starts.dedup();
        'start: for (_, mut cur) in starts {
            for _ in 0..12 {
                match hop(cur, x) {
                    Some(n) if n == x => {
                        out.push((x, cur));
                        break 'start;
                    }
                    Some(n) if n != cur && n != NO_ADDR => cur = n,
                    _ => break, // the next router does not share its table: path unknown from here
                }
            }
        }
    }
    out
}

fn next_router_zb(s: &mut St) {
    match s.queue.get(s.queue_pos).copied() {
        None => finish_scan_zb(s),
        Some(r) => send_lqi_req_zb(s, r, 0),
    }
}

fn router_failed_zb(s: &mut St) {
    if !std::mem::replace(&mut s.retried, true) {
        if let Some(&r) = s.queue.get(s.queue_pos) {
            send_lqi_req_zb(s, r, 0);
            return;
        }
    }
    s.retried = false;
    s.map.routers_failed += 1;
    if let Some(&r) = s.queue.get(s.queue_pos) {
        s.failed.push(r);
    }
    s.queue_pos += 1;
    next_router_zb(s);
}

fn lqi_timeout(seq: u32) {
    zigbee::locked(|| {
        let mut s = st();
        if seq != s.req_seq || !s.map.scanning {
            return;
        }
        let r = s.queue[s.queue_pos];
        warn!(target: TAG, "Router 0x{r:04x} did not return its neighbor table");
        zigbee::no_answer(r);
        s.req_seq += 1;
        router_failed_zb(&mut s);
    });
}

fn lqi_rsp_cb(res: Option<LqiRsp>, seq: u32) {
    let our_pan = zigbee::ext_pan_id();
    let mut changed = false;
    let mut s = st();
    if seq != s.req_seq || !s.map.scanning {
        return; // already timed out, drop
    }
    s.req_seq += 1;
    let router = s.queue[s.queue_pos];
    let Some(rsp) = res else {
        warn!(target: TAG, "Router 0x{router:04x} returned an error for its neighbor table");
        router_failed_zb(&mut s);
        return;
    };
    // The router answered: it is alive (routers without switches never send data otherwise, so the web would say
    // "not seen since restart")
    if let Some(i) = s.find_short(router) {
        s.devs[i].last_seen_us = now_us();
    }
    for e in rsp.list.iter().filter(|e| e.ext_pan_id == our_pan) {
        add_link(&mut s, router, e.nwk_addr, e.lqi, e.relation);
        if e.device_type == 0 {
            continue; // coordinator
        }
        if eui64::is_valid(&e.ieee) {
            if let Some(i) = s.upsert(e.ieee, e.nwk_addr, map_nwk_type(e.device_type), &mut changed) {
                // "Child" only means something for battery devices: for a router it is just who let it join long ago,
                // not the way it routes now (its parent comes from routing tables when the scan finishes)
                if e.relation == 1 && e.device_type != 1 {
                    s.devs[i].parent = router;
                }
            }
        }
        if e.device_type == 1 {
            enqueue_router(&mut s, e.nwk_addr);
        }
    }
    if changed {
        schedule_save();
        emit_simple("devices");
    }
    let next = rsp.start_index as usize + rsp.list.len();
    if !rsp.list.is_empty() && next < rsp.entries as usize {
        send_lqi_req_zb(&mut s, router, next as u8); // more pages follow
    } else {
        send_rtg_req_zb(&mut s, router, 0);
    }
}

/// Routing table of the current router: look for its route to the gateway. Not every router supports this request;
/// if it does not answer, move on without counting it as failed (its neighbor table already came in).
fn rtg_done_zb(s: &mut St) {
    s.retried = false;
    s.queue_pos += 1;
    next_router_zb(s);
}

fn rtg_timeout(seq: u32) {
    zigbee::locked(|| {
        let mut s = st();
        if seq != s.req_seq || !s.map.scanning {
            return;
        }
        let r = s.queue[s.queue_pos];
        info!(target: TAG, "Router 0x{r:04x} did not return its routing table");
        s.rtg_info.push((r, "no answer".into(), 0));
        s.req_seq += 1;
        rtg_done_zb(&mut s);
    });
}

fn rtg_rsp_cb(res: Option<RtgRsp>, seq: u32) {
    let mut s = st();
    if seq != s.req_seq || !s.map.scanning {
        return;
    }
    s.req_seq += 1;
    let router = s.queue[s.queue_pos];
    let Some(rsp) = res else {
        info!(target: TAG, "Router 0x{router:04x} did not reply to the routing table request");
        s.rtg_info.push((router, "no reply".into(), 0));
        rtg_done_zb(&mut s);
        return;
    };
    if rsp.status != 0 {
        info!(target: TAG, "Router 0x{router:04x} refused its routing table (status 0x{:02x})", rsp.status);
        s.rtg_info.push((router, format!("refused, status 0x{:02x}", rsp.status), 0));
        rtg_done_zb(&mut s);
        return;
    }
    // Keep the whole table: it also tells which way this router sends to other devices
    for e in &rsp.list {
        s.rtg_tables.push(RtgRow { router, dst: e.dst, next_hop: e.next_hop, status: e.status });
    }
    let next = rsp.start_index as usize + rsp.list.len();
    if !rsp.list.is_empty() && next < rsp.entries as usize {
        send_rtg_req_zb(&mut s, router, next as u8); // more pages follow
        return;
    }
    // Route to the gateway: an active one first, else one being re-checked (still the last one used)
    let hop = [0u8, 3].iter().find_map(|&want| {
        s.rtg_tables.iter().find(|e| e.router == router && e.dst == 0x0000 && e.status == want && e.next_hop != router)
    });
    if let Some(h) = hop.map(|e| e.next_hop) {
        s.routes.push((router, h));
        s.rtg_info.push((router, format!("route via 0x{h:04x}"), rsp.entries));
    } else {
        s.rtg_info.push((router, "no gateway route".into(), rsp.entries));
    }
    rtg_done_zb(&mut s);
}

fn send_rtg_req_zb(s: &mut St, dst: u16, start: u8) {
    s.req_seq += 1;
    let seq = s.req_seq;
    if !zigbee::rtg_req(dst, start, rtg_rsp_cb, seq) {
        warn!(target: TAG, "Failed to send Mgmt_Rtg_req to 0x{dst:04x}");
        rtg_done_zb(s);
        return;
    }
    sched::after(MAP_REQ_TIMEOUT_MS, move || rtg_timeout(seq));
}

fn send_lqi_req_zb(s: &mut St, dst: u16, start: u8) {
    s.req_seq += 1;
    let seq = s.req_seq;
    if !zigbee::lqi_req(dst, start, lqi_rsp_cb, seq) {
        warn!(target: TAG, "Failed to send Mgmt_Lqi_req to 0x{dst:04x}");
        router_failed_zb(s);
        return;
    }
    sched::after(MAP_REQ_TIMEOUT_MS, move || lqi_timeout(seq));
}

fn start_scan_zb() {
    let nbs = zigbee::neighbors();
    let mut changed = false;
    let mut s = st();
    if s.map.scanning {
        return;
    }
    s.map.scanning = true;
    s.scan_started_us = now_us();
    s.map.routers_failed = 0;
    s.failed.clear();
    s.routes.clear();
    s.rtg_info.clear();
    s.rtg_tables.clear();
    s.prev = s.devs.iter().filter(|d| d.parent != NO_ADDR).map(|d| (d.ieee, d.parent, d.lqi)).collect();
    s.links.clear();
    s.queue.clear();
    s.queue_pos = 0;
    s.retried = false;
    // Signal last measured by the gateway itself, for neighbors that have not sent anything since (sleeping devices)
    let last: Vec<(u16, u8, Option<i8>)> =
        s.devs.iter().filter(|d| d.rssi.is_some()).filter_map(|d| Some((d.short_addr, d.lqi?, d.rssi))).collect();
    for d in s.devs.iter_mut() {
        d.parent = NO_ADDR;
        if d.rssi.is_none() {
            d.lqi = None;
        }
        d.rssi = None;
    }
    // The gateway's own neighbors: measured directly, including RSSI
    for nb in &nbs {
        let measured = gw_lqi(nb.rssi, nb.lqi);
        let prev = last.iter().find(|p| p.0 == nb.short_addr);
        let (lqi, rssi) = match (measured, prev) {
            (Some(l), _) => (Some(l), (nb.rssi < 0 && nb.rssi > -128).then_some(nb.rssi)),
            (None, Some(&(_, l, r))) => (Some(l), r),
            (None, None) => (None, None),
        };
        if let Some(l) = lqi {
            add_link(&mut s, 0x0000, nb.short_addr, l, nb.relationship);
        }
        if eui64::is_valid(&nb.ieee) {
            if let Some(i) = s.upsert(nb.ieee, nb.short_addr, map_nwk_type(nb.device_type), &mut changed) {
                let d = &mut s.devs[i];
                d.lqi = lqi;
                d.rssi = rssi;
                // In the gateway's neighbor table = linked directly to the gateway (child or adjacent router)
                d.parent = 0x0000;
            }
        }
        if nb.device_type == 1 {
            enqueue_router(&mut s, nb.short_addr);
        }
    }
    // Also query known routers that are not in the gateway's neighbor table
    let routers: Vec<u16> =
        s.devs.iter().filter(|d| d.dev_type == DevType::Router && d.short_addr != NO_ADDR).map(|d| d.short_addr).collect();
    for r in routers {
        enqueue_router(&mut s, r);
    }
    info!(target: TAG, "Starting signal map scan ({} routers to query)", s.queue.len());
    if changed {
        schedule_save();
        emit_simple("devices");
    }
    emit_simple("map");
    next_router_zb(&mut s);
}

fn scan_alarm() {
    zigbee::locked(start_scan_zb);
    sched::after(MAP_PERIOD_MS, scan_alarm);
}

/// Periodic: retry interviewing mains-powered devices not yet interviewed, finish setup of mains-powered devices,
/// re-read switches / plugs silent for more than 60 seconds.
fn tick() {
    let offline_changed = zigbee::locked(|| {
        let mut s = st();
        for d in s.devs.iter_mut() {
            if d.dev_type != DevType::EndDevice && interview_due(d) {
                send_interview_zb(d);
            }
        }
        ms_kick_zb(&mut s);
        poll_mains_zb(&mut s)
    });
    if offline_changed {
        emit_simple("devices");
    }
    rejoin_tick();
    sched::after(TICK_MS, tick);
}

// ---------- API ----------
/// Network is up (called once, in the Zigbee task): schedule the map scan and tick, set up switches / plugs again so
/// the web has their state right away.
pub fn on_network_ready() {
    update_relays(&st()); // no scan yet: weak ones get a path found by the library
    sched::after(MAP_FIRST_MS, scan_alarm);
    sched::after(TICK_MS, tick);
    sched::after(5000, || zigbee::locked(|| ms_kick_zb(&mut st())));
}

/// Device joined / rejoined (in the Zigbee task).
pub fn on_announce(short_addr: u16, ieee: [u8; 8]) {
    let mut changed = false;
    let mut s = st();
    let Some(i) = s.upsert(ieee, short_addr, DevType::Unknown, &mut changed) else {
        if short_addr != 0x0000 {
            warn!(target: TAG, "Device list is full ({DEV_MAX})");
        }
        return;
    };
    let d = &mut s.devs[i];
    d.last_seen_us = now_us();
    d.interview_tries = 0;
    d.interview_sent_us = 0;
    d.setup_step = 0; // rejoined (usually after a reset): the device's bind table is gone, redo it
    d.setup_sent_us = 0;
    d.eps_done = false; // may have new firmware / be a different device: query endpoints again
    d.eps.clear();
    d.ms_state = MsState::Idle;
    d.onoff_known = 0;
    d.offline = false;
    d.miss = 0;
    d.read_pending = false;
    if s.ms.busy && s.ms.addr == short_addr {
        s.ms.busy = false; // drop the unfinished setup, start over
    }
    let rejoin = rejoin_announced(&mut s, ieee);
    drop(s);
    if changed {
        schedule_save();
    }
    if let Some(r) = rejoin {
        emit_rejoin(&r);
        // Give the device and its new parent a moment to settle, then find out who the parent is
        sched::after(REJOIN_SETTLE_MS, move || find_new_parent(ieee));
    }
    crate::chan::on_heard(&ieee, short_addr);
    emit_simple("devices");
    // Wait for the device to finish joining (get the key, request an address) before querying
    sched::after(1500, move || {
        zigbee::locked(|| {
            let mut s = st();
            if let Some(i) = s.find_short(short_addr) {
                if interview_due(&s.devs[i]) {
                    send_interview_zb(&mut s.devs[i]);
                } else {
                    setup_next_zb(&mut s.devs[i]);
                    ms_kick_zb(&mut s);
                }
            }
        })
    });
}

// ---------- Remote buttons ----------
fn run_action(r: Rule) {
    let res = match r.cmd {
        Cmd::Off => onoff(&r.target, r.target_ep, OnOff::Off),
        Cmd::On => onoff(&r.target, r.target_ep, OnOff::On),
        Cmd::Toggle => onoff(&r.target, r.target_ep, OnOff::Toggle),
        Cmd::Open => cover(&r.target, r.target_ep, Cover::Open),
        Cmd::Close => cover(&r.target, r.target_ep, Cover::Close),
        Cmd::Stop => cover(&r.target, r.target_ep, Cover::Stop),
    };
    if res.is_err() {
        warn!(target: TAG, "Button action: could not send {} to {} endpoint {}", r.cmd.as_str(), eui64::format(&r.target), r.target_ep);
    }
}

/// Move a roller shutter / curtain. Fire and forget: the new position arrives in the device's reports.
pub fn cover(ieee: &[u8; 8], ep: u8, mut c: Cover) -> Result<(), CmdErr> {
    let Some(_zb) = zigbee::lock(Some(2000)) else { return Err(CmdErr::Busy) };
    let addr = {
        let s = st();
        let i = s.find_ieee(ieee).filter(|&i| s.devs[i].short_addr != NO_ADDR).ok_or(CmdErr::NotFound)?;
        let d = &s.devs[i];
        if !d.ep_index(ep).is_some_and(|k| d.eps[k].has_in(CL_COVER)) {
            return Err(CmdErr::NotSupported);
        }
        if let Cover::Position(p) = c {
            c = Cover::Lift(d.cover_lift_for(p));
        }
        d.short_addr
    };
    if !zigbee::cover(addr, ep, c) {
        warn!(target: TAG, "Could not send cover command {c:?} to 0x{addr:04x} endpoint {ep}");
        return Err(CmdErr::Failed);
    }
    info!(target: TAG, "Sent cover command {c:?} to 0x{addr:04x} endpoint {ep}");
    Ok(())
}

pub enum ActionErr {
    RemoteNotFound,
    TargetNotFound,
    NotSwitchable,
    Full,
}

/// Assign (Some) or clear (None) what a press of a remote button does.
pub fn set_action(remote: &[u8; 8], button: u8, press: Press, action: Option<([u8; 8], u8, Cmd)>) -> Result<(), ActionErr> {
    {
        let mut s = st();
        if s.find_ieee(remote).is_none() {
            return Err(ActionErr::RemoteNotFound);
        }
        if let Some((target, ep, cmd)) = action {
            let d = s.find_ieee(&target).map(|i| &s.devs[i]).ok_or(ActionErr::TargetNotFound)?;
            let need = if cmd.is_cover() { CL_COVER } else { CL_ONOFF };
            if !d.ep_index(ep).is_some_and(|k| d.eps[k].has_in(need)) {
                return Err(ActionErr::NotSwitchable);
            }
        }
        remote::set_rule(&mut s.rules, *remote, button, press, action).map_err(|_| ActionErr::Full)?;
    }
    schedule_save();
    emit_simple("devices");
    Ok(())
}

pub fn rules() -> Vec<Rule> {
    st().rules.clone()
}

pub fn snapshot() -> Vec<Device> {
    st().devs.clone()
}

pub enum RenameErr {
    NotFound,
    TooLong,
}

pub fn rename(ieee: &[u8; 8], name: &str) -> Result<(), RenameErr> {
    if name.len() > NAME_MAX {
        return Err(RenameErr::TooLong);
    }
    {
        let mut s = st();
        let i = s.find_ieee(ieee).ok_or(RenameErr::NotFound)?;
        s.devs[i].name = name.to_string();
    }
    schedule_save();
    emit_simple("devices");
    Ok(())
}

/// Which widgets of the device the Widgets page hides (bit mask, 0 = all shown).
pub fn set_hidden(ieee: &[u8; 8], hidden: u16) -> bool {
    {
        let mut s = st();
        let Some(i) = s.find_ieee(ieee) else { return false };
        if s.devs[i].hidden == hidden {
            return true;
        }
        s.devs[i].hidden = hidden;
    }
    schedule_save();
    emit_simple("devices");
    true
}

/// Order of the device groups on the Widgets page: listed devices get their place, the others none.
pub fn set_widget_order(order: &[[u8; 8]]) {
    {
        let mut s = st();
        for d in s.devs.iter_mut() {
            d.wpos = order.iter().position(|x| *x == d.ieee).map(|p| p.min(254) as u8);
        }
    }
    schedule_save();
    emit_simple("devices");
}

// ---------- Pick parent again (battery devices) ----------
// A sleepy device's parent keeps a message for it only until its next poll (~7.7 s), and many sensors sleep for minutes
// or hours. So the gateway remembers the request and sends Mgmt_Leave (rejoin) right after hearing from the device, when
// it is awake and polling. Once the device announces itself again, the gateway's own neighbor table or a map scan tells
// which parent it took.

/// Heard again this long after the request without rejoining = it did not act on it: send again
const REJOIN_RESEND_US: i64 = 20_000_000;
const REJOIN_TRIES: u8 = 3;
/// A frame this soon after the first (blind) send may have been on its way already: do not send twice
const REJOIN_BLIND_GAP_US: i64 = 2_000_000;
/// Longest wait for the device to wake up / come back
const REJOIN_WAIT_US: i64 = 2 * 3600 * 1_000_000;
const REJOIN_SETTLE_MS: u64 = 3000;
/// Joined again but no map scan found its parent by then: finish with what is known
const REJOIN_FIND_US: i64 = 5 * 60 * 1_000_000;
/// Keep the outcome this long for the web
const REJOIN_KEEP_US: i64 = 3600 * 1_000_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RejoinPhase {
    /// Waiting for the device to wake up
    Waiting,
    /// Sent while it was awake, waiting for it to join again
    Sent,
    /// Joined again, finding out its parent
    Joined,
    Done,
    Failed,
}

impl RejoinPhase {
    pub fn as_str(self) -> &'static str {
        match self {
            RejoinPhase::Waiting => "waiting",
            RejoinPhase::Sent => "sent",
            RejoinPhase::Joined => "joined",
            RejoinPhase::Done => "done",
            RejoinPhase::Failed => "failed",
        }
    }

    fn active(self) -> bool {
        matches!(self, RejoinPhase::Waiting | RejoinPhase::Sent | RejoinPhase::Joined)
    }
}

#[derive(Clone, Copy)]
pub struct Rejoin {
    pub ieee: [u8; 8],
    pub phase: RejoinPhase,
    /// Parent before the request (NO_ADDR = unknown)
    pub from: u16,
    /// Parent after rejoining (Done; NO_ADDR = unknown)
    pub to: u16,
    /// Times the request was sent while the device was awake
    pub tries: u8,
    pub started_us: i64,
    /// Last time the request was sent, 0 = never
    pub sent_us: i64,
    pub phase_us: i64,
    /// Why it failed (English, shown in the web UI)
    pub error: Option<&'static str>,
}

impl Rejoin {
    fn set_phase(&mut self, p: RejoinPhase) {
        self.phase = p;
        self.phase_us = now_us();
    }
}

fn emit_rejoin(r: &Rejoin) {
    zigbee::emit(
        &serde_json::json!({"type": "rejoin", "ieee": eui64::format(&r.ieee), "phase": r.phase.as_str()}).to_string(),
    );
}

/// The device's parent is now `to`: finish the request and keep the map in step.
fn rejoin_done(s: &mut St, k: usize, to: u16) {
    let ieee = s.rejoins[k].ieee;
    if to != NO_ADDR {
        if let Some(i) = s.find_ieee(&ieee) {
            s.devs[i].parent = to;
        }
    }
    let r = &mut s.rejoins[k];
    r.to = to;
    r.set_phase(RejoinPhase::Done);
    info!(target: TAG, "{} picked its parent again: 0x{:04x} -> 0x{to:04x}", eui64::format(&ieee), r.from);
}

/// Heard from the device (Zigbee lock and ST held): it is awake, so send the request now. Some = the request changed.
fn rejoin_heard_zb(s: &mut St, ieee: [u8; 8], short: u16) -> Option<Rejoin> {
    let now = now_us();
    let r = s.rejoins.iter_mut().find(|r| r.ieee == ieee)?;
    match r.phase {
        RejoinPhase::Waiting if r.sent_us == 0 || now - r.sent_us >= REJOIN_BLIND_GAP_US => {}
        RejoinPhase::Sent if now - r.sent_us >= REJOIN_RESEND_US => {
            if r.tries >= REJOIN_TRIES {
                warn!(target: TAG, "0x{short:04x} keeps talking after {REJOIN_TRIES} leave-and-rejoin requests: it ignores them");
                r.error = Some("The device ignores the request. To move it, pair it again near the new parent.");
                r.set_phase(RejoinPhase::Failed);
                return Some(*r);
            }
        }
        _ => return None,
    }
    if !zigbee::leave_rejoin_zb(short, ieee) {
        return None; // try again next time it is heard
    }
    r.tries += 1;
    r.sent_us = now;
    info!(target: TAG, "0x{short:04x} is awake: asked it to leave and rejoin (try {})", r.tries);
    let changed = r.phase != RejoinPhase::Sent;
    r.set_phase(RejoinPhase::Sent);
    changed.then_some(*r)
}

/// The device announced itself again (ST held). Some = it was asked to pick its parent again.
fn rejoin_announced(s: &mut St, ieee: [u8; 8]) -> Option<Rejoin> {
    let r = s.rejoins.iter_mut().find(|r| r.ieee == ieee && matches!(r.phase, RejoinPhase::Waiting | RejoinPhase::Sent))?;
    r.set_phase(RejoinPhase::Joined);
    info!(target: TAG, "{} joined again, finding its new parent", eui64::format(&ieee));
    Some(*r)
}

/// After rejoining: a child of the gateway shows in its own neighbor table; otherwise ask the routers (map scan).
fn find_new_parent(ieee: [u8; 8]) {
    let done = zigbee::locked(|| {
        let nbs = zigbee::neighbors();
        let mut s = st();
        let k = s.rejoins.iter().position(|r| r.ieee == ieee && r.phase == RejoinPhase::Joined)?;
        let short = s.find_ieee(&ieee).map(|i| s.devs[i].short_addr)?;
        if nbs.iter().any(|n| n.short_addr == short && n.relationship == 1) {
            rejoin_done(&mut s, k, 0x0000);
            return Some(s.rejoins[k]);
        }
        drop(s);
        start_scan_zb(); // if a scan is already running, rejoin_after_scan starts another one
        None
    });
    if let Some(r) = done {
        emit_rejoin(&r);
        emit_simple("devices");
    }
}

/// A map scan finished (ST held): devices that joined again before it started now have a known parent.
fn rejoin_after_scan(s: &mut St) {
    let mut rescan = false;
    for k in 0..s.rejoins.len() {
        if s.rejoins[k].phase != RejoinPhase::Joined {
            continue;
        }
        if s.scan_started_us < s.rejoins[k].phase_us {
            rescan = true; // the scan was already running when it rejoined
            continue;
        }
        let parent = s.find_ieee(&s.rejoins[k].ieee).map_or(NO_ADDR, |i| s.devs[i].parent);
        rejoin_done(s, k, parent);
        emit_rejoin(&s.rejoins[k]);
    }
    if rescan {
        sched::after(1000, || {
            let _ = scan_map();
        });
    }
}

/// Deadlines and clean-up (every tick).
fn rejoin_tick() {
    let now = now_us();
    let mut changed = Vec::new();
    {
        let mut s = st();
        for k in 0..s.rejoins.len() {
            let r = s.rejoins[k];
            match r.phase {
                RejoinPhase::Waiting | RejoinPhase::Sent if now - r.started_us > REJOIN_WAIT_US => {
                    let r = &mut s.rejoins[k];
                    r.error = Some(if r.phase == RejoinPhase::Waiting {
                        "The device did not wake up within 2 hours. Press its button to wake it, then try again."
                    } else {
                        "Not heard from since the request. If it does not respond, pair it again."
                    });
                    r.set_phase(RejoinPhase::Failed);
                    changed.push(*r);
                }
                RejoinPhase::Joined if now - r.phase_us > REJOIN_FIND_US => {
                    let parent = s.find_ieee(&r.ieee).map_or(NO_ADDR, |i| s.devs[i].parent);
                    rejoin_done(&mut s, k, parent);
                    changed.push(s.rejoins[k]);
                }
                _ => {}
            }
        }
        s.rejoins.retain(|r| r.phase.active() || now - r.phase_us < REJOIN_KEEP_US);
    }
    for r in &changed {
        emit_rejoin(r);
    }
}

pub enum RejoinErr {
    NotFound,
    NotEndDevice,
    Busy,
}

/// Make a battery device pick its parent again. The gateway sends the request every time it hears the device while
/// it is awake, until the device joins again; the outcome is in `rejoins()` and pushed as "rejoin" events.
pub fn rechoose_parent(ieee: &[u8; 8]) -> Result<Rejoin, RejoinErr> {
    if !zigbee::running() {
        return Err(RejoinErr::Busy);
    }
    let Some(_zb) = zigbee::lock(Some(2000)) else { return Err(RejoinErr::Busy) };
    let mut s = st();
    let d = s.find_ieee(ieee).map(|i| &s.devs[i]).filter(|d| d.short_addr != NO_ADDR).ok_or(RejoinErr::NotFound)?;
    if d.dev_type != DevType::EndDevice {
        return Err(RejoinErr::NotEndDevice);
    }
    let (short, from) = (d.short_addr, d.parent);
    if let Some(r) = s.rejoins.iter().find(|r| r.ieee == *ieee && r.phase.active()) {
        return Ok(*r); // already in progress
    }
    let now = now_us();
    let mut r = Rejoin {
        ieee: *ieee,
        phase: RejoinPhase::Waiting,
        from,
        to: NO_ADDR,
        tries: 0,
        started_us: now,
        sent_us: 0,
        phase_us: now,
        error: None,
    };
    // Also send right away: a device that polls often, or was just woken by its button, gets it now. If it is asleep
    // the parent drops it after a few seconds, and it is sent again when the device is next heard.
    if zigbee::leave_rejoin_zb(short, *ieee) {
        r.sent_us = now;
    }
    info!(target: TAG, "0x{short:04x} will pick its parent again (now 0x{from:04x}), waiting for it to wake up");
    s.rejoins.retain(|x| x.ieee != *ieee);
    s.rejoins.push(r);
    drop(s);
    emit_rejoin(&r);
    Ok(r)
}

/// Stop waiting for the device. false if there is nothing to stop (already joined again or finished).
pub fn cancel_rejoin(ieee: &[u8; 8]) -> bool {
    let mut s = st();
    let n = s.rejoins.len();
    s.rejoins.retain(|r| !(r.ieee == *ieee && matches!(r.phase, RejoinPhase::Waiting | RejoinPhase::Sent)));
    let stopped = s.rejoins.len() < n;
    drop(s);
    if stopped {
        info!(target: TAG, "Stopped asking {} to pick its parent again", eui64::format(ieee));
        emit_simple("devices");
    }
    stopped
}

/// Pick-parent-again requests in progress and recent outcomes.
pub fn rejoins() -> Vec<Rejoin> {
    st().rejoins.clone()
}

/// Start a signal map scan (runs in the background for a few to a few dozen seconds). Err if Zigbee is busy.
pub fn scan_map() -> Result<(), ()> {
    let _g = zigbee::lock(Some(2000)).ok_or(())?;
    start_scan_zb();
    Ok(())
}

/// Routers that did not return their neighbor table in the last scan.
pub fn failed_routers() -> Vec<u16> {
    st().failed.clone()
}

/// Routing table outcome per router: (router, outcome, entries).
pub fn rtg_info() -> Vec<(u16, String, u8)> {
    st().rtg_info.clone()
}

pub fn rtg_tables() -> Vec<RtgRow> {
    st().rtg_tables.clone()
}

pub fn get_map() -> (Vec<Link>, MapInfo) {
    let s = st();
    let mut info = s.map;
    if s.map.scanning {
        info.routers_total = s.queue.len() as u8;
    }
    (s.links.clone(), info)
}

/// Recently received ZCL packets, newest first.
pub fn get_frames() -> Vec<FrameLog> {
    st().frames.iter().cloned().collect()
}
