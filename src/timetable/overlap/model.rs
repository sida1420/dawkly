//! For each paint order, earlier overlapping cards constrain the later card's left edge.
use super::{
    glyphs::Line, orders::ranks, Card, Cluster, EPS, INDENT, MIN_CARD, RIGHT_MARGIN, SHADOW,
};
type GroupStep = (Vec<usize>, Vec<f64>);

pub(super) struct Model<'a> {
    pub cards: &'a [Card],
    pub width: f64,
    pub order: Vec<usize>,
    pub rank: Vec<usize>,
    pub backs: Vec<Vec<usize>>,
    pub fronts: Vec<Vec<usize>>,
    pub gap: Vec<Vec<f64>>,
    pub cap: f64,
    pub min: Vec<f64>,
    pub preferred: Vec<f64>,
    pub rows: Vec<Line>,
    pub peak: usize,
    groups: Vec<GroupStep>,
    body: Vec<Option<usize>>,
    free: Vec<f64>,
    buried: f64,
}
fn pack(order: &[usize], backs: &[Vec<usize>], gap: impl Fn(usize, usize) -> f64) -> Vec<f64> {
    let mut x = vec![0_f64; order.len()];
    for &i in order {
        for &j in &backs[i] {
            x[i] = x[i].max(x[j] + gap(j, i));
        }
    }
    x
}
fn blend(mut x: Vec<f64>, min: &[f64], cap: f64) -> Vec<f64> {
    let ratio = x
        .iter()
        .zip(min)
        .filter(|(v, _)| **v > cap)
        .fold(1_f64, |r, (&v, &m)| r.min((cap - m) / (v - m).max(EPS)));
    if ratio < 1. {
        for (v, m) in x.iter_mut().zip(min) {
            *v = m + ratio * (*v - m);
        }
    }
    x
}
struct CompiledGraph {
    backs: Vec<Vec<usize>>,
    fronts: Vec<Vec<usize>>,
    rows: Vec<Line>,
    free: Vec<f64>,
    body: Vec<Option<usize>>,
    buried: f64,
}

impl<'a> Cluster<'a> {
    pub fn compile(&self, order: Vec<usize>) -> Model<'a> {
        let cards = self.cards;
        let width = self.width;
        let rank = ranks(&order);
        let graph = self.build_graph(&rank);
        let depth = pack(&order, &graph.backs, |_, _| 1.)
            .into_iter()
            .fold(0., f64::max);
        let cap = width - MIN_CARD.min(width / (depth + 1.));
        let gap = self.compute_gap_matrix(&order, &graph.backs, &graph.fronts, cap, depth);
        let min = pack(&order, &graph.backs, |j, i| gap[j][i]);
        let mut preferred = gap.clone();
        let (groups, peak) = self.build_groups(&rank, width, &mut preferred);
        let preferred = blend(
            pack(&order, &graph.backs, |j, i| preferred[j][i]),
            &min,
            cap,
        );
        Model {
            cards,
            width,
            order,
            rank,
            backs: graph.backs,
            fronts: graph.fronts,
            gap,
            cap,
            min,
            preferred,
            rows: graph.rows,
            peak,
            groups,
            body: graph.body,
            free: graph.free,
            buried: graph.buried,
        }
    }

    fn build_graph(&self, rank: &[usize]) -> CompiledGraph {
        let cards = self.cards;
        let n = cards.len();
        let mut backs = vec![vec![]; n];
        let mut fronts = backs.clone();
        let mut rows = vec![];
        let mut free = vec![1.; n];
        let mut body = vec![None; n];
        let mut buried = 0.;
        for (i, c) in cards.iter().enumerate() {
            let center = (c.top + c.bottom) * 0.5;
            let mut end = c.top;
            let mut enclosed = false;
            for &j in &self.neighbors[i] {
                let other = &cards[j];
                if rank[j] < rank[i] {
                    backs[i].push(j);
                    let to = other.bottom.min(c.bottom);
                    free[i] -= (to - other.top.max(end)).max(0.) / (c.bottom - c.top);
                    end = end.max(to);
                } else {
                    fronts[i].push(j);
                    enclosed |= other.top <= c.top + EPS && other.bottom >= c.bottom - EPS;
                    if other.top <= center
                        && center < other.bottom
                        && body[i].is_none_or(|p| rank[j] < rank[p])
                    {
                        body[i] = Some(j);
                    }
                }
            }
            if enclosed {
                buried += c.clip * c.clip;
            }
            for time in [false, true] {
                if c.rows[time as usize].is_empty() {
                    continue;
                }
                let blockers = fronts[i]
                    .iter()
                    .filter_map(|&j| {
                        let p = &self.pair[i][j];
                        (p.intersects[time as usize]).then_some((j, p.loss[time as usize]))
                    })
                    .collect();
                rows.push(Line::new(cards, i, time, blockers));
            }
        }
        CompiledGraph {
            backs,
            fronts,
            rows,
            free,
            body,
            buried,
        }
    }

    fn compute_gap_matrix(
        &self,
        order: &[usize],
        backs: &[Vec<usize>],
        fronts: &[Vec<usize>],
        cap: f64,
        depth: f64,
    ) -> Vec<Vec<f64>> {
        let n = self.cards.len();
        let base = 8.1_f64.min(cap / depth.max(1.));
        let spacing = |j: usize, i: usize, scale: f64| base + self.pair[j][i].grip * scale;
        let fits = |scale| {
            pack(order, backs, |j, i| spacing(j, i, scale))
                .iter()
                .all(|v| *v <= cap + EPS)
        };
        let mut scale = 1.;
        if !fits(scale) {
            let mut high = 1.;
            scale = 0.;
            for _ in 0..8 {
                let mid = (scale + high) * 0.5;
                if fits(mid) {
                    scale = mid
                } else {
                    high = mid
                }
            }
        }
        let mut gap = vec![vec![0_f64; n]; n];
        for (j, list) in fronts.iter().enumerate() {
            for &i in list {
                gap[j][i] = spacing(j, i, scale);
            }
        }
        gap
    }

    fn build_groups(
        &self,
        rank: &[usize],
        width: f64,
        preferred: &mut [Vec<f64>],
    ) -> (Vec<GroupStep>, usize) {
        let mut groups = vec![];
        let mut peak = 1;
        for group in &self.groups {
            let mut lanes = group.clone();
            lanes.sort_by_key(|&i| rank[i]);
            peak = peak.max(lanes.len());
            let k = lanes.len() as f64;
            let indent = INDENT.min((width - MIN_CARD.min(width / k)) / (k - 1.));
            let mut pressure = vec![0_f64];
            for (m, &front) in lanes.iter().enumerate().skip(1) {
                let mut target = pressure[m - 1];
                for (a, &back) in lanes[..m].iter().enumerate() {
                    let [t, s] = self.pair[back][front].loss;
                    target = target.max(pressure[a] + (2. * t.max(s)).min(1.));
                }
                pressure.push(target);
            }
            let sum = pressure.last().copied().unwrap_or(0.);
            let wide = indent.max((width - (k - 1. - sum) * indent) / (1. + sum));
            let mut steps = vec![];
            for (ij, p) in lanes.windows(2).zip(pressure.windows(2)) {
                let step = indent + (wide - indent) * (p[1] - p[0]);
                let v = &mut preferred[ij[0]][ij[1]];
                *v = v.max(step);
                steps.push(step);
            }
            steps.push((width - steps.iter().sum::<f64>()).max(0.));
            groups.push((lanes, steps));
        }
        (groups, peak)
    }
}
impl Model<'_> {
    pub fn uniform(&self, step: f64) -> Vec<f64> {
        blend(
            pack(&self.order, &self.backs, |j, i| step.max(self.gap[j][i])),
            &self.min,
            self.cap,
        )
    }
    pub fn aim(&self, title: f64, time: f64) -> Option<Vec<f64>> {
        let mut limits = vec![self.cap; self.cards.len()];
        let mut gap = self.gap.clone();
        for row in &self.rows {
            let glyphs = row.glyphs(self.cards);
            let count = (glyphs.len() as f64 * if row.time { time } else { title }).ceil() as usize;
            let edge = glyphs[count - 1].right;
            let i = row.owner;
            limits[i] = limits[i].min(self.width - RIGHT_MARGIN - edge);
            for &(j, loss) in &row.blockers {
                if loss > 0.035 {
                    gap[i][j] = gap[i][j].max(edge + SHADOW);
                }
            }
        }
        let x = pack(&self.order, &self.backs, |j, i| gap[j][i]);
        x.iter()
            .zip(limits)
            .all(|(v, m)| *v <= m + EPS)
            .then_some(x)
    }
    pub fn arrange(&self, x: &[f64]) -> (f64, f64) {
        let w = self.width;
        let n = x.len() as f64;
        let mut shape = 0.;
        for (lanes, steps) in &self.groups {
            shape += (x[lanes[0]] / w).powi(2);
            for (pos, &i) in lanes.iter().enumerate() {
                let end = lanes.get(pos + 1).map_or(w, |&j| x[j]);
                shape += ((end - x[i] - steps[pos]) / w).powi(2);
            }
        }
        shape /= self.groups.len().max(1) as f64;
        let mut edges: Vec<_> = x.iter().map(|v| (v * 2.).round() * 0.5).collect();
        edges.sort_by(f64::total_cmp);
        edges.dedup();
        if edges.len() == self.peak && self.peak >= 2 && edges[0] <= 0.5 {
            let k = self.peak as f64;
            shape = shape.min(
                edges
                    .iter()
                    .enumerate()
                    .map(|(i, e)| ((e - i as f64 / k * w) / w).powi(2))
                    .sum::<f64>()
                    / k,
            );
        }
        let body_weight = 240. * (2. - w / (self.peak as f64 * MIN_CARD)).clamp(0., 1.);
        let (mut excess, mut dead, mut deficit) = (0., 0., 0.);
        for (i, &v) in x.iter().enumerate() {
            let extra = (v - INDENT).max(0.);
            excess += extra;
            dead += self.free[i].max(0.) * extra / w;
            let exposed = self.body[i].map_or(w, |j| x[j]) - v;
            deficit += (1. - exposed / INDENT).max(0.).powi(2);
        }
        let penalty = (220. * self.buried
            + body_weight * deficit
            + 3. * dead
            + 3. * edges.len().saturating_sub(self.peak) as f64)
            / n
            + 6. * shape;
        (penalty, 0.25 * excess / (n * w))
    }
}
