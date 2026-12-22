use crate::{anim::TrackId, ui::Size2, AnimationManager, Motion};
use std::collections::{HashMap, HashSet};
use std::time::Instant;

#[derive(Default)]
pub(super) struct Tracks {
    names: HashMap<String, u32>,
    used: HashSet<u32>,
    next: u32,
    manager: AnimationManager,
}

impl Tracks {
    pub fn build<T>(&mut self, size: Size2, view: impl FnOnce(&mut ViewContext<'_>) -> T) -> T {
        self.used.clear();
        let result = view(&mut ViewContext { size, tracks: self });
        if self.used.len() != self.names.len() {
            self.names.retain(|_, id| self.used.contains(id));
            self.manager.retain_controls(|id| self.used.contains(&id));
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
        let id = match tracks.names.get(key) {
            Some(&id) => id,
            None => {
                let id = tracks.next;
                tracks.next = id.wrapping_add(1);
                tracks.names.insert(key.to_owned(), id);
                tracks.manager.snap(TrackId::new(id, 0), goal);
                id
            }
        };
        tracks.used.insert(id);
        let track = TrackId::new(id, 0);
        tracks.manager.set_goal(track, goal, motion);
        tracks.manager.get(track)
    }
}
