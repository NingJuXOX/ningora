use crate::{anim::TrackId, ui::Size2, AnimationManager, Motion, ThemeMode};
use std::time::Instant;

#[derive(Clone, Copy)]
pub(super) struct ViewSnapshot {
    pub size: Size2,
    pub theme_mode: ThemeMode,
    pub accent: [u8; 3],
    pub dark: bool,
    pub dpi: u32,
}

#[derive(Default)]
pub(super) struct Tracks {
    entries: Vec<(String, u32, bool)>,
    next: u32,
    manager: AnimationManager,
}

impl Tracks {
    pub fn build<T>(
        &mut self,
        snapshot: ViewSnapshot,
        view: impl FnOnce(&mut ViewContext<'_>) -> T,
    ) -> T {
        for (_, _, seen) in &mut self.entries {
            *seen = false;
        }
        let result = view(&mut ViewContext {
            snapshot,
            tracks: self,
        });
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

/// Viewport, host theme/DPI state, and animation values for [`super::App::view_with`].
pub struct ViewContext<'a> {
    snapshot: ViewSnapshot,
    tracks: &'a mut Tracks,
}

impl ViewContext<'_> {
    pub fn size(&self) -> Size2 {
        self.snapshot.size
    }

    /// Current configured theme mode (`System`, `Light`, or `Dark`).
    pub fn theme_mode(&self) -> ThemeMode {
        self.snapshot.theme_mode
    }

    /// Current configured RGB accent colour.
    pub fn accent(&self) -> [u8; 3] {
        self.snapshot.accent
    }

    /// Whether the resolved appearance is currently dark.
    pub fn is_dark(&self) -> bool {
        self.snapshot.dark
    }

    /// Current effective window DPI (96 = 100%).
    pub fn dpi(&self) -> u32 {
        self.snapshot.dpi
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
