//! Drive an App without a window, renderer, system clipboard or message loop.
//!
//! ```
//! use ningora::prelude::*;
//! use ningora::testing::Key;
//! let mut app = App::new("Counter", 0)
//!     .view(|_| col![View::button("+1", 1).key("add")])
//!     .update(|n, step: i32| *n += step)
//!     .test();
//! app.click("add")?;
//! assert!(app.press(Key::Enter));
//! assert_eq!(*app.state(), 2);
//! # Ok::<(), String>(())
//! ```
use super::{App, AppScene, Scene};
use crate::anim::TEST_TIME;
use crate::app::{BoxedApp, Build, Update};
use crate::clipboard::MEMORY;
use crate::debug::DebugSnapshot;
use crate::geom::Rect;
use crate::ui::{
    AccessibilityAction, AccessibilityNode, AccessibilityRole, Size2, TextMeasure, TextRequest,
    View,
};
use crate::Result;
use std::time::{Duration, Instant};

// Scope the clock and clipboard to one event, including nested callbacks.
// Even a failing test must restore the thread's previous environment.
struct Scope<'a> {
    clock: Option<Instant>,
    previous: Option<String>,
    buffer: &'a mut String,
}

impl<'a> Scope<'a> {
    fn enter(now: Instant, buffer: &'a mut String) -> Self {
        Self {
            clock: TEST_TIME.replace(Some(now)),
            previous: MEMORY.with(|m| m.replace(Some(std::mem::take(buffer)))),
            buffer,
        }
    }
}

impl Drop for Scope<'_> {
    fn drop(&mut self) {
        TEST_TIME.set(self.clock);
        *self.buffer = MEMORY
            .with(|m| m.replace(self.previous.take()))
            .unwrap_or_default();
    }
}

/// Portable logical keys, including a small set of editing shortcuts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Tab,
    ShiftTab,
    Enter,
    Space,
    Escape,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    Delete,
    Backspace,
    SelectAll,
    Copy,
    Paste,
    F2,
}

impl Key {
    fn code(self) -> u16 {
        match self {
            Self::Tab | Self::ShiftTab => 9,
            Self::Enter => 13,
            Self::Space => 32,
            Self::Escape => 27,
            Self::Left => 0x25,
            Self::Right => 0x27,
            Self::Up => 0x26,
            Self::Down => 0x28,
            Self::Home => 0x24,
            Self::End => 0x23,
            Self::Delete => 0x2e,
            Self::Backspace => 8,
            Self::SelectAll => 0x41,
            Self::Copy => 0x43,
            Self::Paste => 0x56,
            Self::F2 => 0x71,
        }
    }
}

/// Approximate font metrics for repeatable tests without DirectWrite.
pub struct TestMeter;
impl TextMeasure for TestMeter {
    fn measure(&self, request: &TextRequest<'_>) -> Size2 {
        crate::ui::runtime::fallback_text_size(request)
    }
}

type Driver<S, M> = AppScene<S, M, Build<S, M>, Update<S, M>>;

/// A headless instance of the real application scene. Use [`App::test`]
/// to keep the production builder configuration and callbacks.
pub struct TestApp<S, M> {
    scene: Driver<S, M>,
    size: Size2,
    meter: Box<dyn TextMeasure>,
    now: Instant,
    elapsed: Duration,
    clipboard: String,
}

impl<S: 'static, M: Clone + 'static> TestApp<S, M> {
    /// Convenience constructor using the default window settings.
    pub fn new(
        state: S,
        view: impl Fn(&S) -> View<M> + 'static,
        update: impl FnMut(&mut S, M) + 'static,
    ) -> Self {
        App::new("Test", state).view(view).update(update).test()
    }

    pub(in crate::app) fn from_app(app: BoxedApp<S, M>) -> Self {
        let (w, h) = app.options.size;
        let mut instance = Self {
            scene: AppScene::new(app),
            size: Size2::new(w as f32, h as f32),
            meter: Box::new(TestMeter),
            now: Instant::now(),
            elapsed: Duration::ZERO,
            clipboard: String::new(),
        };
        instance.apply(|scene| {
            scene.set_system_light(true);
            scene.attach(0);
        });
        instance
    }

    fn apply<T>(&mut self, event: impl FnOnce(&mut Driver<S, M>) -> T) -> T {
        let _scope = Scope::enter(self.now, &mut self.clipboard);
        let result = event(&mut self.scene);
        let start = Instant::now();
        self.scene.prepare_headless(self.size, self.meter.as_ref());
        self.elapsed = start.elapsed();
        result
    }

    pub fn state(&self) -> &S {
        &self.scene.app.state
    }
    pub fn title(&self) -> &str {
        self.scene.title()
    }
    pub fn close_requested(&self) -> bool {
        self.scene.window.close
    }
    pub fn minimize_requested(&self) -> bool {
        self.scene.window.minimize
    }
    pub fn inspector_visible(&self) -> bool {
        self.scene.inspector
    }
    pub fn wants_frames(&self) -> bool {
        self.scene.wants_frames()
    }
    pub fn clipboard(&self) -> &str {
        &self.clipboard
    }
    pub fn set_clipboard(&mut self, text: impl Into<String>) {
        self.clipboard = text.into();
    }
    pub fn nodes(&self) -> &[AccessibilityNode] {
        self.scene.accessibility()
    }
    pub fn snapshot(&self) -> DebugSnapshot<'_> {
        self.scene.snapshot(self.size, self.elapsed)
    }
    pub fn focused(&self) -> Option<&str> {
        self.nodes().iter().find(|n| n.focused)?.key.as_deref()
    }
    /// Active hover tooltip text, once its arm delay has revealed it.
    pub fn tooltip(&self) -> Option<&str> {
        if self.scene.modal().is_some() {
            return None;
        }
        self.scene.ui.active_tooltip().map(|(text, _)| text)
    }
    pub fn scroll_offset(&self) -> f32 {
        self.scene
            .modal()
            .map_or_else(|| self.scene.ui.scroll_offset(), |m| m.core.scroll_offset())
    }
    /// Look up a unique key in the currently active tree.
    pub fn node(&self, key: &str) -> Result<&AccessibilityNode> {
        let mut nodes = self
            .nodes()
            .iter()
            .filter(|n| n.key.as_deref() == Some(key));
        let node = nodes
            .next()
            .ok_or_else(|| format!("key {key:?} not found in active tree"))?;
        if nodes.next().is_some() {
            return Err(format!("ambiguous key {key:?}"));
        }
        Ok(node)
    }
    pub fn send(&mut self, message: M) {
        self.apply(|scene| scene.update(message));
    }
    pub fn set_meter(&mut self, meter: impl TextMeasure + 'static) {
        self.meter = Box::new(meter);
        self.apply(|_| ());
    }
    /// Set the client area in DIP, independent of OS window size restrictions.
    pub fn resize(&mut self, width: u32, height: u32) {
        self.size = Size2::new(width as f32, height as f32);
        self.apply(|_| ());
    }
    /// Simulate a physical client size and host pixel-to-DIP conversion.
    pub fn resize_pixels(&mut self, width: u32, height: u32, dpi: u32) {
        let dpi = dpi.max(96);
        self.size = Size2::new(
            width as f32 * 96.0 / dpi as f32,
            height as f32 * 96.0 / dpi as f32,
        );
        self.apply(|scene| scene.set_dpi(dpi));
    }
    /// Move the pointer to `(x, y)` in DIP without requiring a control hit target.
    pub fn hover_at(&mut self, x: f32, y: f32) {
        self.apply(|scene| scene.pointer_move(x, y));
    }
    pub fn wheel(&mut self, delta: i32) {
        self.apply(|scene| scene.wheel(delta));
    }
    /// Move the pointer to `(x, y)` in DIP and deliver a wheel notch.
    pub fn wheel_at(&mut self, x: f32, y: f32, delta: i32) {
        self.apply(|scene| {
            scene.pointer_move(x, y);
            scene.wheel(delta);
        });
    }
    /// Current vertical scroll offset of a keyed `scroll_area` or `virtual_list`.
    pub fn scroll_area_offset(&self, key: &str) -> Option<f32> {
        self.scene.ui.scroll_area_offset(key)
    }
    /// Titles of windows requested via `Context::open_window`.
    pub fn opened_windows(&self) -> &[String] {
        &self.scene.opened_window_titles
    }
    /// Deliver a key press with full modifier flags (including Alt/Win).
    pub fn press_key(&mut self, vk: u16, modifiers: crate::interact::Modifiers) -> bool {
        self.apply(|scene| scene.key_input(vk, modifiers))
    }
    /// Right-click the center of a keyed view to trigger `on_context_menu`.
    pub fn right_click(&mut self, key: &str) -> Result<()> {
        let rect = self.node(key)?.bounds;
        let (x, y) = rect.center();
        self.apply(|scene| scene.mouse_down(crate::interact::MouseButton::Right, x, y));
        Ok(())
    }
    /// Double-click the center of a keyed view to trigger `on_double_click`.
    pub fn double_click(&mut self, key: &str) -> Result<()> {
        let rect = self.node(key)?.bounds;
        let (x, y) = rect.center();
        self.apply(|scene| scene.double_click(crate::interact::MouseButton::Left, x, y));
        Ok(())
    }
    /// Simulate dropping files onto the window (`file-drop` feature).
    #[cfg(feature = "file-drop")]
    pub fn drop_files(&mut self, paths: impl IntoIterator<Item = std::path::PathBuf>) {
        let paths: Vec<_> = paths.into_iter().collect();
        self.apply(|scene| {
            let _handled = scene.files_dropped(paths);
        });
    }
    pub fn press(&mut self, key: Key) -> bool {
        self.apply(|scene| {
            if key == Key::Space && scene.inline_ime() {
                return scene.insert_char(' ');
            }
            scene.key_with_modifiers(
                key.code(),
                key == Key::ShiftTab,
                matches!(key, Key::SelectAll | Key::Copy | Key::Paste),
            )
        })
    }

    /// Send the same semantic action as the accessibility adapter.
    pub fn action(&mut self, key: &str, action: AccessibilityAction) -> Result<()> {
        let id = self.node(key)?.id.raw();
        if self.apply(|scene| scene.accessibility_action(id, &action)) {
            Ok(())
        } else {
            Err(format!("accessibility action rejected by {key:?}"))
        }
    }
    pub fn focus(&mut self, key: &str) -> Result<()> {
        self.action(key, AccessibilityAction::Focus)
    }
    /// Type characters at the current caret, respecting selection and filters.
    pub fn type_text(&mut self, key: &str, text: &str) -> Result<()> {
        if !matches!(
            self.node(key)?.role,
            AccessibilityRole::TextInput | AccessibilityRole::TextArea
        ) {
            return Err(format!("{key:?} is not an editor"));
        }
        self.focus(key)?;
        for ch in text.chars() {
            if self.focused() != Some(key) || !self.apply(|scene| scene.insert_char(ch)) {
                return Err(format!("lost text focus on {key:?}"));
            }
        }
        Ok(())
    }
    pub fn ime_preedit(&mut self, text: &str, cursor: usize) -> bool {
        self.apply(|scene| scene.inline_ime() && scene.ime_preedit(text, cursor))
    }
    pub fn ime_commit(&mut self, text: &str) -> bool {
        self.apply(|scene| scene.inline_ime() && scene.ime_commit(text))
    }
    fn target(&mut self, key: &str) -> Result<(crate::ui::NodeId, Rect)> {
        let node = self.node(key)?;
        if !node.enabled {
            return Err(format!("{key:?} is disabled"));
        }
        if self.scene.modal().is_some_and(|m| m.closing()) {
            return Err("dialog is closing".into());
        }
        if !node.visible {
            self.apply(|s| {
                if let Some(modal) = s.modal_mut() {
                    modal.core.request_target(key.to_owned(), false);
                } else {
                    s.ui.request_target(key.to_owned(), false);
                }
            });
        }
        let id = self.node(key)?.id;
        let rect = match self.scene.modal() {
            Some(modal) => modal.core.hit_bounds(id),
            None => self.scene.ui.hit_bounds(id),
        }
        .ok_or_else(|| format!("{key:?} has no visible pointer target"))?;
        Ok((id, rect))
    }
    /// Hover the visible part of the requested control. An overlapping
    /// control or a duplicate key is an error instead of a synthetic click.
    pub fn hover(&mut self, key: &str) -> Result<()> {
        let (id, rect) = self.target(key)?;
        let (x, y) = rect.center();
        self.apply(|scene| scene.pointer_move(x, y));
        if self.snapshot().hovered != Some(id) {
            return Err(format!("{key:?} is covered"));
        }
        Ok(())
    }
    pub fn click(&mut self, key: &str) -> Result<()> {
        self.hover(key)?;
        let (x, y) = self.target(key)?.1.center();
        self.click_at(x, y);
        Ok(())
    }
    pub fn click_at(&mut self, x: f32, y: f32) {
        self.apply(|scene| scene.pointer_down(x, y));
        self.apply(|scene| scene.pointer_up(x, y));
    }
    pub fn drag(&mut self, key: &str, dx: f32, dy: f32) -> Result<()> {
        self.hover(key)?;
        let (x, y) = self.target(key)?.1.center();
        self.apply(|scene| scene.pointer_down(x, y));
        self.apply(|scene| scene.pointer_move(x + dx, y + dy));
        self.apply(|scene| scene.pointer_up(x + dx, y + dy));
        Ok(())
    }

    fn step(&mut self, dt: Duration) -> Result<()> {
        self.now = self.now.checked_add(dt).ok_or("test time overflow")?;
        let now = self.now;
        self.apply(|scene| scene.advance(now, dt.as_secs_f32()));
        Ok(())
    }

    /// Advance a private monotonic clock. Step through motion and toast
    /// deadlines in at most 16 ms increments, skipping idle frames.
    pub fn advance(&mut self, mut duration: Duration) -> Result<()> {
        self.now.checked_add(duration).ok_or("test time overflow")?;
        while !duration.is_zero() {
            if !self.wants_frames() && self.scene.toast.is_none() {
                return self.step(duration);
            }
            let dt = duration.min(Duration::from_millis(16));
            self.step(dt)?;
            duration -= dt;
        }
        Ok(())
    }

    /// Stop at the first idle frame. A steady toast can still have a pending
    /// deadline. A visible spinner will exhaust the supplied time budget.
    pub fn settle(&mut self, mut timeout: Duration) -> Result<()> {
        while self.wants_frames() {
            if timeout.is_zero() {
                return Err(format!("animations still active\n{}", self.snapshot()));
            }
            let dt = timeout.min(Duration::from_millis(16));
            self.step(dt)?;
            timeout -= dt;
        }
        Ok(())
    }

    /// Wait for real worker messages with a wall-clock timeout. This does
    /// not advance virtual time or pump Windows messages.
    pub fn wait_for(&mut self, timeout: Duration, ready: impl Fn(&S) -> bool) -> Result<()> {
        let start = Instant::now();
        while !ready(self.state()) {
            let remaining = timeout
                .checked_sub(start.elapsed())
                .ok_or("worker timeout")?;
            let msg = self
                .scene
                .ctx
                .tasks
                .rx
                .recv_timeout(remaining)
                .map_err(|err| format!("worker wait failed: {err}"))?;
            self.send(msg);
        }
        Ok(())
    }
}
