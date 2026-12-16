//! Keep the Zigbee network off busy WiFi channels.
//!
//! The channel is chosen from a WiFi scan when the network is first formed (zigbee::form_on_quiet_channel); that is the
//! only free choice. Moving later has a cost: mains-powered devices follow at once, but battery devices sleep and miss
//! the broadcast, and many cheap ones never look for the network on another channel. So:
//! - A few minutes after start and then every 6 hours, scan WiFi and score the candidate channels (zgw_core::channel).
//! - Move automatically only if the network has no battery devices, the same better channel came out of two checks
//!   in a row (a WiFi router briefly hopping channels does not count), and there was no move in the last 24 hours.
//! - With battery devices, only report the better channel. The user can start a safe move (start_move):
//!   1. Notify: each battery device is told to switch on its own, right after it is heard (it is awake and polls its
//!      parent for a few seconds after sending). Heard again on the old channel later = it did not switch: tell it again.
//!   2. Once every battery device was told, keep the network where it is for CONFIRM_US: a device still heard on the
//!      old channel did not switch and is told again; after MAX_TELLS it does not switch on request. If no device
//!      switched, the move is cancelled with nothing changed (cheap sensors such as the Tuya TS0201 ignore the request).
//!      Otherwise (or after NOTIFY_MAX_US) move the whole network.
//!   3. Verify: wait for each battery device to show up on the new channel. If none does within VERIFY_MAX_US, none of
//!      them switched: take the whole network back.
//!   The move can be cancelled only while no device has been told yet. While waiting on the new channel with no
//!   device back, the user can take the network back right away (go_back). The state is kept in flash so a restart in the
//!   middle finishes the move instead of leaving devices split over two channels.

use std::sync::Mutex;

use log::{info, warn};
use zgw_core::channel;
use zgw_core::device::{DevType, NO_ADDR};

use crate::nvs::Nvs;
use crate::util::now_us;
use crate::{devices, sched, wifi, zigbee};

const TAG: &str = "ZB_CHAN";
const FIRST_MS: u64 = 3 * 60 * 1000;
const PERIOD_MS: u64 = 6 * 60 * 60 * 1000;
const MIN_GAP_US: i64 = 24 * 3600 * 1_000_000;
const VERIFY_MS: u64 = 30_000;
/// Give routers time to settle on the new channel before checking that they answer
const CHECK_ROUTERS_MS: u64 = 2 * 60 * 1000;
/// Long enough for a map scan to ask every router (6 s timeout each)
const SCAN_WAIT_MS: u64 = 90_000;

/// Longest wait for every battery device to wake up and be told
const NOTIFY_MAX_US: i64 = 2 * 3600 * 1_000_000;
/// Longest wait for battery devices to show up on the new channel
const VERIFY_MAX_US: i64 = 2 * 3600 * 1_000_000;
/// Heard on the old channel this long after being told = it did not switch
const RETELL_US: i64 = 20_000_000;
const MAX_TELLS: u8 = 3;
/// After the last device was told, how long it must stay silent on the old channel before everyone moves
const CONFIRM_US: i64 = 10 * 60 * 1_000_000;
const TICK_MS: u64 = 60_000;
/// After a restart, wait for the network to be up before resuming a move
const RESUME_MS: u64 = 60_000;
const NS: &str = "zbchan";

#[derive(Clone, Default)]
pub struct Check {
    /// When the last check ran, 0 = not yet
    pub at_us: i64,
    pub channel: u8,
    /// WiFi networks heard
    pub networks: usize,
    /// WiFi power on each candidate channel, dBm (None = nothing heard there)
    pub load_dbm: Vec<(u8, Option<f32>)>,
    /// Channel the network was moved to by this check
    pub moved_to: Option<u8>,
    /// Quieter channel found but not used because battery devices could get lost
    pub suggested: Option<u8>,
}

static LAST: Mutex<Check> = Mutex::new(Check {
    at_us: 0,
    channel: 0,
    networks: 0,
    load_dbm: Vec::new(),
    moved_to: None,
    suggested: None,
});
/// Better channel found by the previous check (must repeat before moving)
static PENDING: Mutex<Option<u8>> = Mutex::new(None);
static LAST_MOVE_US: Mutex<Option<i64>> = Mutex::new(None);

pub fn last() -> Check {
    LAST.lock().unwrap().clone()
}

// ---------- Safe move with battery devices ----------
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    /// Telling battery devices one by one as they wake up
    Notify,
    /// Moving the whole network
    Moving,
    /// Network moved, waiting for battery devices to show up
    Verify,
    /// Finished (some devices may not have come back, see Sleeper::back)
    Done,
    /// No battery device came back: the network went back to the old channel
    RolledBack,
    /// Stopped before anything changed
    Cancelled,
}

impl Phase {
    pub fn as_str(self) -> &'static str {
        match self {
            Phase::Notify => "notify",
            Phase::Moving => "moving",
            Phase::Verify => "verify",
            Phase::Done => "done",
            Phase::RolledBack => "rolled_back",
            Phase::Cancelled => "cancelled",
        }
    }

    fn active(self) -> bool {
        matches!(self, Phase::Notify | Phase::Moving | Phase::Verify)
    }

    fn code(self) -> u8 {
        match self {
            Phase::Notify => 1,
            Phase::Moving => 2,
            Phase::Verify => 3,
            _ => 0,
        }
    }
}

/// A battery device taking part in a safe move.
#[derive(Clone)]
pub struct Sleeper {
    pub ieee: [u8; 8],
    pub short: u16,
    /// Last time it was told to switch, 0 = not yet
    pub told_us: i64,
    pub tells: u8,
    /// Kept talking on the old channel after MAX_TELLS: this model does not switch on request
    pub ignored: bool,
    /// Heard on the new channel
    pub back: bool,
}

#[derive(Clone)]
pub struct Move {
    pub phase: Phase,
    pub from: u8,
    pub to: u8,
    pub started_us: i64,
    pub phase_us: i64,
    pub devs: Vec<Sleeper>,
    /// Why it ended the way it did (English, shown in the web UI)
    pub note: Option<&'static str>,
    /// Moved without waiting: battery devices are paired again (pairing opens on the new channel)
    pub repair: bool,
}

impl Move {
    fn set_phase(&mut self, p: Phase) {
        self.phase = p;
        self.phase_us = now_us();
        save(self);
        zigbee::emit("{\"type\":\"channel_move\"}");
    }

    fn told_any(&self) -> bool {
        self.devs.iter().any(|d| d.told_us != 0 && !d.ignored)
    }

    /// Every device was told (or ignores us): seconds left before the network moves, None = still telling.
    pub fn move_in_s(&self) -> Option<i64> {
        if self.phase != Phase::Notify || !self.devs.iter().all(|d| d.told_us != 0 || d.ignored) {
            return None;
        }
        let last = self.devs.iter().map(|d| d.told_us).max().unwrap_or(0);
        Some(((last + CONFIRM_US - now_us()) / 1_000_000).max(0))
    }
}

static MOVE: Mutex<Option<Move>> = Mutex::new(None);

pub fn current_move() -> Option<Move> {
    MOVE.lock().unwrap().clone()
}

fn active() -> bool {
    MOVE.lock().unwrap().as_ref().is_some_and(|m| m.phase.active())
}

/// Flash record: [version, phase, from, to, told_any]
fn save(m: &Move) {
    let Ok(h) = Nvs::open(NS, true) else { return };
    let r = if m.phase.active() {
        h.set_blob("move", &[1, m.phase.code(), m.from, m.to, m.told_any() as u8])
    } else {
        h.erase_key("move")
    };
    if r.and_then(|_| h.commit()).is_err() {
        warn!(target: TAG, "Could not save the channel move state");
    }
}

fn sleepers() -> Vec<Sleeper> {
    devices::snapshot()
        .iter()
        .filter(|d| d.dev_type == DevType::EndDevice && d.short_addr != NO_ADDR)
        .map(|d| Sleeper { ieee: d.ieee, short: d.short_addr, told_us: 0, tells: 0, ignored: false, back: false })
        .collect()
}

pub enum StartErr {
    NotRunning,
    Busy,
    SameChannel,
}

/// Start a safe move to `to`. Without battery devices the network moves at once.
pub fn start_move(to: u8) -> Result<(), StartErr> {
    if active() {
        return Err(StartErr::Busy);
    }
    let from = zigbee::current_channel().ok_or(StartErr::NotRunning)?;
    if from == to {
        return Err(StartErr::SameChannel);
    }
    let devs = sleepers();
    let now = now_us();
    let phase = if devs.is_empty() { Phase::Moving } else { Phase::Notify };
    let mut m = Move { phase, from, to, started_us: now, phase_us: now, devs, note: None, repair: false };
    info!(target: TAG, "Safe move {from} -> {to}: {} battery devices to tell first", m.devs.len());
    m.set_phase(phase);
    *MOVE.lock().unwrap() = Some(m);
    if phase == Phase::Moving {
        do_move();
    } else {
        sched::after(TICK_MS, tick);
    }
    Ok(())
}

pub enum BackErr {
    NotWaiting,
    SomeBack,
}

/// Waiting on the new channel and no battery device back yet: take the whole network back to the old channel now.
pub fn go_back() -> Result<(), BackErr> {
    let mut g = MOVE.lock().unwrap();
    let m = g.as_mut().filter(|m| m.phase == Phase::Verify).ok_or(BackErr::NotWaiting)?;
    if m.devs.iter().any(|d| d.back) {
        return Err(BackErr::SomeBack);
    }
    m.note = Some("Moved back to the old channel on request");
    m.set_phase(Phase::RolledBack);
    let (from, to) = (m.to, m.from);
    drop(g);
    warn!(target: TAG, "Going back to channel {to} on request");
    move_network(from, to);
    Ok(())
}

/// While telling battery devices: move the network now. For devices that ignore the request (Tuya TS0201): the user
/// pairs them again, so pairing opens as soon as the network is on the new channel.
pub fn move_now() -> bool {
    let mut g = MOVE.lock().unwrap();
    let Some(m) = g.as_mut().filter(|m| m.phase == Phase::Notify) else { return false };
    m.repair = true;
    m.set_phase(Phase::Moving);
    drop(g);
    info!(target: TAG, "Moving now; battery devices will be paired again");
    do_move();
    true
}

/// Pairing window opened after a move with re-pairing
const REPAIR_PERMIT_S: u8 = 240;

pub enum CancelErr {
    NotActive,
    TooLate,
}

/// Stop a safe move; only possible while no device has been told to switch.
pub fn cancel_move() -> Result<(), CancelErr> {
    let mut g = MOVE.lock().unwrap();
    match g.as_mut() {
        Some(m) if m.phase == Phase::Notify && m.devs.iter().all(|d| d.told_us == 0) => {
            m.note = Some("Cancelled before any device was told to switch");
            m.set_phase(Phase::Cancelled);
            info!(target: TAG, "Channel move cancelled");
            Ok(())
        }
        Some(m) if m.phase.active() => Err(CancelErr::TooLate),
        _ => Err(CancelErr::NotActive),
    }
}

/// A device was heard (Zigbee task, lock held): tell it to switch while it is awake, or count it as back.
pub fn on_heard(ieee: &[u8; 8], short: u16) {
    let mut g = MOVE.lock().unwrap();
    let Some(m) = g.as_mut() else { return };
    let to = m.to;
    let Some(d) = m.devs.iter_mut().find(|d| d.ieee == *ieee) else { return };
    d.short = short;
    let now = now_us();
    match m.phase {
        Phase::Notify | Phase::Moving => {
            if d.ignored || (d.told_us != 0 && now - d.told_us < RETELL_US) {
                return;
            }
            if d.tells >= MAX_TELLS {
                d.ignored = true;
                warn!(target: TAG, "0x{short:04x} keeps talking on the old channel; it does not switch on request");
            } else if zigbee::nwk_update_zb(short, to) {
                d.told_us = now;
                d.tells += 1;
                info!(target: TAG, "Told 0x{short:04x} to switch to channel {to} (try {})", d.tells);
            }
            if m.phase == Phase::Notify {
                notify_progress(m);
            } else {
                save(m);
            }
            zigbee::emit("{\"type\":\"channel_move\"}");
        }
        Phase::Verify if !d.back => {
            d.back = true;
            info!(target: TAG, "0x{short:04x} is back on channel {to}");
            if m.devs.iter().all(|d| d.back) {
                m.note = None;
                m.set_phase(Phase::Done);
                info!(target: TAG, "Every battery device is on channel {to}");
            } else {
                zigbee::emit("{\"type\":\"channel_move\"}");
            }
        }
        _ => {}
    }
}

/// In Notify: everyone told (or ignoring us) -> move the network, or give up if nobody accepted.
fn notify_progress(m: &mut Move) {
    if !m.devs.iter().all(|d| d.told_us != 0 || d.ignored) {
        save(m);
        return;
    }
    if m.devs.iter().all(|d| d.ignored) {
        m.note = Some("The battery devices do not switch channel on request; nothing was moved");
        m.set_phase(Phase::Cancelled);
        warn!(target: TAG, "No battery device accepted the switch, move cancelled");
        return;
    }
    save(m); // tick moves the network once no told device was heard for CONFIRM_US
}

/// Move the whole network (scheduler task, no lock held).
fn do_move() {
    let Some((from, to)) = MOVE.lock().unwrap().as_ref().filter(|m| m.phase == Phase::Moving).map(|m| (m.from, m.to))
    else {
        return;
    };
    if !move_network(from, to) {
        // Zigbee busy: try again shortly (devices told to switch are already waiting on the new channel)
        warn!(target: TAG, "Could not start the network move, retrying");
        sched::after(10_000, do_move);
    }
}

/// The gateway is on `ch` after a move: start waiting for the battery devices.
fn on_network_moved(ch: u8) {
    let mut g = MOVE.lock().unwrap();
    if let Some(m) = g.as_mut().filter(|m| m.phase == Phase::Moving && m.to == ch) {
        m.set_phase(Phase::Verify);
        let repair = m.repair && !m.devs.is_empty();
        drop(g);
        if repair && zigbee::permit_join(REPAIR_PERMIT_S, None).is_err() {
            warn!(target: TAG, "Could not open pairing after the move");
        }
        sched::after(TICK_MS, tick);
    }
}

/// Deadlines (scheduler task, every minute while a move is in progress).
fn tick() {
    let mut g = MOVE.lock().unwrap();
    let Some(m) = g.as_mut() else { return };
    let now = now_us();
    let mut back_to = None;
    match m.phase {
        Phase::Notify if m.move_in_s() == Some(0) && m.told_any() => {
            info!(target: TAG, "No told device was heard on channel {} since; moving the network", m.from);
            m.set_phase(Phase::Moving);
            drop(g);
            do_move();
            return;
        }
        Phase::Notify if now - m.started_us > NOTIFY_MAX_US => {
            if m.told_any() {
                info!(target: TAG, "Not every battery device woke up in time; moving the network anyway");
                m.set_phase(Phase::Moving);
                drop(g);
                do_move();
                return;
            }
            m.note = Some("No battery device woke up in time; nothing was moved");
            m.set_phase(Phase::Cancelled);
        }
        Phase::Verify if m.devs.iter().all(|d| d.back) => {
            m.set_phase(Phase::Done);
        }
        Phase::Verify if now - m.phase_us > VERIFY_MAX_US => {
            if m.devs.iter().any(|d| d.back) {
                let missing = m.devs.iter().filter(|d| !d.back).count();
                warn!(target: TAG, "{missing} battery devices did not come back on channel {}", m.to);
                m.note = Some("Some battery devices did not come back; pair them again");
                m.set_phase(Phase::Done);
            } else {
                warn!(target: TAG, "No battery device came back on channel {}; going back to {}", m.to, m.from);
                m.note = Some("No battery device came back, so the network went back to the old channel");
                m.set_phase(Phase::RolledBack);
                back_to = Some((m.to, m.from));
            }
        }
        _ => {}
    }
    let again = m.phase.active();
    drop(g);
    if let Some((from, to)) = back_to {
        move_network(from, to);
    }
    if again {
        sched::after(TICK_MS, tick);
    }
}

/// After a restart: finish a move that was in progress.
fn resume() {
    let Some(rec) = Nvs::open(NS, false).ok().and_then(|h| h.get_blob("move")) else { return };
    let &[1, phase, from, to, told_any] = rec.as_slice() else { return };
    let Some(cur) = zigbee::current_channel() else {
        sched::after(RESUME_MS, resume); // network not up yet
        return;
    };
    let now = now_us();
    let mut m = Move { phase: Phase::Moving, from, to, started_us: now, phase_us: now, devs: sleepers(), note: None, repair: false };
    if cur == to {
        info!(target: TAG, "Resuming the move to channel {to}: waiting for battery devices");
        m.set_phase(Phase::Verify);
        *MOVE.lock().unwrap() = Some(m);
        sched::after(TICK_MS, tick);
    } else if cur == from && phase == 1 && told_any == 0 {
        info!(target: TAG, "Restarting the move to channel {to}");
        if let Some(h) = Nvs::open(NS, true).ok() {
            let _ = h.erase_key("move").and_then(|_| h.commit());
        }
        let _ = start_move(to);
    } else if cur == from {
        // Some devices were told (which ones is not saved): count everyone as told once and confirm again, so a
        // device that stayed on this channel is heard and told again before the network moves
        for d in &mut m.devs {
            d.told_us = now;
            d.tells = 1;
        }
        if phase == 2 {
            info!(target: TAG, "Resuming the move to channel {to}: moving the network");
            m.set_phase(Phase::Moving);
            *MOVE.lock().unwrap() = Some(m);
            do_move();
        } else {
            info!(target: TAG, "Resuming the move to channel {to}: confirming the devices switched");
            m.set_phase(Phase::Notify);
            *MOVE.lock().unwrap() = Some(m);
            sched::after(TICK_MS, tick);
        }
    } else if let Ok(h) = Nvs::open(NS, true) {
        let _ = h.erase_key("move").and_then(|_| h.commit());
    }
}

// ---------- Network move and automatic check ----------
pub fn start() {
    sched::after(FIRST_MS, run);
    sched::after(RESUME_MS, resume);
}

fn run() {
    // The WiFi scan blocks for a few seconds: do it in its own short-lived task, not in the scheduler
    crate::util::spawn(c"zb_chan", 4096, 2, check);
    sched::after(PERIOD_MS, run);
}

/// Move the network now without waiting for battery devices (automatic check, no battery devices).
pub fn move_to(to: u8) -> bool {
    let Some(from) = zigbee::current_channel() else { return false };
    from == to || move_network(from, to)
}

/// Broadcast the move, check the gateway followed, then that routers answer on the new channel.
/// If no router answers, none of them followed: take the gateway back to the old channel.
fn move_network(from: u8, to: u8) -> bool {
    if !zigbee::change_channel(to) {
        return false;
    }
    *LAST_MOVE_US.lock().unwrap() = Some(now_us());
    sched::after(VERIFY_MS, move || match zigbee::current_channel() {
        Some(c) if c == to => {
            info!(target: TAG, "Network is now on channel {c}");
            on_network_moved(c);
            sched::after(CHECK_ROUTERS_MS, move || {
                if devices::scan_map().is_ok() {
                    sched::after(SCAN_WAIT_MS, move || check_routers(from, to));
                }
            });
        }
        c => {
            warn!(target: TAG, "Network still on channel {c:?} after asking to move to {to}, asking the gateway again");
            zigbee::move_self(to);
            sched::after(VERIFY_MS, move || {
                if zigbee::current_channel() == Some(to) {
                    on_network_moved(to);
                }
            });
        }
    });
    true
}

fn check_routers(from: u8, to: u8) {
    let (_, m) = devices::get_map();
    if m.scanning || m.routers_total == 0 || m.routers_failed < m.routers_total {
        info!(target: TAG, "{}/{} routers answer on channel {to}", m.routers_total - m.routers_failed, m.routers_total);
        return;
    }
    warn!(target: TAG, "No router answers on channel {to}, taking the gateway back to channel {from}");
    if zigbee::current_channel() == Some(to) {
        zigbee::move_self(from);
    }
}

fn check() {
    if active() {
        return; // a safe move is in progress
    }
    let Some(cur) = zigbee::current_channel() else { return };
    let Some(aps) = wifi::scan_channels() else {
        warn!(target: TAG, "WiFi busy, channel check skipped");
        return;
    };
    let load_dbm = channel::CANDIDATES
        .iter()
        .map(|&c| {
            let mw = channel::wifi_load(c, &aps);
            (c, (mw > 0.0).then(|| (10.0 * mw.log10()) as f32))
        })
        .collect::<Vec<_>>();
    let fmt = |l: &Option<f32>| l.map_or("-".to_string(), |v| format!("{v:.0} dBm"));
    info!(
        target: TAG,
        "Channel {cur}, {} WiFi networks; WiFi power per Zigbee channel: {}",
        aps.len(),
        load_dbm.iter().map(|(c, l)| format!("{c}: {}", fmt(l))).collect::<Vec<_>>().join(", ")
    );
    let (mut moved_to, mut suggested) = (None, None);
    let target = channel::should_move(cur, &aps);
    let confirmed = target.is_some() && std::mem::replace(&mut *PENDING.lock().unwrap(), target) == target;
    if let Some(to) = target {
        let battery = devices::snapshot().iter().filter(|d| d.dev_type == DevType::EndDevice).count();
        let recent = LAST_MOVE_US.lock().unwrap().is_some_and(|t| now_us() - t < MIN_GAP_US);
        if battery > 0 {
            suggested = Some(to);
            info!(target: TAG, "Channel {to} is quieter; not moving on our own: {battery} battery devices could get lost");
        } else if !confirmed {
            info!(target: TAG, "Channel {to} is quieter; moving if the next check agrees");
        } else if recent {
            info!(target: TAG, "Channel {to} is quieter, but the network already moved in the last 24 h");
        } else if move_to(to) {
            moved_to = Some(to);
            *PENDING.lock().unwrap() = None;
        }
    }
    *LAST.lock().unwrap() = Check { at_us: now_us(), channel: cur, networks: aps.len(), load_dbm, moved_to, suggested };
}
