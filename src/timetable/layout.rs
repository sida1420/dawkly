//! One set of day segments for painting and pointer targets.
use super::{overlap, Grid};
use dawkly_core::calendar::DAY;
use iced::{Rectangle, Size};
use std::cell::{Ref, RefCell};

type Boxes = Vec<(usize, Rectangle, i64)>;
#[derive(Default)]
pub struct Layout {
    current: RefCell<Option<Boxes>>,
    size: std::cell::Cell<Size>,
    groups: RefCell<Groups>,
}
// A stationary cluster has the same solver inputs while its ordered members,
// day and scale are unchanged. Never retain a moving card as a cache key.
type Groups = std::collections::HashMap<(i64, usize), Cluster>;
struct Cluster {
    members: Vec<usize>,
    boxes: Boxes,
}
impl Layout {
    pub fn invalidate_preview(&mut self) {
        *self.current.get_mut() = None;
    }
    pub fn get<'a>(&'a self, grid: &Grid, size: Size) -> Ref<'a, Boxes> {
        let size = grid.surface(size);
        let resized = self.size.replace(size) != size;
        if resized || self.current.borrow().is_none() {
            let mut groups = self.groups.borrow_mut();
            if resized {
                groups.clear();
            }
            self.current.replace(Some(boxes(grid, size, &mut groups)));
        }
        Ref::map(self.current.borrow(), |cache| {
            cache
                .as_ref()
                .unwrap_or_else(|| unreachable!("layout cache populated above"))
        })
    }
}
pub fn offsets(height: f64, times: bool) -> (f64, f64) {
    if times && height >= 26. {
        let pad = (height - 27.).clamp(0., 4.) - 4.;
        (pad, pad + (height - 26.).clamp(0., 1.) - 1.)
    } else {
        let pad = ((height - 14.) / 5.).clamp(0., 1.) + (height - 19.).clamp(0., 3.) - 4.;
        (pad, pad)
    }
}
// A creation draft keeps the highlighted day strip until the user commits it.
pub(super) fn draft_rect(grid: &Grid, size: Size, base: i64, start: i64, end: i64) -> Rectangle {
    let width = (size.width - grid.gutter()) / 7.;
    let y = |t| (grid.scale.fraction_at(t - base) * f64::from(size.height)) as f32;
    let top = y(start);
    Rectangle {
        x: grid.gutter() + ((base - grid.week) / DAY) as f32 * width,
        y: top,
        width: width - 5.,
        height: y(end) - top,
    }
}
struct Track {
    width: f64,
    track: f64,
    draft: bool,
}

fn boxes(grid: &Grid, size: Size, groups: &mut Groups) -> Boxes {
    let blocks = &grid.blocks;
    let week = grid.week;
    let width = f64::from(size.width - grid.gutter()).max(7.) / 7.;
    let layout_track = Track {
        width,
        track: (width.round() - 8.).max(1.),
        draft: grid.preview_kind == super::Preview::Draft,
    };
    let mut result = vec![];
    for day in 0..7 {
        day_boxes(grid, size, day, &layout_track, groups, &mut result);
    }
    if layout_track.draft {
        push_draft_boxes(grid, size, week, &mut result);
    }
    // Lift only the live gesture, preserving the solver's order within each layer.
    if matches!(grid.preview_kind, super::Preview::Drag { .. }) {
        result.sort_by_key(|(i, _, _)| *i >= blocks.len());
    }
    result
}

fn day_boxes(
    grid: &Grid,
    size: Size,
    day: i64,
    layout_track: &Track,
    groups: &mut Groups,
    result: &mut Boxes,
) {
    let blocks = &grid.blocks;
    let start = grid.week + day * DAY;
    let y = |m: i64| grid.scale.fraction_at(m - start) * f64::from(size.height);
    let mut segments: Vec<_> = blocks
        .iter()
        .chain(grid.ghosts.iter().filter(|_| !layout_track.draft))
        .enumerate()
        .filter(|(_, b)| b.start < start + DAY && b.end > start)
        .filter(|(i, b)| {
            !grid.moving || *i >= blocks.len() || !grid.ghosts.iter().any(|g| g.id == b.id)
        })
        .map(|(i, b)| (i, y(b.start), y(b.end)))
        .collect();
    segments.sort_by(|a, b| a.1.total_cmp(&b.1).then(b.2.total_cmp(&a.2)));
    let mut rest = &segments[..];
    while let Some(first) = rest.first() {
        let mut end = first.2;
        let mut count = 1;
        while count < rest.len() && rest[count].1 < end {
            end = end.max(rest[count].2);
            count += 1;
        }
        let (group, tail) = rest.split_at(count);
        rest = tail;
        let cacheable = count > 1 && group.iter().all(|&(id, _, _)| id < blocks.len());
        let key = (start, first.0);
        if cacheable {
            if let Some(saved) = groups
                .get(&key)
                .filter(|saved| saved.members.iter().copied().eq(group.iter().map(|s| s.0)))
            {
                result.extend_from_slice(&saved.boxes);
                continue;
            }
        }
        let placed = place_group(grid, start, layout_track.track, group);
        let begin = result.len();
        for (k, left) in placed {
            let (i, top, bottom) = group[k];
            result.push((
                i,
                Rectangle {
                    x: grid.gutter() + (day as f64 * layout_track.width + left) as f32,
                    y: top as f32,
                    width: (layout_track.track - left) as f32,
                    height: (bottom - top) as f32,
                },
                start,
            ));
        }
        if cacheable {
            groups.insert(
                key,
                Cluster {
                    members: group.iter().map(|s| s.0).collect(),
                    boxes: result[begin..].to_vec(),
                },
            );
        }
    }
}

fn place_group(
    grid: &Grid,
    start: i64,
    track: f64,
    group: &[(usize, f64, f64)],
) -> Vec<(usize, f64)> {
    if group.len() == 1 {
        return vec![(0, 0.)];
    }
    let cards: Vec<_> = group
        .iter()
        .map(|&(i, top, bottom)| {
            let b = grid.display_block(i);
            let name = grid.name(b);
            let time = if grid.times && bottom - top >= 26. {
                grid.interval(b, start)
            } else {
                String::new()
            };
            overlap::Card::new(top, bottom, name, &time, offsets(bottom - top, grid.times))
        })
        .collect();
    overlap::solve(&cards, track)
}

fn push_draft_boxes(grid: &Grid, size: Size, week: i64, result: &mut Boxes) {
    for (i, block) in grid.ghosts.iter().enumerate() {
        for day in 0..7 {
            let base = week + day * DAY;
            if block.start < base + DAY && block.end > base {
                result.push((
                    grid.blocks.len() + i,
                    draft_rect(grid, size, base, block.start, block.end),
                    base,
                ));
            }
        }
    }
}
#[cfg(test)]
#[test]
fn matches_reference_fixtures() {
    type Expected = (String, i64, f32, f32, f32);
    type Case = (i64, f32, f32, Vec<Expected>);
    let schedule = serde_json::from_str(include_str!("../../assets/demo.json")).unwrap();
    let cases: Vec<Case> = serde_json::from_str(include_str!(
        "../../tests/fixtures/schedule/placements.json"
    ))
    .unwrap();
    let mut checked = 0;
    for (week, width, height, expected) in cases {
        let grid = Grid::new(&schedule, week * DAY, 0, 15);
        let size = Size::new(grid.gutter() + 7. * (width + 8.), height);
        let actual = grid.layout.get(&grid, size);
        assert_eq!(actual.len(), expected.len());
        for (&(i, r, start), (id, d, left, top, bottom)) in actual.iter().zip(expected) {
            assert_eq!(grid.blocks[i].id, id, "paint order at {width}");
            assert_eq!(start, (week + d) * DAY);
            let x = grid.gutter() + d as f32 * (width + 8.) + left;
            for (measured, reference) in [
                (r.x, x),
                (r.y, top),
                (r.width, width - left),
                (r.height, bottom - top),
            ] {
                assert!(
                    (measured - reference).abs() < 0.001,
                    "{id} at {width}: {r:?} vs {reference}"
                );
            }
            checked += 1;
        }
    }
    assert_eq!(checked, 228);
}
