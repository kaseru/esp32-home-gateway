//! When the gateway itself invites new devices while pairing is open.
//!
//! A new device joins the router it hears best. The gateway transmits much louder than a battery sensor, so a sensor
//! far away picks the gateway, which then cannot hear it, and never joins. So the routers invite all the time and the
//! gateway only in short turns, for devices that hear nothing else.

use crate::relay::is_weak;

/// One turn out of this many seconds, at its end: a device reset right after opening meets the routers first
const PERIOD_S: u16 = 60;
const TURN_S: u16 = 20;
/// No router confirmed by then: the gateway is all there is
const WAIT_S: u16 = 8;

/// Should the gateway invite devices `elapsed_s` after opening? `asked` / `open` = routers told to open / that
/// confirmed it.
pub fn gateway_invites(elapsed_s: u16, asked: usize, open: usize) -> bool {
    if open == 0 {
        return asked == 0 || elapsed_s >= WAIT_S;
    }
    elapsed_s % PERIOD_S >= PERIOD_S - TURN_S
}

/// Routers the gateway hears badly open this much later: a device that hears another one too picks that one. Through a
/// weak router the exchange of the keys often breaks off, and the device leaves and starts over.
const WEAK_WAIT_S: u16 = 30;

/// How long after opening to ask each router to open pairing. `routers` = (router, signal in dBm of the last hop its
/// packets arrive over; None = nothing heard yet).
pub fn open_after_s(routers: &[(u16, Option<i8>)]) -> Vec<(u16, u16)> {
    let weak = |r: &Option<i8>| r.is_some_and(is_weak);
    let all_weak = routers.iter().all(|(_, r)| weak(r));
    routers.iter().map(|(a, r)| (*a, if weak(r) && !all_weak { WEAK_WAIT_S } else { 0 })).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weak_routers_open_later() {
        let list = [(1, Some(-79)), (2, Some(-103)), (3, None), (4, Some(-92))];
        assert_eq!(open_after_s(&list), [(1, 0), (2, 30), (3, 0), (4, 0)]);
        // Nobody else to take the device
        assert_eq!(open_after_s(&[(2, Some(-103))]), [(2, 0)]);
        assert!(open_after_s(&[]).is_empty());
    }

    #[test]
    fn routers_first_then_turns() {
        let turns: Vec<u16> = (0..180).filter(|&s| gateway_invites(s, 9, 5)).collect();
        assert_eq!(turns, (40..60).chain(100..120).chain(160..180).collect::<Vec<u16>>());
    }

    #[test]
    fn alone_it_always_invites() {
        assert!((0..180).all(|s| gateway_invites(s, 0, 0)));
        assert!(!gateway_invites(7, 3, 0) && (8..180).all(|s| gateway_invites(s, 3, 0)));
    }
}
