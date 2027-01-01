//! Which router should carry the gateway's packets to a device it cannot reach well directly.
//!
//! The Zigbee library sends straight to any router that says it hears the gateway, however weak the way back is, and
//! never looks at its routing table for it. The gateway transmits much louder than a plug or a shutter module, so a
//! module one floor away "hears" it, yet the packets sent straight to it mostly fail. Its neighbors reach it fine: the
//! routing tables read by the map scan say which ones.

/// Weaker than this (dBm) = do not send straight to the device if another router can carry the packet
pub const WEAK_RSSI: i8 = -95;
/// A weak link must get this good before it is used again, so a signal around the limit does not flip the path
const GOOD_RSSI: i8 = -90;
/// A link this good is tried again at the next map scan even if packets were lost on it
const STRONG_RSSI: i8 = -80;
/// Losses in a row before a good direct link is given up (others may be using this router as their relay)
const DIRECT_LOSSES: u8 = 2;
/// Relays remembered per router
const MAX_RELAYS: usize = 4;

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

/// More routers for the end of that list: they and `dst` hear each other well, though no routing table says they carry
/// its packets. Strongest first. `links` as in `better_parent`.
pub fn spare_relays(dst: u16, links: &[(u16, u16, u8)], near: &[(u16, i8)]) -> Vec<u16> {
    /// LQI of a link with some reserve, in both directions
    const GOOD_LQI: u8 = 40;
    let lqi = |from: u16, to: u16| links.iter().find(|l| l.0 == from && l.1 == to).map_or(0, |l| l.2);
    let mut out: Vec<(u8, u16)> = near
        .iter()
        .filter(|&&(r, rssi)| r != dst && !is_weak(rssi))
        .map(|&(r, _)| (lqi(r, dst).min(lqi(dst, r)), r))
        .filter(|l| l.0 >= GOOD_LQI)
        .collect();
    out.sort_by_key(|l| std::cmp::Reverse(l.0));
    out.into_iter().map(|l| l.1).collect()
}

/// Loses so many packets that its path needs another look: at least 3, and one in five.
pub fn is_lossy(ok: u32, lost: u32) -> bool {
    lost >= 3 && lost * 5 >= ok + lost
}

/// The router that should hand packets to `dst`, when it does not hear the one that does so now (the last one on the way
/// through `relay`). `links` = (router, neighbor it hears, LQI) from the neighbor tables, `routers` = all of them.
/// None = `dst` did not send its table; Some(None) = no change needed, or nobody better.
pub fn better_parent(dst: u16, relay: Option<u16>, routes: &[Route], links: &[(u16, u16, u8)], routers: &[u16]) -> Option<Option<u16>> {
    let heard: Vec<(u16, u8)> = links.iter().filter(|l| l.0 == dst).map(|l| (l.1, l.2)).collect();
    if heard.is_empty() {
        return None;
    }
    let mut last = relay;
    for _ in 0..8 {
        match last.and_then(|at| routes.iter().find(|r| r.router == at && r.dst == dst)).map(|r| r.next_hop) {
            Some(next) if next != dst => last = Some(next),
            _ => break,
        }
    }
    if last.is_some_and(|l| heard.iter().any(|h| h.0 == l && h.1 > 0)) {
        return Some(None);
    }
    let both_ways = |p: u16| links.iter().any(|l| l.0 == p && l.1 == dst);
    let best = heard.iter().filter(|h| h.1 > 0 && routers.contains(&h.0) && both_ways(h.0)).max_by_key(|h| h.1);
    Some(best.map(|h| h.0))
}

/// The source route part of a packet header that leaves the gateway through `relays` (first to last): count, index,
/// then the relays, the one next to the device first. The index starts at the count; sending moves it to the first relay.
pub fn source_route(relays: &[u16]) -> Vec<u8> {
    let n = relays.len() as u8;
    [n, n].into_iter().chain(relays.iter().rev().flat_map(|r| r.to_le_bytes())).collect()
}

/// How packets for a router leave the gateway.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Via {
    Direct,
    Relay(u16),
    /// The whole way is written into the packet: the way to this router, then from it straight to the device
    Through(u16),
    /// Not straight to it, and no relay given: the Zigbee library looks for a path itself
    Discover,
}

/// The way to one router: starts with the best guess, moves on to the next way whenever a packet is lost.
#[derive(Clone, Debug)]
pub struct Path {
    pub dst: u16,
    pub relays: Vec<u16>,
    /// The router next to it (see `better_parent`), better than what the relays know
    pub through: Option<u16>,
    pub weak: bool,
    /// Counts the switches: a loss of a packet sent before the last switch says nothing about the way in use now
    pub gen: u16,
    pos: usize,
    /// A packet arrived on the way in use
    works: bool,
    /// Losses in a row on the way in use
    losses: u8,
    /// The gateway hears it directly
    heard: bool,
    /// The way in turn is a relay out of reach, another one stands in for it
    skipped: bool,
}

impl Path {
    pub fn new(dst: u16) -> Self {
        Path { dst, relays: Vec::new(), through: None, weak: false, gen: 0, pos: 0, works: false, losses: 0, heard: false, skipped: false }
    }

    /// All ways to try, best first.
    fn ways(&self) -> Vec<Via> {
        let relays = self.relays.iter().map(|&r| Via::Relay(r));
        if self.weak {
            self.through.map(Via::Through).into_iter().chain(relays).chain([Via::Discover, Via::Direct]).collect()
        } else {
            std::iter::once(Via::Direct).chain(relays).collect()
        }
    }

    fn start_over(&mut self) {
        self.start_way(0);
    }

    fn start_way(&mut self, pos: usize) {
        self.pos = pos;
        self.works = false;
        self.losses = 0;
        self.gen = self.gen.wrapping_add(1);
    }

    /// The way to use now. `near` = the routers in the gateway's neighbor table with their RSSI.
    pub fn via(&mut self, near: &[(u16, i8)]) -> Via {
        let rssi = near.iter().find(|n| n.0 == self.dst).map_or(127, |n| n.1);
        // Not heard (right after a restart nobody is): keep what was known. Closing the way to a router for that alone
        // would also cut off those behind it.
        let was_heard = std::mem::replace(&mut self.heard, rssi < 0);
        let weak = if self.heard { is_weak(rssi) || (self.weak && was_heard && rssi < GOOD_RSSI) } else { self.weak };
        if weak != self.weak {
            self.weak = weak;
            self.start_over();
        }
        // A relay the gateway does not hear cannot be used (right after a restart: not yet). Until it is back, the
        // other ways stand in, and losses on them move on to the next stand-in without giving up the relay.
        let ways = self.ways();
        let hears = |r: &u16| near.iter().any(|n| n.0 == *r);
        let relay_heard = self.relays.iter().any(hears);
        let usable = |v: &Via| match v {
            Via::Relay(r) => hears(r),
            Via::Through(p) => hears(p) || relay_heard,
            _ => true,
        };
        let skipped = !ways.get(self.pos).is_some_and(usable);
        if self.skipped && !skipped {
            self.start_way(self.pos);
        }
        self.skipped = skipped;
        if !skipped {
            return ways[self.pos];
        }
        let rest: Vec<Via> = ways.iter().cycle().skip(self.pos).take(ways.len()).copied().filter(usable).collect();
        rest.get(self.losses as usize % rest.len().max(1)).copied().unwrap_or(Via::Discover)
    }

    /// Outcome of a packet sent when the switch count was `gen`. True = switched to the next way.
    pub fn sent(&mut self, ok: bool, gen: u16) -> bool {
        if gen != self.gen {
            return false;
        }
        if ok {
            self.works = true;
            self.losses = 0;
            return false;
        }
        if !self.heard && !self.weak {
            // Never heard, and now a packet lost: no direct link to speak of
            self.weak = true;
            self.start_over();
            return true;
        }
        self.losses = self.losses.wrapping_add(1);
        if self.skipped {
            self.works = false;
            self.gen = self.gen.wrapping_add(1);
            return true;
        }
        let ways = self.ways().len();
        if !self.weak && (ways == 1 || self.pos == 0 && self.losses < DIRECT_LOSSES) {
            self.losses = self.losses.min(DIRECT_LOSSES);
            return false;
        }
        // The other ways are known to be worse
        if self.weak && self.through.is_some() && self.pos == 0 && self.losses < DIRECT_LOSSES {
            return false;
        }
        let next = (self.pos + 1) % ways;
        self.start_way(next);
        true
    }

    /// The router next to it, from a map scan. Call before `set_relays`.
    pub fn set_through(&mut self, router: Option<u16>) {
        if router != self.through {
            self.through = router;
            self.start_over();
        }
    }

    /// Relays found by a map scan, best first. Earlier ones stay behind them: a router that did not answer this scan
    /// may still be a good relay. A way that works stays in use, except a weak direct link: relays get another chance.
    pub fn set_relays(&mut self, found: Vec<u16>, rssi: i8) {
        let now = self.ways().get(self.pos).copied();
        let mut relays = found;
        if let Some(Via::Relay(r)) = now.filter(|_| self.works) {
            relays.insert(0, r);
        }
        relays.extend(&self.relays);
        self.relays.clear();
        for r in relays {
            if self.relays.len() < MAX_RELAYS && !self.relays.contains(&r) {
                self.relays.push(r);
            }
        }
        let strong = !is_weak(rssi) && rssi >= STRONG_RSSI;
        let worse = self.weak && (now == Some(Via::Direct) || self.through.is_some() && self.pos != 0);
        let keep = self.works && !strong && !worse;
        match self.ways().iter().position(|w| Some(*w) == now).filter(|_| keep) {
            Some(p) => self.pos = p,
            None if self.pos != 0 => self.start_over(),
            None => {}
        }
    }
}

/// Top bit of the count byte in flash: the direct link is weak
const WEAK_BIT: u8 = 0x80;
/// Next bit: the router next to it comes first in the list
const THROUGH_BIT: u8 = 0x40;

/// Relays of all routers, for flash: dst, count + the bits above, relays (little-endian u16s, the count one byte).
pub fn encode(paths: &[Path]) -> Vec<u8> {
    let mut out = Vec::new();
    for p in paths.iter().filter(|p| !p.relays.is_empty() || p.through.is_some()) {
        out.extend(p.dst.to_le_bytes());
        let list: Vec<u16> = p.through.iter().chain(&p.relays).copied().collect();
        let bits = if p.weak { WEAK_BIT } else { 0 } | if p.through.is_some() { THROUGH_BIT } else { 0 };
        out.push(list.len() as u8 | bits);
        list.iter().for_each(|r| out.extend(r.to_le_bytes()));
    }
    out
}

/// None = damaged data.
pub fn decode(mut b: &[u8]) -> Option<Vec<Path>> {
    let mut out = Vec::new();
    while !b.is_empty() {
        let (dst, flags) = (u16::from_le_bytes([b[0], *b.get(1)?]), *b.get(2)?);
        let n = (flags & !(WEAK_BIT | THROUGH_BIT)) as usize;
        let list = b.get(3..3 + 2 * n)?;
        let mut p = Path::new(dst);
        p.weak = flags & WEAK_BIT != 0;
        let mut list = list.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]]));
        p.through = if flags & THROUGH_BIT != 0 { list.next() } else { None };
        p.relays = list.take(MAX_RELAYS).collect();
        out.push(p);
        b = &b[3 + 2 * n..];
    }
    Some(out)
}

/// Worth no flash write: the same relays per router, whatever their order (it follows the signal). Only for a weak router
/// the first one matters, as it is the one in use.
pub fn same_relays(a: &[Path], b: &[Path]) -> bool {
    let key = |l: &[Path]| {
        let mut k: Vec<(u16, Option<u16>, Option<u16>, Vec<u16>)> = l
            .iter()
            .filter(|p| !p.relays.is_empty() || p.through.is_some())
            .map(|p| (p.dst, p.through, p.relays.first().copied().filter(|_| p.weak), p.relays.clone()))
            .collect();
        k.iter_mut().for_each(|e| e.3.sort());
        k.sort();
        k
    };
    key(a) == key(b)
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

    const NEAR: &[(u16, i8)] = &[(1, -60), (2, -80), (9, -99)];

    fn weak_path() -> Path {
        let mut p = Path::new(9);
        p.set_relays(vec![1, 2], -99);
        p
    }

    #[test]
    fn weak_link_tries_every_way_in_turn() {
        let mut p = weak_path();
        for want in [Via::Relay(1), Via::Relay(2), Via::Discover, Via::Direct, Via::Relay(1)] {
            assert_eq!(p.via(NEAR), want);
            assert!(p.sent(false, p.gen));
        }
    }

    #[test]
    fn weak_link_without_relays_is_left_to_the_library() {
        assert_eq!(Path::new(9).via(NEAR), Via::Discover);
    }

    #[test]
    fn not_heard_keeps_what_was_known() {
        // After a restart: a good router is not closed off, a weak one goes through its saved relay at once
        assert_eq!(Path::new(2).via(&[]), Via::Direct);
        assert_eq!(Path::new(2).via(&[(2, 127)]), Via::Direct);
        // ...until a packet to it is lost, or it is heard well after all
        let mut p = Path::new(2);
        p.set_relays(vec![1], 127);
        p.via(&[(1, -60)]);
        assert!(p.sent(false, p.gen));
        assert_eq!(p.via(&[(1, -60)]), Via::Relay(1));
        assert_eq!(p.via(&[(1, -60), (2, -93)]), Via::Direct);
        let mut p = weak_path();
        p.via(NEAR);
        let mut back = decode(&encode(&[p])).unwrap().remove(0);
        assert_eq!(back.via(&[(1, 127)]), Via::Relay(1));
    }

    #[test]
    fn good_link_is_direct_until_a_loss() {
        let mut p = Path::new(2);
        p.set_relays(vec![1], -85);
        let near = [(1, -60), (2, -85)];
        assert_eq!(p.via(&near), Via::Direct);
        p.sent(false, p.gen);
        p.sent(true, p.gen);
        p.sent(false, p.gen);
        assert_eq!(p.via(&near), Via::Direct); // two losses, but not in a row
        p.sent(false, p.gen);
        assert_eq!(p.via(&near), Via::Relay(1));
        // The relay works: a scan keeps it, unless the direct link is strong
        p.sent(true, p.gen);
        p.set_relays(vec![3, 1], -85);
        assert_eq!(p.via(&near), Via::Relay(1));
        p.set_relays(vec![1], -60);
        assert_eq!(p.via(&[(1, -60), (2, -60)]), Via::Direct);
    }

    #[test]
    fn packets_lost_together_switch_once() {
        let mut p = weak_path();
        p.via(NEAR);
        let gen = p.gen;
        assert!(p.sent(false, gen));
        assert!(!p.sent(false, gen));
        assert_eq!(p.via(NEAR), Via::Relay(2));
    }

    #[test]
    fn signal_around_the_limit_does_not_flip() {
        let mut p = weak_path();
        assert_eq!(p.via(NEAR), Via::Relay(1));
        assert_eq!(p.via(&[(1, -60), (9, -93)]), Via::Relay(1));
        assert_eq!(p.via(&[(1, -60), (9, -88)]), Via::Direct);
        assert_eq!(p.via(&[(1, -60), (9, -93)]), Via::Direct);
    }

    #[test]
    fn relay_out_of_reach_is_skipped() {
        assert_eq!(weak_path().via(&[(2, -80), (9, -99)]), Via::Relay(2));
        assert_eq!(weak_path().via(&[(9, -99)]), Via::Discover);
        // Right after a restart the relay is not heard yet; losses until then do not count against it
        let mut p = weak_path();
        p.relays = vec![1];
        p.weak = true;
        for want in [Via::Discover, Via::Direct, Via::Discover] {
            assert_eq!(p.via(&[]), want);
            p.sent(false, p.gen);
        }
        let gen = p.gen;
        assert_eq!(p.via(NEAR), Via::Relay(1));
        assert!(!p.sent(false, gen));
        assert_eq!(p.via(NEAR), Via::Relay(1));
    }

    #[test]
    fn weak_direct_link_is_not_kept_by_a_scan() {
        let mut p = weak_path();
        while p.via(NEAR) != Via::Direct {
            p.sent(false, p.gen);
        }
        p.sent(true, p.gen);
        p.set_relays(vec![1, 2], -99);
        assert_eq!(p.via(NEAR), Via::Relay(1));
    }

    #[test]
    fn good_link_without_relays_stays_direct() {
        let mut p = Path::new(2);
        for _ in 0..300 {
            assert_eq!(p.via(NEAR), Via::Direct);
            assert!(!p.sent(false, p.gen));
        }
    }

    #[test]
    fn incomplete_scan_keeps_the_earlier_relays() {
        let mut p = weak_path();
        p.set_relays(vec![], -99);
        assert_eq!(p.via(NEAR), Via::Relay(1));
        // 1 loses packets, 2 works, then a scan in which 2 did not answer finds only 1
        p.sent(false, p.gen);
        p.sent(true, p.gen);
        p.set_relays(vec![1], -99);
        assert_eq!((p.via(NEAR), &p.relays[..]), (Via::Relay(2), &[2, 1][..]));
    }

    #[test]
    fn source_route_lists_the_relay_next_to_the_device_first() {
        assert_eq!(source_route(&[0x24ae, 0xa3c8]), [2, 2, 0xc8, 0xa3, 0xae, 0x24]);
        assert_eq!(source_route(&[0x24ae]), [1, 1, 0xae, 0x24]);
    }

    #[test]
    fn a_router_that_does_not_hear_its_relay_gets_a_better_parent() {
        // 9 hears 5 and the gateway; relay 1 sends straight to it although 9 does not hear 1
        let links = [(9, 5, 94), (9, 0, 104), (5, 9, 0), (1, 9, 21), (1, 5, 128), (5, 1, 79)];
        let all = [1, 5, 9];
        assert_eq!(better_parent(9, Some(1), &[r(1, 9, 9)], &links, &all), Some(Some(5)));
        // The relay hands it to 5 already, or 9 hears the relay: fine as it is
        assert_eq!(better_parent(9, Some(1), &[r(1, 9, 5), r(5, 9, 9)], &links, &all), Some(None));
        assert_eq!(better_parent(5, Some(1), &[r(1, 5, 5)], &links, &all), Some(None));
        // 5 does not hear it back, or 9 did not answer the scan
        assert_eq!(better_parent(9, Some(1), &[], &links[..2], &all), Some(None));
        assert_eq!(better_parent(9, Some(1), &[], &links[2..], &all), None);
    }

    #[test]
    fn spare_relays_need_a_good_link_both_ways() {
        let links = [(5, 1, 79), (1, 5, 128), (5, 2, 44), (2, 5, 47), (5, 3, 90), (3, 5, 0), (5, 4, 90), (4, 5, 90)];
        assert_eq!(spare_relays(5, &links, &[(2, -79), (1, -84), (3, -60), (4, -99), (5, -99)]), [1, 2]);
    }

    #[test]
    fn lossy_needs_a_few_losses() {
        assert!(is_lossy(26, 14) && is_lossy(0, 3) && !is_lossy(31, 1) && !is_lossy(0, 2) && !is_lossy(40, 3));
    }

    #[test]
    fn better_parent_goes_first_and_comes_back() {
        let mut p = weak_path();
        p.sent(true, p.gen);
        p.set_through(Some(5));
        p.set_relays(vec![1, 2], -99);
        assert_eq!(p.via(NEAR), Via::Through(5));
        // One loss is no reason for a worse way, two are
        assert!(!p.sent(false, p.gen));
        assert!(p.sent(false, p.gen));
        assert_eq!(p.via(NEAR), Via::Relay(1));
        // The next scan tries it again, even if the other way works
        p.sent(true, p.gen);
        p.set_through(Some(5));
        p.set_relays(vec![1, 2], -99);
        assert_eq!(p.via(NEAR), Via::Through(5));
        let back = decode(&encode(&[p.clone()])).unwrap();
        assert_eq!((back[0].through, &back[0].relays[..]), (Some(5), &[1, 2][..]));
        assert!(same_relays(&back, &[p]) && !same_relays(&back, &[weak_path()]));
    }

    #[test]
    fn flash_round_trip() {
        let paths = [weak_path(), Path::new(5)];
        let b = encode(&paths);
        let back = decode(&b).unwrap();
        assert_eq!((back.len(), back[0].dst, &back[0].relays[..]), (1, 9, &[1, 2][..]));
        assert!(same_relays(&paths, &back) && !same_relays(&paths, &[]));
        let mut other = back.clone();
        other[0].relays.reverse();
        assert!(same_relays(&back, &other));
        (other[0].weak, other[0].gen) = (true, 1);
        assert!(!same_relays(&back, &other));
        assert!(decode(&b[..b.len() - 1]).is_none() && decode(&b[..1]).is_none() && decode(&[]).unwrap().is_empty());
    }
}
