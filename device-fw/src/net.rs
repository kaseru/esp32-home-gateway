//! Link with the gateway over UDP (docs/WIFI_DEVICE_PROTOCOL.md).
//!
//! - Not connected: hello every 2 s, to the gateway's last address or by broadcast.
//! - Connected: state on every local change (sent again up to 3 times, 300 ms apart, until acknowledged) and of every
//!   endpoint, with the hardware status, every 30 s; commands are carried out once and answered with a result then a state.
//! - Three messages in a row without an answer: the gateway is gone, start a new session with a hello.

use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::time::Duration;

use log::{info, warn};
use zgw_core::devcfg::Cfg;
use zgw_core::wdev::*;

use crate::hw::Sensor;
use crate::io::Ios;
use crate::now_ms;
use crate::store::Store;

const TAG: &str = "NET";
const LOST_AFTER: u32 = 3;
/// Save relay states at most this often
const PERSIST_MS: u64 = 3_000;

struct Pending {
    n: u32,
    data: String,
    left: u8,
    at: u64,
}

pub struct Net {
    sock: UdpSocket,
    link: BoardLink,
    hw: Sensor,
    model: String,
    eps: Vec<EpInfo>,
    fixed: Option<SocketAddr>,
    gw: Option<SocketAddr>,
    connected: bool,
    pending: Option<Pending>,
    /// Endpoints changed while a state was in flight
    queued: Vec<u8>,
    unanswered: u32,
    last_c: u32,
    next_hello: u64,
    next_beat: u64,
    next_persist: u64,
}

fn session() -> u32 {
    unsafe { esp_idf_svc::sys::esp_random() }
}

impl Net {
    pub fn new(cfg: &Cfg, eps: Vec<EpInfo>, st: &Store) -> Self {
        let sock = UdpSocket::bind("0.0.0.0:0").expect("UDP socket");
        sock.set_broadcast(true).expect("broadcast");
        sock.set_read_timeout(Some(Duration::from_millis(20))).expect("timeout");
        let key = st.key();
        info!(target: TAG, "{}", if key.is_some() { "Paired with a gateway" } else { "Not paired yet: press “Add Wi-Fi device” on the gateway web" });
        let fixed = cfg.gateway.map(|ip| SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::from(ip), PORT)));
        Self {
            sock,
            link: BoardLink::new(crate::sta_mac(), key, session()),
            hw: Sensor::new(),
            model: cfg.model.clone().unwrap_or_else(|| format!("{}-DEV", crate::chip())),
            eps,
            fixed,
            gw: fixed,
            connected: false,
            pending: None,
            queued: Vec::new(),
            unanswered: 0,
            last_c: 0,
            next_hello: 0,
            next_beat: 0,
            next_persist: 0,
        }
    }

    fn dest(&self) -> SocketAddr {
        self.gw.unwrap_or(SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::BROADCAST, PORT)))
    }

    fn send(&self, d: &str) {
        if let Err(e) = self.sock.send_to(d.as_bytes(), self.dest()) {
            warn!(target: TAG, "Send failed: {e}");
        }
    }

    /// A local change (button, input): report it.
    pub fn changed(&mut self, ep: u8) {
        if !self.queued.contains(&ep) {
            self.queued.push(ep);
        }
    }

    /// Sensors were found or removed: tell the gateway with a new hello.
    pub fn set_eps(&mut self, eps: Vec<EpInfo>) {
        self.eps = eps;
        self.queued.clear();
        self.lost("Sensors changed");
    }

    fn lost(&mut self, why: &str) {
        warn!(target: TAG, "{why}: saying hello again");
        self.connected = false;
        self.pending = None;
        self.unanswered = 0;
        self.link.start(session());
        self.next_hello = 0;
    }

    fn send_state(&mut self, ios: &Ios, eps: &[u8], hw: Option<Hw>, now: u64) {
        let st: Vec<EpState> = eps.iter().filter_map(|&e| ios.state(e)).collect();
        if st.is_empty() && hw.is_none() {
            return;
        }
        let (n, data) = self.link.state(&st, hw);
        self.send(&data);
        self.pending = Some(Pending { n, data, left: RESENDS, at: now + RESEND_MS });
    }

    /// One round of the main loop: receive (waits up to 20 ms), resend, hello, heartbeat.
    pub fn step(&mut self, now: u64, ios: &mut Ios, st: &Store) {
        let mut buf = [0u8; MAX_DATAGRAM];
        if let Ok((len, from)) = self.sock.recv_from(&mut buf) {
            let had_key = self.link.key;
            if let Some(m) = self.link.receive(&buf[..len]) {
                self.on_msg(m, from, ios, st, had_key);
            }
        }
        let now = now.max(now_ms());
        if !self.connected {
            if now >= self.next_hello {
                if self.link.hellos >= LOST_AFTER && self.fixed.is_none() {
                    self.gw = None; // the gateway may have a new address: back to broadcast
                }
                let d = self.link.hello(&self.model, crate::FW_VERSION, &self.eps);
                self.send(&d);
                self.next_hello = now + HELLO_MS;
            }
            return;
        }
        if let Some(p) = &mut self.pending {
            if now >= p.at {
                if p.left > 0 {
                    p.left -= 1;
                    p.at = now + RESEND_MS;
                    let d = p.data.clone();
                    self.send(&d);
                } else {
                    self.pending = None;
                    self.unanswered += 1;
                    if self.unanswered >= LOST_AFTER {
                        self.lost("The gateway stopped answering");
                        return;
                    }
                }
            }
        }
        if self.pending.is_none() {
            if now >= self.next_beat {
                self.next_beat = now + HEARTBEAT_MS;
                self.queued.clear();
                let all: Vec<u8> = self.eps.iter().map(|e| e.ep).collect();
                let hw = self.hw.read();
                self.send_state(ios, &all, Some(hw), now);
            } else if !self.queued.is_empty() {
                let eps = std::mem::take(&mut self.queued);
                self.send_state(ios, &eps, None, now);
            }
        }
        if now >= self.next_persist {
            self.next_persist = now + PERSIST_MS;
            ios.persist(st);
        }
    }

    fn on_msg(&mut self, m: Msg, from: SocketAddr, ios: &mut Ios, st: &Store, had_key: Option<[u8; KEY_LEN]>) {
        if m == Msg::Rehello {
            if self.connected {
                self.lost("The gateway has no session with us");
            }
            return;
        }
        // Authentic: answer to where the gateway is
        if self.fixed.is_none() {
            self.gw = Some(from);
        }
        self.unanswered = 0;
        match m {
            Msg::Welcome { key, .. } => {
                if key.is_some() && self.link.key != had_key {
                    st.set_key(self.link.key.as_ref());
                    info!(target: TAG, "Paired with the gateway at {from}");
                } else {
                    info!(target: TAG, "Connected to the gateway at {from}");
                }
                self.connected = true;
                self.pending = None;
                self.next_beat = 0; // send every endpoint now
            }
            Msg::Ack { ack, .. } => {
                if self.pending.as_ref().is_some_and(|p| p.n == ack) {
                    self.pending = None;
                }
            }
            Msg::Cmd { c, ep, cmd, .. } => {
                let kind = self.eps.iter().find(|e| e.ep == ep).map(|e| e.kind);
                let fan = kind == Some(EpKind::Fan);
                let dust = kind == Some(EpKind::Dust);
                let mut ok = kind.is_some_and(|k| cmd.fits(k))
                    && match kind {
                        Some(EpKind::Dust) => ios.state(ep).is_some_and(|s| s.measure.is_some()),
                        Some(EpKind::Switch) => ios.relay(ep).is_some(),
                        _ => true, // a fan or an infrared sender
                    };
                if let (true, SwitchCmd::Ir(key)) = (ok && c > self.last_c, cmd) {
                    self.last_c = c;
                    ok = ios.ir(ep, key);
                } else if ok && matches!(cmd, SwitchCmd::Ir(_)) {
                    // A copy of a command already carried out: only answer again
                } else if ok && c > self.last_c && fan {
                    self.last_c = c;
                    ios.fan(ep, cmd);
                    info!(target: TAG, "Fan on {ep}: {} (from the gateway)", cmd.as_str());
                } else if ok && c > self.last_c && dust {
                    self.last_c = c;
                    ios.measure(ep, cmd);
                    info!(target: TAG, "Live measuring on {ep}: {} (from the gateway)", cmd.as_str());
                } else if ok && c > self.last_c {
                    self.last_c = c;
                    let on = cmd.apply(ios.relay(ep).unwrap_or(false));
                    ios.set_relay(ep, on);
                    info!(target: TAG, "Relay {ep} {} (from the gateway)", if on { "on" } else { "off" });
                }
                let d = self.link.result(c, ok, (!ok).then_some(if kind == Some(EpKind::Ir) { "The infrared signal could not be sent" } else { "This endpoint takes no commands" }));
                self.send(&d);
                if ok {
                    self.changed(ep);
                }
            }
            Msg::Bye { .. } => {
                info!(target: TAG, "Removed from the gateway: forgetting the key");
                self.link.key = None;
                st.set_key(None);
                self.lost("Unpaired");
            }
            _ => {}
        }
    }
}
