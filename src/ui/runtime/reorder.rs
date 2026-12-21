//! Drag equal-sized custom leaves in layout order, including across flex rows.
//! Hit testing stays on the original slots while the artwork moves above them.
use super::{AnimationManager, Motion, NodeId, Rect, TrackId, Ui, UiEvent};

const SLIDE: Motion = Motion::Smooth { duration: 0.16 };
const THRESHOLD: f32 = 4.0;

#[derive(PartialEq)]
enum Phase {
    Armed,
    Dragging,
    Released,
    Landing,
}

pub(super) struct Reorder<M> {
    slots: Vec<(String, Rect)>,
    source: usize,
    target: usize,
    start: (f32, f32),
    phase: Phase,
    pub(super) anim: AnimationManager,
    prefix: &'static str,
    pub(super) radius: f32,
    on_move: fn(String, String) -> M,
}

impl<M> Ui<M> {
    /// After pointer_down, arm the pressed leaf if it belongs to this group.
    /// Keys must be unique across rows. The callback receives the source and
    /// destination keys without the prefix, once on a successful drop.
    pub fn begin_reorder(
        &mut self,
        prefix: &'static str,
        radius: f32,
        on_move: fn(String, String) -> M,
    ) {
        self.begin_reorder_with_radius(prefix, |_| radius, on_move);
    }

    /// Resolve the outline radius from the pressed card's actual layout bounds.
    pub fn begin_reorder_with_radius(
        &mut self,
        prefix: &'static str,
        radius: impl FnOnce(Rect) -> f32,
        on_move: fn(String, String) -> M,
    ) {
        let Some(pressed) = self.pressed else { return };
        if !self.focused_key().is_some_and(|k| k.starts_with(prefix)) {
            return;
        }
        let mut slots = Vec::new();
        let mut source = None;
        for id in &self.focus_order {
            let Some(key) = self.controls[id]
                .key
                .as_ref()
                .filter(|k| k.starts_with(prefix))
            else {
                continue;
            };
            if *id == pressed {
                source = Some(slots.len());
            }
            slots.push((key.clone(), self.controls[id].bounds));
        }
        let Some(source) = source else { return };
        let radius = radius(slots[source].1);
        if slots.len() > 1 {
            self.reorder = Some(Reorder {
                slots,
                source,
                target: source,
                start: self.pointer,
                phase: Phase::Armed,
                anim: AnimationManager::new(),
                prefix,
                radius,
                on_move,
            });
        }
    }

    /// The caller may reject a move. Always land on the next actual layout,
    /// matched by key since the parent row (and thus NodeId) can change.
    pub(super) fn sync_reorder(&mut self) {
        let Some(drag) = &mut self.reorder else {
            return;
        };
        let released = drag.phase == Phase::Released;
        if released {
            for id in &self.focus_order {
                if let Some(key) = &self.controls[id].key {
                    if let Some(i) = drag.index(key) {
                        drag.slide(i, self.controls[id].bounds);
                    }
                }
            }
            drag.phase = Phase::Landing;
        }
        if self.pressed.is_none() && (drag.phase != Phase::Landing || !drag.anim.moving()) {
            self.reorder = None;
        }
        if released && self.hovered.is_some() {
            let hovered = self
                .hit_at_point(self.pointer.0, self.pointer.1)
                .map(|hit| hit.id);
            self.set_hover(hovered);
        }
    }
}

impl<M> Reorder<M> {
    pub(super) fn scroll(&mut self, shift: f32) {
        for (_, rect) in &mut self.slots {
            rect.y += shift;
        }
        self.start.1 += shift;
    }

    pub(super) fn dragging(&self) -> bool {
        self.phase == Phase::Dragging
    }

    fn index(&self, key: &str) -> Option<usize> {
        self.slots.iter().position(|(item, _)| item == key)
    }

    // Track displacements relative to the original slot, so untouched items
    // need no initial tracks and scrolling shifts the whole group together.
    fn slide(&mut self, i: usize, to: Rect) {
        let from = self.slots[i].1;
        self.anim
            .set_goal(TrackId::new(i as u32, 0), to.x - from.x, SLIDE);
        self.anim
            .set_goal(TrackId::new(i as u32, 1), to.y - from.y, SLIDE);
    }

    pub(super) fn update(&mut self, x: f32, y: f32, clip: Option<Rect>) {
        if matches!(self.phase, Phase::Released | Phase::Landing) {
            return;
        }
        let (mut dx, dy) = (x - self.start.0, y - self.start.1);
        if self.phase == Phase::Armed && dx.hypot(dy) < THRESHOLD {
            return;
        }
        self.phase = Phase::Dragging;
        let src = self.source;
        // Grabbing a right-edge handle should not push the icon out of view.
        let rect = self.slots[src].1;
        if let Some(bounds) = clip {
            dx = (rect.x + dx).min(bounds.right() - rect.w).max(bounds.x) - rect.x;
        }
        self.anim.snap(TrackId::new(src as u32, 0), dx);
        self.anim.snap(TrackId::new(src as u32, 1), dy);
        // Bridge narrow gutters so peers don't reverse between adjacent slots.
        let hit = |pad| {
            self.slots
                .iter()
                .position(|(_, r)| r.inset(pad).contains(x, y))
        };
        let dest = if clip.is_none_or(|r| r.contains(x, y)) {
            hit(0.0).or_else(|| hit(-8.0)).unwrap_or(src)
        } else {
            src
        };
        if self.target == dest {
            return;
        }
        let previous = std::mem::replace(&mut self.target, dest);
        for i in previous.min(dest)..=previous.max(dest) {
            if i == src {
                continue;
            }
            let slot = if src < i && i <= dest {
                i - 1
            } else if dest <= i && i < src {
                i + 1
            } else {
                i
            };
            self.slide(i, self.slots[slot].1);
        }
    }

    pub(super) fn release(&mut self, id: Option<NodeId>) -> Option<UiEvent<M>> {
        self.phase = Phase::Released;
        let id = id.filter(|_| self.source != self.target)?;
        let key = &self.slots[self.source].0;
        let trim = |k: &str| k[self.prefix.len()..].to_owned();
        Some(UiEvent {
            id,
            key: Some(key.clone()),
            message: (self.on_move)(trim(key), trim(&self.slots[self.target].0)),
        })
    }

    pub(super) fn position(&self, key: &str) -> Option<(Rect, bool)> {
        if self.phase == Phase::Armed {
            return None;
        }
        let i = self.index(key)?;
        let mut rect = self.slots[i].1;
        rect.x += self.anim.get(TrackId::new(i as u32, 0));
        rect.y += self.anim.get(TrackId::new(i as u32, 1));
        Some((rect, i == self.source))
    }
}
