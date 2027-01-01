//! Wi-Fi devices: self-made ESP32 boards that talk to the gateway over one UDP socket (port 47800), so they never take
//! one of the web server's 8 sockets. Protocol: docs/WIFI_DEVICE_PROTOCOL.md; message and auth logic: zgw_core::wdev.
//!
//! - Paired boards are stored in NVS (namespace "wdev", key "boards", version "ver").
//! - "Add Wi-Fi device" on the web opens a 2-minute window: boards saying hello without a key we know are listed, and
//!   the user accepts them. The gateway then answers with a fresh random device key.
//! - A small task blocks on the socket; timers (resends, command timeouts, offline check) run in `sched`.
//! - Events go through the same bus as Zigbee (`zigbee::emit`): "devices" when something changed, "onoff_result" for
//!   commands, "wdev_pair" when the pairing list changed. The external API turns them into thing events.

use std::net::{SocketAddr, UdpSocket};
use std::sync::{Mutex, OnceLock};

use log::{info, warn};
use zgw_core::eui64;
use zgw_core::wdev::*;

use crate::nvs::Nvs;
use crate::sched;
use crate::util::now_us;
use crate::zigbee::emit;

const TAG: &str = "WDEV";
const NS: &str = "wdev";
const TICK_MS: u64 = 5000;
/// After Accept, a board that missed the welcome (rebooted meanwhile) gets the key again on its next hello
const WELCOME_AGAIN_US: i64 = 60_000_000;
/// Hellos seen during pairing stay listed this long after the board stops sending them
const CAND_KEEP_US: i64 = 30_000_000;
const NAME_MAX: usize = zgw_core::device::NAME_MAX;

/// Runtime info about a paired board (not stored)
#[derive(Clone, Default)]
struct Live {
    addr: Option<SocketAddr>,
    states: Vec<EpState>,
    /// Hardware status from the last heartbeat that had one
    hw: Option<Hw>,
    /// Online as last reported to the web
    was_online: bool,
    /// Accepted at this time: hellos without a valid tag still get the key for a while
    accepted_us: i64,
    /// Last `rehello` sent (rate limit)
    rehello_us: i64,
}

struct Cand {
    hello: Hello,
    addr: SocketAddr,
    seen_us: i64,
}

#[derive(Clone, Copy)]
struct Pending {
    mac: [u8; 6],
    ep: u8,
    c: u32,
    cmd: SwitchCmd,
    resends: u8,
}

struct St {
    boards: Vec<Board>,
    links: Vec<Link>,
    live: Vec<Live>,
    pair_until_us: i64,
    cands: Vec<Cand>,
    cmds: Vec<Pending>,
    next_c: u32,
    /// Last log of a dropped packet (rate limit)
    drop_log_us: i64,
}

static ST: Mutex<St> = Mutex::new(St {
    boards: Vec::new(),
    links: Vec::new(),
    live: Vec::new(),
    pair_until_us: 0,
    cands: Vec::new(),
    cmds: Vec::new(),
    next_c: 0,
    drop_log_us: 0,
});
static SOCK: OnceLock<UdpSocket> = OnceLock::new();

fn st() -> std::sync::MutexGuard<'static, St> {
    ST.lock().unwrap()
}

/// Datagrams to send once the lock is released: (to, body, key to seal with)
type Out = Vec<(SocketAddr, String, Option<[u8; KEY_LEN]>)>;

fn send_all(out: Out) {
    let Some(sock) = SOCK.get() else { return };
    for (to, body, key) in out {
        if let Err(e) = sock.send_to(seal(&body, key.as_ref()).as_bytes(), to) {
            warn!(target: TAG, "Could not send to {to}: {e}");
        }
    }
}

fn emit_devices() {
    emit("{\"type\":\"devices\"}");
}

fn emit_pair() {
    emit("{\"type\":\"wdev_pair\"}");
}

fn emit_result(mac: &[u8; 6], ep: u8, ok: bool, error: &str) {
    let ieee = eui64::format(&ieee_of(mac));
    emit(&serde_json::json!({ "type": "onoff_result", "ieee": ieee, "ep": ep, "ok": ok, "error": error }).to_string());
}

// ---------- Storage ----------
fn save(boards: &[Board]) {
    let blob = encode_boards(boards);
    let Ok(h) = Nvs::open(NS, true) else { return };
    let _ = h.set_u8("ver", BOARDS_VERSION);
    match h.set_blob("boards", &blob).and_then(|_| h.commit()) {
        Ok(()) => {}
        Err(e) => warn!(target: TAG, "Could not save Wi-Fi devices: {e}"),
    }
}

fn save_now() {
    let boards = st().boards.clone();
    save(&boards);
}

/// Load the paired boards and start listening.
pub fn start() {
    {
        let mut s = st();
        if let Ok(h) = Nvs::open(NS, false) {
            if h.get_u8("ver") == Some(BOARDS_VERSION) {
                s.boards = h.get_blob("boards").and_then(|b| decode_boards(&b)).unwrap_or_default();
            }
        }
        let n = s.boards.len();
        s.links = vec![Link::default(); n];
        s.live = vec![Live::default(); n];
        info!(target: TAG, "Loaded {n} Wi-Fi devices");
    }
    crate::util::spawn(c"wdev", 7168, 5, rx_task);
    sched::after(TICK_MS, tick);
}

fn rx_task() {
    let sock = loop {
        match UdpSocket::bind(("0.0.0.0", PORT)) {
            Ok(s) => break s,
            Err(e) => {
                warn!(target: TAG, "Could not open UDP port {PORT}: {e}, retrying");
                std::thread::sleep(std::time::Duration::from_secs(5));
            }
        }
    };
    // One socket shared with senders (ESP-IDF sockets cannot be duplicated)
    let _ = SOCK.set(sock);
    let rx = SOCK.get().unwrap();
    info!(target: TAG, "Listening for Wi-Fi devices on UDP port {PORT}");
    let mut buf = [0u8; MAX_DATAGRAM];
    loop {
        match rx.recv_from(&mut buf) {
            Ok((n, from)) => on_datagram(&buf[..n], from),
            Err(e) => {
                warn!(target: TAG, "UDP receive failed: {e}");
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
        }
    }
}

// ---------- Received packets ----------
fn on_datagram(d: &[u8], from: SocketAddr) {
    let now = now_us();
    let mut out: Out = Vec::new();
    let (mut devices, mut pair, mut result) = (false, false, None);
    {
        let mut guard = st();
        let s = &mut *guard;
        let macs: Vec<[u8; 6]> = s.boards.iter().map(|b| b.mac).collect();
        let keys: Vec<[u8; KEY_LEN]> = s.boards.iter().map(|b| b.key).collect();
        match classify(&macs, &keys, &mut s.links, d, now) {
            Incoming::Candidate(h) => {
                if let Some(i) = macs.iter().position(|m| *m == h.dev).filter(|&i| s.live[i].accepted_us != 0 && now - s.live[i].accepted_us < WELCOME_AGAIN_US) {
                    // Just accepted but the board did not get the welcome (or rebooted): give it the key again
                    let b = &mut s.boards[i];
                    b.eps = h.eps.clone();
                    let l = &mut s.links[i];
                    *l = Link { session: Some(h.s), rx: h.n, tx: 0, seen_us: now };
                    let n = l.next_n();
                    s.live[i].addr = Some(from);
                    out.push((from, Msg::Welcome { s: h.s, n, key: Some(b.key) }.to_json(), Some(b.key)));
                    devices = true;
                } else if now < s.pair_until_us {
                    match s.cands.iter().position(|c| c.hello.dev == h.dev) {
                        Some(k) => {
                            let c = &mut s.cands[k];
                            pair = c.hello.eps != h.eps || c.hello.model != h.model;
                            c.hello = h;
                            c.addr = from;
                            c.seen_us = now;
                        }
                        None if s.cands.len() < 8 => {
                            info!(target: TAG, "Board {} ({}) asks to join", mac_str(&h.dev), h.model);
                            s.cands.push(Cand { hello: h, addr: from, seen_us: now });
                            pair = true;
                        }
                        None => {}
                    }
                }
            }
            Incoming::Authentic(i, m) => {
                s.live[i].addr = Some(from);
                let key = s.boards[i].key;
                match m {
                    Msg::Hello(h) => {
                        let b = &mut s.boards[i];
                        if b.eps != h.eps || b.model != h.model || b.fw != h.fw {
                            b.eps = h.eps.clone();
                            b.model = h.model.clone();
                            b.fw = h.fw.clone();
                            s.live[i].states.retain(|x| h.eps.iter().any(|e| e.ep == x.ep));
                            save(&s.boards);
                            devices = true;
                        }
                        info!(target: TAG, "Board {} ({}) connected from {from}", mac_str(&h.dev), h.model);
                        let n = s.links[i].next_n();
                        out.push((from, Msg::Welcome { s: h.s, n, key: None }.to_json(), Some(key)));
                    }
                    Msg::State { s: sess, n: their, st, hw, .. } => {
                        let live = &mut s.live[i];
                        if hw.is_some() && live.hw != hw {
                            live.hw = hw;
                            devices = true;
                        }
                        for x in &st {
                            let Some(kind) = s.boards[i].eps.iter().find(|e| e.ep == x.ep).map(|e| e.kind) else { continue };
                            match live.states.iter_mut().find(|y| y.ep == x.ep) {
                                Some(y) => {
                                    let before = *y;
                                    y.merge(x, kind);
                                    devices |= *y != before;
                                }
                                None => {
                                    let mut y = EpState::new(x.ep);
                                    y.merge(x, kind);
                                    live.states.push(y);
                                    devices = true;
                                }
                            }
                        }
                        let n = s.links[i].next_n();
                        out.push((from, Msg::Ack { s: sess, n, ack: their }.to_json(), Some(key)));
                    }
                    Msg::Result { c, ok, error, .. } => {
                        if let Some(k) = s.cmds.iter().position(|p| p.mac == s.boards[i].mac && p.c == c) {
                            let p = s.cmds.remove(k);
                            result = Some((p.mac, p.ep, ok, error.unwrap_or_default()));
                        }
                    }
                    _ => {}
                }
                if !s.live[i].was_online {
                    s.live[i].was_online = true;
                    devices = true;
                }
            }
            Incoming::NoSession(i) => {
                let l = &mut s.live[i];
                if now - l.rehello_us > 1_000_000 {
                    l.rehello_us = now;
                    out.push((from, Msg::Rehello.to_json(), None));
                }
            }
            Incoming::Dropped(why) => {
                if now - s.drop_log_us > 2_000_000 {
                    s.drop_log_us = now;
                    warn!(target: TAG, "Ignored a packet from {from}: {why}");
                }
            }
        }
    }
    send_all(out);
    if let Some((mac, ep, ok, error)) = result {
        emit_result(&mac, ep, ok, &error);
    }
    if devices {
        emit_devices();
    }
    if pair {
        emit_pair();
    }
}

/// Every 5 s: online changes, end of the pairing window.
fn tick() {
    let now = now_us();
    let (mut devices, mut pair) = (false, false);
    {
        let mut guard = st();
        let s = &mut *guard;
        for (i, l) in s.links.iter().enumerate() {
            let on = l.online(now);
            if on != s.live[i].was_online {
                s.live[i].was_online = on;
                devices = true;
                if on {
                    info!(target: TAG, "Board {} is back online", mac_str(&s.boards[i].mac));
                } else {
                    warn!(target: TAG, "Board {} is offline (silent for 90 s)", mac_str(&s.boards[i].mac));
                }
            }
        }
        let n = s.cands.len();
        let open = now < s.pair_until_us;
        s.cands.retain(|c| open && now - c.seen_us < CAND_KEEP_US);
        pair |= s.cands.len() != n;
        if s.pair_until_us != 0 && !open {
            s.pair_until_us = 0;
            pair = true;
        }
    }
    if devices {
        emit_devices();
    }
    if pair {
        emit_pair();
    }
    sched::after(TICK_MS, tick);
}

// ---------- Commands ----------
pub enum CmdErr {
    NotFound,
    NotSupported,
    Offline,
}

fn board_index(s: &St, ieee: &[u8; 8]) -> Option<usize> {
    let mac = mac_of(ieee)?;
    s.boards.iter().position(|b| b.mac == mac)
}

/// This address is a paired Wi-Fi board.
pub fn is_board(ieee: &[u8; 8]) -> bool {
    board_index(&st(), ieee).is_some()
}

/// Build and queue one transmission of a pending command (first send or resend).
fn send_cmd(s: &mut St, p: &Pending, out: &mut Out) -> bool {
    let Some(i) = s.boards.iter().position(|b| b.mac == p.mac) else { return false };
    let (Some(addr), Some(sess)) = (s.live[i].addr, s.links[i].session) else { return false };
    let n = s.links[i].next_n();
    out.push((addr, Msg::Cmd { s: sess, n, c: p.c, ep: p.ep, cmd: p.cmd }.to_json(), Some(s.boards[i].key)));
    true
}

fn resend(c: u32) {
    let mut out = Vec::new();
    {
        let mut guard = st();
        let s = &mut *guard;
        let Some(k) = s.cmds.iter().position(|p| p.c == c) else { return };
        s.cmds[k].resends += 1;
        let p = s.cmds[k];
        if !send_cmd(s, &p, &mut out) {
            return;
        }
        if p.resends < RESENDS {
            sched::after(RESEND_MS, move || resend(c));
        }
    }
    send_all(out);
}

fn cmd_timeout(c: u32) {
    let p = {
        let mut s = st();
        let Some(k) = s.cmds.iter().position(|p| p.c == c) else { return };
        s.cmds.remove(k)
    };
    warn!(target: TAG, "Board {} endpoint {} did not answer the {} command", mac_str(&p.mac), p.ep, p.cmd.as_str());
    emit_result(&p.mac, p.ep, false, "Device did not respond");
}

/// Switch a relay or set a fan. Returns once sent; the outcome comes as an "onoff_result" event (error after 3 s without answer).
pub fn onoff(ieee: &[u8; 8], ep: u8, cmd: SwitchCmd) -> Result<(), CmdErr> {
    let now = now_us();
    let mut out = Vec::new();
    let c = {
        let mut guard = st();
        let s = &mut *guard;
        let i = board_index(s, ieee).ok_or(CmdErr::NotFound)?;
        // Dust sensors that can measure live take on / off too
        let live = s.live[i].states.iter().any(|x| x.ep == ep && x.measure.is_some());
        let kind = s.boards[i].eps.iter().find(|e| e.ep == ep).map(|e| e.kind);
        if !kind.is_some_and(|k| cmd.fits(k) && (k != EpKind::Dust || live)) {
            return Err(CmdErr::NotSupported);
        }
        if !s.links[i].online(now) || s.live[i].addr.is_none() {
            return Err(CmdErr::Offline);
        }
        s.next_c += 1;
        let p = Pending { mac: s.boards[i].mac, ep, c: s.next_c, cmd, resends: 0 };
        // A new command replaces an older unanswered one for the same relay
        s.cmds.retain(|x| !(x.mac == p.mac && x.ep == ep));
        s.cmds.push(p);
        send_cmd(s, &p, &mut out);
        p.c
    };
    send_all(out);
    info!(target: TAG, "Sent {} to board {} endpoint {ep}", cmd.as_str(), eui64::format(ieee));
    sched::after(RESEND_MS, move || resend(c));
    sched::after(CMD_TIMEOUT_MS, move || cmd_timeout(c));
    Ok(())
}

// ---------- For the web and the API ----------
#[derive(Clone)]
pub struct View {
    pub board: Board,
    pub ieee: [u8; 8],
    pub online: bool,
    pub ip: Option<String>,
    pub seen_us: i64,
    pub states: Vec<EpState>,
    pub hw: Option<Hw>,
}

impl View {
    pub fn state(&self, ep: u8) -> EpState {
        self.states.iter().find(|s| s.ep == ep).copied().unwrap_or(EpState::new(ep))
    }

    pub fn name(&self) -> String {
        let b = &self.board;
        if !b.name.is_empty() {
            b.name.clone()
        } else if !b.model.is_empty() {
            b.model.clone()
        } else {
            "Wi-Fi device".into()
        }
    }
}

pub fn snapshot() -> Vec<View> {
    let now = now_us();
    let s = st();
    s.boards
        .iter()
        .enumerate()
        .map(|(i, b)| View {
            board: b.clone(),
            ieee: ieee_of(&b.mac),
            online: s.links[i].online(now),
            ip: s.live[i].addr.map(|a| a.ip().to_string()),
            seen_us: s.links[i].seen_us,
            states: s.live[i].states.clone(),
            hw: s.live[i].hw.clone(),
        })
        .collect()
}

pub struct CandView {
    pub hello: Hello,
    pub ip: String,
    pub seen_us: i64,
    /// Already paired: accepting replaces its key
    pub paired: bool,
}

/// Seconds left in the pairing window, and the boards asking to join.
pub fn pairing() -> (u32, Vec<CandView>) {
    let now = now_us();
    let s = st();
    let left = if s.pair_until_us > now { ((s.pair_until_us - now + 999_999) / 1_000_000) as u32 } else { 0 };
    let cands = s
        .cands
        .iter()
        .map(|c| CandView {
            hello: c.hello.clone(),
            ip: c.addr.ip().to_string(),
            seen_us: c.seen_us,
            paired: s.boards.iter().any(|b| b.mac == c.hello.dev),
        })
        .collect();
    (left, cands)
}

/// Open (seconds > 0) or close the pairing window.
pub fn set_pairing(seconds: u32) {
    {
        let mut s = st();
        if seconds == 0 {
            s.pair_until_us = 0;
            s.cands.clear();
        } else {
            s.pair_until_us = now_us() + seconds.min(PAIR_WINDOW_S) as i64 * 1_000_000;
        }
    }
    info!(target: TAG, "Pairing window {}", if seconds == 0 { "closed".to_string() } else { format!("open for {seconds} s") });
    emit_pair();
}

pub enum AcceptErr {
    NotFound,
    Full,
}

/// Pair a board from the list: give it a fresh key.
pub fn accept(mac: &[u8; 6]) -> Result<(), AcceptErr> {
    let now = now_us();
    let mut key = [0u8; KEY_LEN];
    crate::auth::random(&mut key);
    let mut out = Vec::new();
    {
        let mut guard = st();
        let s = &mut *guard;
        let k = s.cands.iter().position(|c| c.hello.dev == *mac).ok_or(AcceptErr::NotFound)?;
        let i = match s.boards.iter().position(|b| b.mac == *mac) {
            Some(i) => i,
            None if s.boards.len() >= MAX_BOARDS => return Err(AcceptErr::Full),
            None => {
                s.boards.push(Board {
                    mac: *mac,
                    key,
                    model: String::new(),
                    fw: String::new(),
                    name: String::new(),
                    eps: Vec::new(),
                    hidden: 0,
                    wpos: None,
                });
                s.links.push(Link::default());
                s.live.push(Live::default());
                s.boards.len() - 1
            }
        };
        let c = s.cands.remove(k);
        let b = &mut s.boards[i];
        b.key = key;
        b.model = c.hello.model.clone();
        b.fw = c.hello.fw.clone();
        b.eps = c.hello.eps.clone();
        let l = &mut s.links[i];
        *l = Link { session: Some(c.hello.s), rx: c.hello.n, tx: 0, seen_us: now };
        let n = l.next_n();
        s.live[i] = Live { addr: Some(c.addr), accepted_us: now, was_online: true, ..Default::default() };
        out.push((c.addr, Msg::Welcome { s: c.hello.s, n, key: Some(key) }.to_json(), Some(key)));
        info!(target: TAG, "Paired board {} ({})", mac_str(mac), c.hello.model);
    }
    send_all(out);
    save_now();
    emit_devices();
    emit_pair();
    Ok(())
}

/// Unpair a board: tell it to forget its key, then forget it.
pub fn remove(ieee: &[u8; 8]) -> bool {
    let mut out = Vec::new();
    {
        let mut guard = st();
        let s = &mut *guard;
        let Some(i) = board_index(s, ieee) else { return false };
        if let (Some(addr), Some(sess)) = (s.live[i].addr, s.links[i].session) {
            for _ in 0..3 {
                let n = s.links[i].next_n();
                out.push((addr, Msg::Bye { s: sess, n }.to_json(), Some(s.boards[i].key)));
            }
        }
        let b = s.boards.remove(i);
        s.links.remove(i);
        s.live.remove(i);
        s.cmds.retain(|p| p.mac != b.mac);
        info!(target: TAG, "Removed board {} ({})", mac_str(&b.mac), b.model);
    }
    send_all(out);
    save_now();
    emit_devices();
    true
}

fn edit(ieee: &[u8; 8], f: impl FnOnce(&mut Board)) -> bool {
    {
        let mut s = st();
        let Some(i) = board_index(&s, ieee) else { return false };
        f(&mut s.boards[i]);
    }
    save_now();
    emit_devices();
    true
}

/// Display name ("" = model). None if not a board; Some(false) if the name is too long.
pub fn rename(ieee: &[u8; 8], name: &str) -> Option<bool> {
    if !is_board(ieee) {
        return None;
    }
    if name.len() > NAME_MAX {
        return Some(false);
    }
    Some(edit(ieee, |b| b.name = name.to_string()))
}

pub fn set_hidden(ieee: &[u8; 8], hidden: u16) -> bool {
    edit(ieee, |b| b.hidden = hidden)
}

/// Same order list as the Zigbee devices: each board gets its place, boards not listed none.
pub fn set_widget_order(order: &[[u8; 8]]) {
    {
        let mut s = st();
        for b in s.boards.iter_mut() {
            let ieee = ieee_of(&b.mac);
            b.wpos = order.iter().position(|x| *x == ieee).map(|p| p.min(254) as u8);
        }
    }
    save_now();
}

/// (paired, offline)
pub fn counts() -> (usize, usize) {
    let v = snapshot();
    (v.len(), v.iter().filter(|x| !x.online).count())
}
