//! Same calibrated Segoe UI metrics and partial-glyph credit as the reference.
use super::{Card, EPS, RIGHT_MARGIN, SHADOW};
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;
use unicode_segmentation::UnicodeSegmentation;

type Metrics = [f64; 5];
static TABLE: LazyLock<[Vec<Metrics>; 2]> = LazyLock::new(|| {
    serde_json::from_str(include_str!("metrics.json"))
        .unwrap_or_else(|e| panic!("invalid embedded glyph metrics: {e}"))
});
pub(super) struct Glyph {
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub bottom: f64,
}
pub(super) fn row(text: &str, time: bool, origin: f64, top: f64, bottom: f64) -> Vec<Glyph> {
    let (scale, baseline) = if time {
        (10. / 11., 28.)
    } else {
        (12. / 14., 15.)
    };
    let mut result = vec![];
    let mut advance = 0.;
    for segment in text.graphemes(true) {
        let Some(first) = segment.nfd().next() else {
            continue;
        };
        let key = match first {
            'đ' => 'd',
            'Đ' => 'D',
            'ł' => 'l',
            'Ł' => 'L',
            'ø' => 'o',
            'Ø' => 'O',
            'ß' => 's',
            'æ' => 'a',
            'Æ' => 'A',
            'œ' => 'o',
            'Œ' => 'O',
            'þ' => 'p',
            'Þ' => 'P',
            v => v,
        };
        let [w, mut asc, desc, left, right] = match key {
            ' '..='~' => TABLE[time as usize][key as usize - 32],
            '–' | '—' => {
                let w = if time { 5.5 } else { 7. };
                [w, 5., 0., 0., w]
            }
            _ if time => [11., 9., 2., 0., 11.],
            _ => [14., 12., 3., 0., 14.],
        };
        if !segment.trim().is_empty() {
            if first.len_utf8() != segment.len() || !segment.starts_with(first) {
                asc = asc.max(if time { 9. } else { 11. });
            }
            let y = origin + baseline;
            let y1 = y + desc * scale;
            if time && y1 > bottom + EPS {
                return Vec::new();
            }
            let y1 = y1.min(bottom);
            let y0 = y - asc * scale;
            result.push(Glyph {
                left: 7. + (advance - left) * scale,
                right: 7. + (advance + right) * scale,
                top: if y0 < y1 - EPS { y0 } else { top },
                bottom: y1,
            });
        }
        advance += w;
    }
    result
}
fn credit(covered: f64) -> f64 {
    let t = 2. * covered.clamp(0., 1.);
    (-std::f64::consts::LN_10 * (t * t) * (t * t)).exp()
}
pub(super) fn loss(row: &[Glyph], front: &Card) -> f64 {
    row.iter()
        .map(|g| {
            let height =
                (g.bottom.min(front.bottom + SHADOW) - g.top.max(front.top - SHADOW)).max(0.);
            1. - credit(height / (g.bottom - g.top))
        })
        .sum::<f64>()
        / row.len().max(1) as f64
}
// Partition a partially obscured glyph vertically. Each strip has just one right edge.
pub(super) struct Line {
    pub owner: usize,
    pub time: bool,
    pub blockers: Vec<(usize, f64)>,
    strips: Vec<Vec<(f64, Vec<usize>)>>,
}
impl Line {
    pub fn new(cards: &[Card], owner: usize, time: bool, blockers: Vec<(usize, f64)>) -> Self {
        // If all blockers span the row, every glyph has the same right
        // edge. Only partial-height collisions need per-glyph strips.
        let glyphs = &cards[owner].rows[time as usize];
        let uniform = blockers.iter().all(|&(j, _)| {
            let c = &cards[j];
            glyphs.iter().all(|g| {
                c.top - SHADOW <= g.top && c.bottom + SHADOW >= g.bottom && g.bottom - g.top > EPS
            })
        });
        let strips = if uniform {
            Vec::new()
        } else {
            glyphs
                .iter()
                .map(|g| {
                    let mut cuts = vec![g.top, g.bottom];
                    for &(j, _) in &blockers {
                        let c = &cards[j];
                        for y in [c.top - SHADOW, c.bottom + SHADOW] {
                            if y > g.top + EPS && y < g.bottom - EPS {
                                cuts.push(y)
                            }
                        }
                    }
                    cuts.sort_by(f64::total_cmp);
                    cuts.windows(2)
                        .filter(|s| s[1] - s[0] > EPS)
                        .map(|s| {
                            let mid = (s[1] + s[0]) * 0.5;
                            let fronts = blockers
                                .iter()
                                .filter_map(|&(j, _)| {
                                    let c = &cards[j];
                                    (c.top - SHADOW < mid && mid < c.bottom + SHADOW).then_some(j)
                                })
                                .collect();
                            ((s[1] - s[0]) / (g.bottom - g.top), fronts)
                        })
                        .collect()
                })
                .collect()
        };
        Self {
            owner,
            time,
            blockers,
            strips,
        }
    }
    pub fn glyphs<'a>(&self, cards: &'a [Card]) -> &'a [Glyph] {
        &cards[self.owner].rows[self.time as usize]
    }
    pub fn evaluate(&self, cards: &[Card], x: &[f64], width: f64) -> (f64, bool) {
        let glyphs = self.glyphs(cards);
        let n = glyphs.len() as f64;
        let (mut total, mut prefix, mut run) = (0., 0., 1.);
        let common_edge = self.strips.is_empty().then(|| {
            self.blockers
                .iter()
                .fold(width - RIGHT_MARGIN, |v, &(j, _)| v.min(x[j] - SHADOW))
        });
        for (i, g) in glyphs.iter().enumerate() {
            let left = x[self.owner] + g.left;
            if left >= width - RIGHT_MARGIN - EPS {
                break;
            }
            let visible = |edge: f64| ((edge - left) / (g.right - g.left)).clamp(0., 1.);
            let exposed = if let Some(edge) = common_edge {
                visible(edge)
            } else {
                self.strips[i]
                    .iter()
                    .map(|(fraction, fronts)| {
                        let edge = fronts
                            .iter()
                            .fold(width - RIGHT_MARGIN, |v, &j| v.min(x[j] - SHADOW));
                        fraction * visible(edge)
                    })
                    .sum::<f64>()
            };
            let c = if exposed >= 1. {
                1.
            } else if exposed <= EPS {
                0.
            } else {
                credit(1. - exposed)
            };
            total += c;
            prefix += c * run;
            run *= 0.35 + 0.65 * c;
        }
        let value = if self.time {
            let f = (total / n).clamp(0., 1.);
            35. * (0.25 * f.sqrt() + 0.75 * f) + 2. * ((f - 0.92) / 0.08).max(0.).powi(2)
        } else {
            let f = ((0.75 * prefix + 0.25 * total) / n).clamp(0., 1.);
            100. * (0.70 * f.sqrt() + 0.30 * f) + 5. * prefix.ln_1p()
        };
        (value, total >= n - 1e-4)
    }
}
