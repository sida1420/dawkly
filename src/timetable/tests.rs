use super::*;

fn demo_schedule() -> Schedule {
    serde_json::from_str(include_str!("../../assets/demo.json")).unwrap()
}

mod benchmark;
mod dpi;
mod drag;
mod drag_and_resize;
mod links;
mod links_and_notes;
mod notes;
mod overlap_and_zoom;
mod paint;
