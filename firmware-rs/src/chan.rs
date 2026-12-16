//! Keep the Zigbee network off busy WiFi channels.
//!
//! A few minutes after start and then every 6 hours: scan WiFi, score the Zigbee candidate channels (zgw_core::channel)
//! and move the network when a strong WiFi network sits right on the current channel and another one is clearly quieter.
//! At most one move per day, so a WiFi router that keeps hopping channels cannot make the network hop too.

use std::sync::Mutex;

use log::{info, warn};
use zgw_core::channel;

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
}

static LAST: Mutex<Check> = Mutex::new(Check {
    at_us: 0,
    channel: 0,
    networks: 0,
    load_dbm: Vec::new(),
    moved_to: None,
});
static LAST_MOVE_US: Mutex<Option<i64>> = Mutex::new(None);

pub fn last() -> Check {
    LAST.lock().unwrap().clone()
}

pub fn start() {
    sched::after(FIRST_MS, run);
}

fn run() {
    // The WiFi scan blocks for a few seconds: do it in its own short-lived task, not in the scheduler
    crate::util::spawn(c"zb_chan", 4096, 2, check);
    sched::after(PERIOD_MS, run);
}

/// Move the network now (also used by the web API). Counts as the move of the day for the automatic check.
/// If no router answers after the move, none of them followed: take the gateway back to the old channel.
pub fn move_to(to: u8) -> bool {
    let Some(from) = zigbee::current_channel() else { return false };
    if from == to || !zigbee::change_channel(to) {
        return from == to;
    }
    *LAST_MOVE_US.lock().unwrap() = Some(now_us());
    sched::after(VERIFY_MS, move || match zigbee::current_channel() {
        Some(c) if c == to => {
            info!(target: TAG, "Network is now on channel {c}");
            sched::after(CHECK_ROUTERS_MS, move || {
                if devices::scan_map().is_ok() {
                    sched::after(SCAN_WAIT_MS, move || check_routers(from, to));
                }
            });
        }
        c => warn!(target: TAG, "Network still on channel {c:?} after asking to move to {to}"),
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
    let mut moved_to = None;
    if let Some(to) = channel::should_move(cur, &aps) {
        let recent = LAST_MOVE_US.lock().unwrap().is_some_and(|t| now_us() - t < MIN_GAP_US);
        if recent {
            info!(target: TAG, "Channel {to} would be quieter, but the network already moved in the last 24 h");
        } else if move_to(to) {
            moved_to = Some(to);
        }
    }
    *LAST.lock().unwrap() = Check { at_us: now_us(), channel: cur, networks: aps.len(), load_dbm, moved_to };
}
