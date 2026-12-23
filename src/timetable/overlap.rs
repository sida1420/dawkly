//! Bounded search for overlapping timetable blocks. Geometry is in
//! logical units. Scoring uses fixed glyph metrics and never queries the renderer.
mod glyphs;
mod model;
mod orders;

use glyphs::Glyph;
use model::Model;
const EPS: f64 = 1e-6;
const INDENT: f64 = 14.;
const MIN_CARD: f64 = 20.;
const SHADOW: f64 = 0.85;
const RIGHT_MARGIN: f64 = 5.;

pub(super) struct Card {
    top: f64,
    bottom: f64,
    rows: [Vec<Glyph>; 2],
    clip: f64,
}
impl Card {
    pub(super) fn new(top: f64, bottom: f64, title: &str, time: &str, offsets: (f64, f64)) -> Self {
        let origin = top + offsets.0;
        let rows = [
            glyphs::row(title, false, origin, top, bottom),
            glyphs::row(time, true, top + offsets.1, top, bottom),
        ];
        let clip = if rows[0].is_empty() {
            0.
        } else {
            ((origin + 15. - bottom) / (120. / 14.)).clamp(0., 1.)
        };
        Self {
            top,
            bottom,
            rows,
            clip,
        }
    }
}
#[derive(Clone, Default)]
struct Pair {
    loss: [f64; 2],
    intersects: [bool; 2],
    grip: f64,
}
struct Cluster<'a> {
    cards: &'a [Card],
    width: f64,
    pair: Vec<Vec<Pair>>,
    neighbors: Vec<Vec<usize>>,
    groups: Vec<Vec<usize>>,
}
impl<'a> Cluster<'a> {
    fn new(cards: &'a [Card], width: f64) -> Self {
        let n = cards.len();
        let mut neighbors = vec![vec![]; n];
        let mut pair = vec![vec![Pair::default(); n]; n];
        for (i, a) in cards.iter().enumerate() {
            for (j, b) in cards.iter().enumerate() {
                if i == j || a.top >= b.bottom || b.top >= a.bottom {
                    continue;
                }
                neighbors[i].push(j);
                let loss = a.rows.each_ref().map(|r| glyphs::loss(r, b));
                let intersects = a.rows.each_ref().map(|r| {
                    r.iter()
                        .any(|g| g.top < b.bottom + SHADOW && g.bottom > b.top - SHADOW)
                });
                let grip = if a.bottom - a.top >= 18.
                    && (b.top < a.top + 6. || b.bottom > a.bottom - 6.)
                {
                    4.1
                } else {
                    0.
                };
                pair[i][j] = Pair {
                    loss,
                    intersects,
                    grip,
                };
            }
        }
        Self {
            cards,
            width,
            pair,
            neighbors,
            groups: orders::cliques(cards),
        }
    }
}

#[derive(Clone)]
struct Score {
    x: Vec<f64>,
    read: f64,
    penalty: f64,
    value: f64,
    complete: bool,
}
impl Score {
    fn preferred(&self, other: &Self) -> bool {
        let diff = (self.read - other.read).abs();
        if diff <= 1.1 && (self.penalty - other.penalty).abs() > 1e-4_f64.max(diff * 0.25) {
            self.penalty < other.penalty
        } else {
            self.value > other.value + EPS
        }
    }
    fn done(&self) -> bool {
        self.complete && self.penalty < 1e-4
    }
}
impl Model<'_> {
    fn evaluate(&self, x: Vec<f64>) -> Score {
        let mut read = 0.;
        let mut complete = true;
        for row in &self.rows {
            let (score, whole) = row.evaluate(self.cards, &x, self.width);
            read += score;
            complete &= whole;
        }
        read /= x.len() as f64;
        let (penalty, extra) = self.arrange(&x);
        Score {
            x,
            read,
            penalty,
            complete,
            value: read - penalty - extra,
        }
    }
    fn seeds(&self, mut best: Score) -> Score {
        for x in [
            Some(self.min.clone()),
            Some(self.uniform(INDENT)),
            Some(self.uniform(self.width / self.peak.max(2) as f64)),
            self.aim(1., 1.),
            self.aim(0.7, 0.5),
        ]
        .into_iter()
        .flatten()
        {
            if x == best.x {
                continue;
            }
            let s = self.evaluate(x);
            if s.value > best.value + EPS {
                best = s;
            }
        }
        best
    }
    fn project(&self, x: &[f64], i: usize, target: f64) -> Option<Vec<f64>> {
        let mut out = x.to_vec();
        out[i] = target;
        if target > x[i] {
            for &j in &self.order[self.rank[i] + 1..] {
                for &k in &self.backs[j] {
                    out[j] = out[j].max(out[k] + self.gap[k][j]);
                }
            }
        } else {
            for &j in self.order[..self.rank[i]].iter().rev() {
                for &k in &self.fronts[j] {
                    out[j] = out[j].min(out[k] - self.gap[j][k]);
                }
            }
        }
        out.iter()
            .all(|v| *v >= -EPS && *v <= self.cap + EPS)
            .then_some(out)
    }
    fn probes(&self, x: &[f64], i: usize, step: f64, first: bool) -> Vec<f64> {
        let mut choices = Vec::<f64>::new();
        let mut push = |edge: f64| {
            let v = edge.clamp(0., self.cap);
            if (v - x[i]).abs() >= 0.25 && choices.iter().all(|&u| (v - u).abs() >= 0.25) {
                choices.push(v)
            }
        };
        for v in [x[i] - step, x[i] + step, INDENT, self.preferred[i]] {
            push(v);
        }
        let own = || self.rows.iter().filter(|r| r.owner == i);
        for r in self
            .rows
            .iter()
            .filter(|r| r.blockers.iter().any(|&(j, loss)| j == i && loss > 0.08))
        {
            let start = x[r.owner] + SHADOW;
            let glyphs = r.glyphs(self.cards);
            if let Some(last) = glyphs.last() {
                push(start + last.right);
            }
            if let Some(g) = glyphs.iter().find(|g| start + g.right > x[i] + 0.25) {
                push(start + g.right)
            }
        }
        for r in own() {
            let cut = r
                .blockers
                .iter()
                .filter(|(_, loss)| *loss > 0.4)
                .fold(self.width - RIGHT_MARGIN, |c, &(j, _)| c.min(x[j] - SHADOW));
            if let Some(g) = r
                .glyphs(self.cards)
                .iter()
                .find(|g| cut - g.right < x[i] - 0.25)
            {
                push(cut - g.right)
            }
        }
        for &j in &self.backs[i] {
            push(x[j] + self.gap[j][i]);
        }
        for &j in &self.fronts[i] {
            push(x[j] - self.gap[i][j]);
        }
        if first {
            push(0.);
            for r in own() {
                if let Some(last) = r.glyphs(self.cards).last() {
                    push(self.width - RIGHT_MARGIN - last.right);
                }
            }
            for &v in x {
                push(v);
            }
        }
        choices
    }
    fn polish(&self, mut current: Score) -> Score {
        for (step_idx, divisor) in [8., 24., 64.].into_iter().enumerate() {
            for pass in 0..3 {
                let mut improved = false;
                for i in 0..self.cards.len() {
                    if self.backs[i].is_empty() {
                        continue;
                    }
                    let mut best = None;
                    let mut best_value = current.value;
                    for target in self.probes(
                        &current.x,
                        i,
                        self.width / divisor,
                        step_idx == 0 && pass == 0,
                    ) {
                        if let Some(x) = self.project(&current.x, i, target) {
                            let next = self.evaluate(x);
                            if next.value > best_value + EPS {
                                best_value = next.value;
                                best = Some(next);
                            }
                        }
                    }
                    if let Some(next) = best {
                        current = next;
                        improved = true;
                    }
                }
                if !improved {
                    break;
                }
            }
        }
        current
    }
}
// Input sorted by start, then descending end. Output in back-to-front paint order.
pub(super) fn solve(cards: &[Card], width: f64) -> Vec<(usize, f64)> {
    if cards.len() == 1 {
        return vec![(0, 0.)];
    }
    let c = Cluster::new(cards, width);
    let mut shortlist = Vec::new();
    let placed = |order: &[usize], s: &Score| order.iter().map(|&i| (i, s.x[i].max(0.))).collect();
    for (idx, order) in c.orders().into_iter().enumerate() {
        let model = c.compile(order);
        let preferred = model.evaluate(model.preferred.clone());
        // Don't nudge fully readable lanes to save a sliver of exposed background.
        if preferred.complete && preferred.x == model.uniform(width / model.peak as f64) {
            return placed(&model.order, &preferred);
        }
        let score = model.seeds(preferred);
        if idx < 2 && score.done() {
            return placed(&model.order, &score);
        }
        shortlist.push((model, score));
        shortlist.sort_by(|a, b| b.1.value.total_cmp(&a.1.value));
        shortlist.truncate(4);
    }
    let mut finalists = vec![];
    for (m, initial) in shortlist {
        finalists.push((m.order.clone(), initial.clone()));
        if !initial.done() {
            let result = m.polish(initial);
            finalists.push((m.order, result));
        }
    }
    let Some(best) = finalists
        .iter()
        .reduce(|a, b| if b.1.value > a.1.value + EPS { b } else { a })
    else {
        unreachable!("solve always evaluates at least one candidate order");
    };
    let result = finalists
        .iter()
        .fold(best, |a, b| if b.1.preferred(&a.1) { b } else { a });
    placed(&result.0, &result.1)
}

#[cfg(test)]
#[test]
fn dense_reference_cases() {
    let mut failures = Vec::new();
    for (case, line) in include_str!("../../tests/fixtures/schedule/overlap-cases.jsonl")
        .lines()
        .enumerate()
    {
        type Input = (f64, Vec<(f64, f64, String, String, f64, usize)>);
        let (width, items): Input = serde_json::from_str(line).unwrap();
        let cards: Vec<_> = items
            .iter()
            .map(|(a, b, title, time, ..)| {
                Card::new(*a, *b, title, time, super::layout::offsets(b - a, true))
            })
            .collect();
        let placed = solve(&cards, width);
        assert_eq!(placed.len(), items.len());
        for (rank, (i, left)) in placed.into_iter().enumerate() {
            let (_, _, _, _, x, order) = items[i];
            if order != rank || (x - left).abs() >= 0.001 {
                failures.push(format!(
                    "case {case} item {i} expected {order} @ {x} got {rank} @ {left}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
#[cfg(test)]
#[test]
fn matching_labels_keep_their_split_after_a_small_time_shift() {
    for shift in [0., 7.7] {
        let fixed = Card::new(0., 146., "drsrdrsdd", "09:45 - 14:30", (0., 0.));
        let moved = Card::new(
            shift,
            146. + shift,
            "drsrd",
            if shift == 0. {
                "09:45 - 14:30"
            } else {
                "10:00 - 14:45"
            },
            (0., 0.),
        );
        let cards = if shift == 0. {
            [moved, fixed]
        } else {
            [fixed, moved]
        };
        for w in [145., 146., 150., 160.] {
            let result = solve(&cards, w);
            assert_eq!(result[1].1, w / 2., "width {w}, shift {shift}");
        }
    }
}
