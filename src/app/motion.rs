use crate::{anim::TrackId, ui::Size2, AnimationManager, Motion};
use std::time::Instant;

#[derive(Default)]
pub(super) struct Tracks {
    entries: Vec<(String, u32, bool)>,
    next: u32,
    manager: AnimationManager,
}

impl Tracks {
    pub fn build<T>(&mut self, size: Size2, view: impl FnOnce(&mut ViewContext<'_>) -> T) -> T {
        for (_, _, seen) in &mut self.entries {
            *seen = false;
        }
        let result = view(&mut ViewContext { size, tracks: self });
        if self.entries.iter().any(|(_, _, seen)| !*seen) {
            self.entries.retain(|(_, _, seen)| *seen);
            self.manager
                .retain_controls(|id| self.entries.iter().any(|(_, eid, _)| *eid == id));
        }
        result
    }
    pub fn tick(&mut self, now: Instant, dt: f32) -> bool {
        self.manager.tick(now, dt)
    }
    pub fn moving(&self) -> bool {
        self.manager.moving()
    }
    pub fn active_count(&self) -> usize {
        self.manager.active_count()
    }
}

/// Viewport and animation values for [`super::App::view_with`].
pub struct ViewContext<'a> {
    size: Size2,
    tracks: &'a mut Tracks,
}

impl ViewContext<'_> {
    pub fn size(&self) -> Size2 {
        self.size
    }

    /// Snap to the first value, then animate changes from the current pose.
    /// A key omitted from the current view is retired at the end of the build.
    pub fn animate(&mut self, key: &str, goal: f32, motion: Motion) -> f32 {
        let goal = if goal.is_finite() { goal } else { 0.0 };
        let tracks = &mut self.tracks;
        let id = match tracks.entries.iter_mut().find(|(name, _, _)| name == key) {
            Some((_, id, seen)) => {
                *seen = true;
                *id
            }
            None => {
                let id = tracks.next;
                tracks.next = id.wrapping_add(1);
                tracks.entries.push((key.to_owned(), id, true));
                tracks.manager.snap(TrackId::new(id, 0), goal);
                id
            }
        };
        let track = TrackId::new(id, 0);
        tracks.manager.set_goal(track, goal, motion);
        tracks.manager.get(track)
    }
}
