//! Candidate paint orders for one connected group of overlapping intervals.
use super::{Card, Cluster};
use std::collections::HashSet;
pub(super) fn ranks(order: &[usize]) -> Vec<usize> {
    let mut rank = vec![0; order.len()];
    for (r, &i) in order.iter().enumerate() {
        rank[i] = r;
    }
    rank
}
fn permutations(n: usize, prefix: &mut Vec<usize>, add: &mut impl FnMut(Vec<usize>)) {
    if prefix.len() == n {
        add(prefix.clone());
        return;
    }
    for i in 0..n {
        if !prefix.contains(&i) {
            prefix.push(i);
            permutations(n, prefix, add);
            prefix.pop();
        }
    }
}

pub(super) fn cliques(cards: &[Card]) -> Vec<Vec<usize>> {
    let mut groups = vec![];
    let mut active = Vec::<usize>::new();
    for (i, c) in cards.iter().enumerate() {
        if active.iter().any(|&j| cards[j].bottom <= c.top) {
            if active.len() > 1 {
                groups.push(active.clone());
            }
            active.retain(|&j| cards[j].bottom > c.top);
        }
        active.push(i);
    }
    if active.len() > 1 {
        groups.push(active);
    }
    groups
}
impl Cluster<'_> {
    pub fn orders(&self) -> Vec<Vec<usize>> {
        let cards = self.cards;
        let n = cards.len();
        let ids: Vec<_> = (0..n).collect();
        let initial = cards
            .iter()
            .take_while(|c| c.top.to_bits() == cards[0].top.to_bits())
            .count();
        let clipped = cards[..initial].iter().any(|c| c.clip > 0.35);
        let mut seen = HashSet::new();
        let mut orders = vec![];
        let mut add = |mut order: Vec<usize>| {
            if orders.len() >= 28 {
                return;
            }
            // Keep longest first when the cluster opens with simultaneous starts.
            for (i, v) in order.iter_mut().filter(|v| **v < initial).enumerate() {
                *v = i;
            }
            let rank = ranks(&order);
            if !ids.iter().any(|&i| {
                (i < initial || clipped && cards[i].bottom > cards[initial - 1].bottom)
                    && self.neighbors[i].iter().all(|&j| rank[j] >= rank[i])
            }) {
                return;
            }
            let mut signature = vec![];
            for (i, adj) in self.neighbors.iter().enumerate() {
                for &j in adj {
                    if j > i {
                        signature.push(rank[i] < rank[j]);
                    }
                }
            }
            if seen.insert(signature) {
                orders.push(order);
            }
        };
        let mut ends = vec![];
        let mut lanes = vec![];
        for c in cards {
            let lane = ends.iter().position(|&e| e <= c.top).unwrap_or(ends.len());
            if lane == ends.len() {
                ends.push(c.bottom)
            } else {
                ends[lane] = c.bottom
            }
            lanes.push(lane);
        }
        for offset in 0..ends.len().min(if n <= 4 { 1 } else { 4 }) {
            let mut by_lane = ids.clone();
            by_lane.sort_by_key(|&i| (lanes[i] + offset) % ends.len());
            add(by_lane);
            if offset == 0 {
                add(ids.clone());
            }
        }
        if n <= 4 {
            permutations(n, &mut vec![], &mut add);
            return orders;
        }
        for k in 2..=ends.len().min(4) {
            let mut bands: Vec<Vec<usize>> = vec![vec![]; k];
            for i in 0..n {
                let cost = |t: usize| {
                    let mut body = 0.;
                    let mut title = 0_f64;
                    let mut time = 0_f64;
                    for &p in &bands[t] {
                        if cards[p].bottom > cards[i].top {
                            body = 2.;
                            title = title.max(self.pair[p][i].loss[0]);
                            time = time.max(self.pair[p][i].loss[1]);
                        }
                    }
                    title * 100. + time * 6. + body + t as f64 * 0.01
                };
                let t = (0..k)
                    .min_by(|&a, &b| cost(a).total_cmp(&cost(b)))
                    .unwrap_or(0);
                bands[t].push(i);
            }
            for _ in 0..k {
                add(bands.iter().flatten().copied().collect());
                bands.rotate_left(1);
            }
        }
        for i in 1..n {
            for pos in [1, n - 1, 0] {
                if pos == 0 && cards[i].bottom <= cards[0].bottom {
                    continue;
                }
                let mut ord = ids.clone();
                ord.remove(i);
                ord.insert(pos, i);
                add(ord);
            }
        }
        orders
    }
}
