//! When the gateway itself invites new devices while pairing is open.
//!
//! A new device joins the router it hears best. The gateway transmits much louder than a battery sensor, so a sensor
//! far away picks the gateway, which then cannot hear it, and never joins. So the routers invite all the time and the
//! gateway only in short turns, for devices that hear nothing else.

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

#[cfg(test)]
mod tests {
    use super::*;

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
