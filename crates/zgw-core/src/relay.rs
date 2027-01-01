//! Which router should carry the gateway's packets to a device it cannot reach well directly.
//!
//! The Zigbee library sends straight to any router that says it hears the gateway, however weak the way back is, and
//! never looks at its routing table for it. The gateway transmits much louder than a plug or a shutter module, so a
//! module one floor away "hears" it, yet the packets sent straight to it mostly fail. Its neighbors reach it fine: the
//! routing tables read by the map scan say which ones.

/// Weaker than this (dBm) = do not send straight to the device if another router can carry the packet
pub const WEAK_RSSI: i8 = -95;

/// One active route of a router: packets for `dst` go to `next_hop`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Route {
    pub router: u16,
    pub dst: u16,
    pub next_hop: u16,
}

/// The gateway's direct link is too weak to use. 127 (or any positive value) = nothing heard lately.
pub fn is_weak(rssi: i8) -> bool {
    rssi >= 0 || rssi < WEAK_RSSI
}

/// Routers the gateway can hand a packet for `dst` to, best first: those next to the device, then those whose route is
/// known to arrive; the strongest link to the gateway wins within each group. `near` = (router, RSSI at the gateway).
pub fn candidates(dst: u16, routes: &[Route], near: &[(u16, i8)]) -> Vec<u16> {
    let mut out: Vec<(usize, i8, u16)> = near
        .iter()
        .filter(|&&(r, rssi)| r != dst && !is_weak(rssi))
        .filter_map(|&(r, rssi)| Some((hops(r, dst, routes)?, rssi, r)))
        .collect();
    out.sort_by_key(|&(h, rssi, _)| (h, -(rssi as i16)));
    out.into_iter().map(|(_, _, r)| r).collect()
}

/// Hops from `from` to `dst` following the routes; None if the path loops, passes the gateway or is not known.
fn hops(from: u16, dst: u16, routes: &[Route]) -> Option<usize> {
    let mut at = from;
    for n in 1..=8 {
        at = routes.iter().find(|r| r.router == at && r.dst == dst)?.next_hop;
        if at == dst {
            return Some(n);
        }
        if at == 0x0000 || at == from {
            return None;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn r(router: u16, dst: u16, next_hop: u16) -> Route {
        Route { router, dst, next_hop }
    }

    #[test]
    fn neighbor_of_the_device_comes_first() {
        let routes = [r(1, 9, 2), r(2, 9, 9), r(3, 9, 9), r(4, 9, 9)];
        assert_eq!(candidates(9, &routes, &[(1, -60), (2, -90), (3, -80)]), [3, 2, 1]);
    }

    #[test]
    fn skips_weak_looping_and_unknown_paths() {
        let routes = [r(1, 9, 9), r(2, 9, 0), r(3, 9, 4), r(4, 9, 3), r(5, 9, 6)];
        assert!(candidates(9, &routes, &[(1, -99), (2, -50), (3, -50), (5, -50), (7, -50)]).is_empty());
        assert!(candidates(9, &[r(1, 9, 9)], &[(1, 127), (9, -50)]).is_empty());
    }

    #[test]
    fn weak_limit() {
        assert!(!is_weak(-95) && is_weak(-96) && is_weak(127) && !is_weak(-40));
    }
}
