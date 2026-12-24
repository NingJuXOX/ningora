#[cfg(feature = "file-drop")]
use super::DropHandler;
use super::{
    context::Command,
    motion::{Tracks, ViewSnapshot},
    overlay::{Choice, Modal, Toast},
    App, Context, KeyHandler, ViewContext,
};
use crate::frame::Scene;
use crate::geom::Rect;
use crate::interact::{Modifiers, MouseButton};
use crate::paint::{self, Fonts};
use crate::theme::{Palette, ThemeTokens};
use crate::ui::{AccessibilityAction, AccessibilityNode, Dimension, Size2, Ui, View};
use crate::{AnimationManager, Theme};
#[cfg(feature = "file-drop")]
use std::path::PathBuf;
use std::time::Instant;
use windows::Win32::Graphics::Direct2D::ID2D1HwndRenderTarget;

pub mod testing;
#[cfg(test)]
mod tests;

pub(super) struct AppScene<S, M, V, U> {
    app: App<S, V, U>,
    ui: Ui<M>,
    theme: Theme,
    animation: AnimationManager,
    ctx: Context<M>,
    window: WindowChanges,
    tracks: Tracks,
    modal: Option<Modal<M>>,
    toast: Option<Toast>,
    dpi: u32,
    preview_dpi: Option<u32>,
    inspector: bool,
    on_key: Option<KeyHandler<M>>,
    #[cfg(feature = "file-drop")]
    on_drop_files: Option<DropHandler<M>>,
    pending_windows: Vec<Box<dyn Scene>>,
    opened_window_titles: Vec<String>,
}

#[derive(Default)]
struct WindowChanges {
    title: bool,
    minimize: bool,
    close: bool,
    redraw: bool,
}

impl<S, M, V, U> AppScene<S, M, V, U>
where
    M: Clone + 'static,
    V: Fn(&S, &mut ViewContext<'_>) -> View<M>,
    U: FnMut(&mut S, M, &mut Context<M>),
{
    pub(super) fn new(mut app: App<S, V, U>) -> Self {
        let on_key = app
            .options
            .on_key
            .take()
            .and_then(|any| any.downcast::<KeyHandler<M>>().ok())
            .map(|b| *b);
        #[cfg(feature = "file-drop")]
        let on_drop_files = app
            .options
            .on_drop_files
            .take()
            .and_then(|any| any.downcast::<DropHandler<M>>().ok())
            .map(|b| *b);
        // run_scene supplies both system preferences before attach.
        let theme = Theme {
            mode: app.options.mode,
            accent: app.options.accent,
            system_light: false,
            high_contrast: None,
        };
        Self {
            inspector: app.options.debug,
            dpi: 96,
            preview_dpi: None,
            app,
            ui: Ui::new(),
            theme,
            animation: AnimationManager::new(),
            ctx: Context::new(),
            window: WindowChanges::default(),
            tracks: Tracks::default(),
            modal: None,
            toast: None,
            on_key,
            #[cfg(feature = "file-drop")]
            on_drop_files,
            pending_windows: Vec::new(),
            opened_window_titles: Vec::new(),
        }
    }

    // Keep all event routing shared. A constant None also eliminates the
    // second Ui<Choice> instantiation when the application has no dialogs.
    fn modal(&self) -> Option<&Modal<M>> {
        if cfg!(feature = "dialog") {
            self.modal.as_ref()
        } else {
            None
        }
    }

    fn modal_mut(&mut self) -> Option<&mut Modal<M>> {
        if cfg!(feature = "dialog") {
            self.modal.as_mut()
        } else {
            None
        }
    }

    fn update(&mut self, msg: M) {
        (self.app.update)(&mut self.app.state, msg, &mut self.ctx);
        for command in self.ctx.commands.drain(..) {
            match command {
                Command::Title(title) => {
                    self.app.options.title = title;
                    self.window.title = true;
                }
                Command::Minimize => self.window.minimize = true,
                Command::Close => self.window.close = true,
                Command::Redraw => self.window.redraw = true,
                Command::Theme(mode) => {
                    self.theme.mode = mode;
                    self.theme.sync(&mut self.animation);
                }
                Command::Accent(rgb) => {
                    self.theme.accent = rgb;
                    self.theme.sync(&mut self.animation);
                }
                Command::Focus(key) => self.ui.request_target(key, true),
                Command::Scroll(key) => self.ui.request_target(key, false),
                Command::Toast(text, duration) => self.toast = Some(Toast::new(text, duration)),
                Command::Dialog(dialog) => {
                    self.ui.cancel_pointer();
                    self.ui.ime_preedit("", 0);
                    self.modal = Some(Modal::new(dialog));
                }
                #[cfg(feature = "backdrop")]
                Command::Backdrop(backdrop) => {
                    self.app.options.backdrop = backdrop;
                    self.window.redraw = true;
                }
                Command::Tokens(tokens) => {
                    self.app.options.tokens = tokens;
                    self.window.redraw = true;
                }
                Command::PreviewDpi(dpi) => {
                    self.preview_dpi = dpi.map(|d| d.max(96));
                    self.window.redraw = true;
                }
                Command::OpenWindow(scene) => {
                    self.opened_window_titles.push(scene.title().to_owned());
                    self.pending_windows.push(scene);
                }
            }
        }
    }

    fn dispatch(&mut self, handled: bool) -> bool {
        if let Some(modal) = self.modal_mut() {
            if let Some(choice) = modal.core.take_choice() {
                if let Some(msg) = modal.finish(choice) {
                    self.update(msg);
                }
                return true;
            }
            return handled;
        }
        let events = self.ui.take_events();
        let changed = !events.is_empty();
        for event in events {
            self.update(event.message);
        }
        handled || changed
    }

    fn receive(&mut self) -> bool {
        let mut changed = false;
        while let Ok(msg) = self.ctx.tasks.rx.try_recv() {
            self.update(msg);
            changed = true;
        }
        changed
    }

    fn advance(&mut self, now: Instant, dt: f32) -> bool {
        let mut changed = self.receive();
        changed |= self.ui.tick(now, dt);
        changed |= self.animation.tick(now, dt);
        changed |= self.tracks.tick(now, dt);
        if let Some(modal) = self.modal_mut() {
            changed |= modal.tick(now, dt);
            if modal.finished() {
                self.modal = None;
                changed = true;
            }
        }
        if self.modal().is_none() {
            if let Some(toast) = &mut self.toast {
                changed |= toast.tick(now, dt);
                if toast.finished() {
                    self.toast = None;
                    changed = true;
                }
            }
        }
        changed
    }

    fn page(&mut self, viewport: Size2) -> View<M> {
        let height = viewport.height;
        let snapshot = ViewSnapshot {
            size: viewport,
            theme_mode: self.theme.mode,
            accent: self.theme.accent,
            dark: !self.theme.wants_light(),
            dpi: self.dpi,
        };
        let mut view = self
            .tracks
            .build(snapshot, |ctx| (self.app.view)(&self.app.state, ctx));
        // Fill short windows so centering and flex spacers work. Taller
        // content keeps its natural height and scrolls as a single page.
        if view.style.height == Dimension::Auto {
            let min = match view.style.min_height {
                Dimension::Px(h) => h,
                Dimension::Percent(p) => height * p / 100.0,
                Dimension::Auto => 0.0,
            };
            view = view.min_height(height.max(min));
        }
        view
    }

    fn snapshot(
        &self,
        viewport: Size2,
        elapsed: std::time::Duration,
    ) -> crate::debug::DebugSnapshot<'_> {
        let nodes = self.accessibility();
        let (hovered, overlay) = if let Some(modal) = self.modal() {
            (modal.core.hovered(), modal.active_count())
        } else {
            (
                self.ui.hovered(),
                usize::from(self.toast.as_ref().is_some_and(Toast::moving)),
            )
        };
        crate::debug::DebugSnapshot {
            nodes,
            viewport,
            elapsed,
            dpi: self.dpi,
            hovered,
            active_animations: overlay
                + self.ui.active_animations()
                + self.tracks.active_count()
                + self.animation.active_count(),
            issues: crate::debug::inspect(nodes, viewport),
        }
    }

    fn prepare_headless(&mut self, viewport: Size2, meter: &dyn crate::ui::TextMeasure) {
        let page = self.page(viewport);
        self.ui.prepare_scrolled(&page, viewport, meter);
        if let Some(modal) = self.modal_mut() {
            modal.prepare(viewport, meter);
        } else if let Some(status) = self.toast.as_ref().and_then(|t| t.status(viewport)) {
            self.ui.accessibility.push(status);
        }
    }
}

impl<S, M, V, U> Scene for AppScene<S, M, V, U>
where
    M: Clone + 'static,
    V: Fn(&S, &mut ViewContext<'_>) -> View<M>,
    U: FnMut(&mut S, M, &mut Context<M>),
{
    fn title(&self) -> &str {
        &self.app.options.title
    }
    fn class_name(&self) -> &str {
        "NingoraApp"
    }
    fn design_size(&self) -> (f32, f32) {
        let (w, h) = self.app.options.size;
        (w as f32, h as f32)
    }
    fn min_size(&self) -> (f32, f32) {
        let (w, h) = self.app.options.min_size;
        (w as f32, h as f32)
    }
    fn preferred_dpi(&self) -> Option<u32> {
        self.preview_dpi
    }
    fn attach(&mut self, hwnd: isize) {
        self.ctx.hwnd = hwnd;
        self.theme.snap(&mut self.animation);
    }
    fn needs_flush(&self) -> bool {
        self.window.title
            || self.window.close
            || self.window.minimize
            || self.window.redraw
            || !self.pending_windows.is_empty()
    }
    fn flush(&mut self) {
        let changes = std::mem::take(&mut self.window);
        crate::frame::window_commands(
            self.ctx.hwnd,
            changes.title.then(|| self.title()),
            changes.minimize,
            changes.close,
        );
        let windows = std::mem::take(&mut self.pending_windows);
        if self.ctx.hwnd != 0 {
            for scene in windows {
                let _opened = crate::frame::open_scene(scene);
            }
        }
    }
    fn idle(&mut self) -> bool {
        let changed = self.receive();
        changed
            || (self.modal().is_none()
                && self
                    .toast
                    .as_mut()
                    .is_some_and(|toast| toast.expire(Instant::now())))
    }
    // The host provides pointer coordinates and client dimensions in DIP.
    fn set_dpi(&mut self, dpi: u32) {
        self.dpi = dpi;
    }
    fn set_system_light(&mut self, light: bool) {
        self.theme.system_light = light;
        self.theme.sync(&mut self.animation);
    }
    fn set_system_contrast(&mut self, contrast: Option<Palette>) {
        if self.theme.set_system_contrast(contrast) {
            self.theme.snap(&mut self.animation);
        }
    }
    fn theme_tokens(&self) -> Option<&ThemeTokens> {
        Some(&self.app.options.tokens)
    }
    #[cfg(feature = "backdrop")]
    fn backdrop(&self) -> crate::frame::Backdrop {
        self.app.options.backdrop
    }
    fn dark_caption(&self) -> bool {
        self.theme
            .palette_with(
                &self.animation,
                self.app.options.tokens.dark_palette,
                self.app.options.tokens.light_palette,
            )
            .dark
    }
    fn frame(&mut self, dt: f32) -> bool {
        self.advance(Instant::now(), dt)
    }
    fn wants_frames(&self) -> bool {
        self.ui.wants_frames()
            || self.animation.moving()
            || self.tracks.moving()
            || self.modal().map_or_else(
                || self.toast.as_ref().is_some_and(Toast::moving),
                Modal::moving,
            )
    }
    fn hand_cursor(&self) -> bool {
        if let Some(modal) = self.modal() {
            return !modal.closing() && modal.core.hovered_interactive();
        }
        self.ui.hovered_interactive() && !self.ui.hovered_text()
    }
    fn text_cursor(&self) -> bool {
        self.modal().is_none() && self.ui.hovered_text()
    }
    fn pointer_move(&mut self, x: f32, y: f32) -> bool {
        if let Some(modal) = self.modal_mut() {
            if modal.closing() {
                return false;
            }
            let before = modal.core.hovered();
            modal.core.pointer_move(x, y);
            return modal.core.hovered() != before;
        }
        let before = self.ui.hovered();
        self.ui.pointer_move(x, y);
        self.dispatch(before != self.ui.hovered() || self.ui.has_text_focus())
    }
    fn pointer_leave(&mut self) {
        if let Some(modal) = self.modal_mut() {
            modal.core.pointer_leave();
        } else {
            self.ui.pointer_leave();
        }
    }
    fn pointer_down(&mut self, x: f32, y: f32) -> bool {
        if let Some(modal) = self.modal_mut() {
            if !modal.closing() {
                modal.core.pointer_down(x, y);
            }
            return true;
        }
        self.ui.pointer_down(x, y);
        self.dispatch(true)
    }
    fn pointer_up(&mut self, x: f32, y: f32) -> bool {
        if let Some(modal) = self.modal_mut() {
            if !modal.closing() {
                modal.core.pointer_up(x, y);
            }
            return self.dispatch(true);
        }
        self.ui.pointer_up(x, y);
        self.dispatch(true)
    }
    fn wheel(&mut self, delta: i32) {
        if let Some(modal) = self.modal_mut() {
            modal.core.wheel(delta, 48.0);
        } else {
            self.ui.wheel(delta, 48.0);
        }
    }
    fn key(&mut self, vk: u16, shift: bool) -> bool {
        self.key_with_modifiers(vk, shift, false)
    }
    fn key_with_modifiers(&mut self, vk: u16, shift: bool, ctrl: bool) -> bool {
        if self.app.options.debug && vk == 0x71 && !ctrl && !shift {
            self.inspector = !self.inspector;
            return true;
        }
        if let Some(modal) = self.modal_mut() {
            if modal.closing() {
                return true;
            }
            if vk == 0x1b {
                if let Some(msg) = modal.finish(Choice::Cancel) {
                    self.update(msg);
                }
                return true;
            }
            if matches!(vk, 0x25..=0x28) {
                modal.core.key(9, vk <= 0x26);
            } else {
                modal.core.key_with_modifiers(vk, shift, ctrl);
            }
            return self.dispatch(true);
        }
        let handled = self.ui.key_with_modifiers(vk, shift, ctrl);
        self.dispatch(handled)
    }
    fn insert_char(&mut self, ch: char) -> bool {
        if self.modal().is_some() {
            return true;
        }
        let handled = self.ui.insert_char(ch);
        self.dispatch(handled)
    }
    fn ime_caret(&self) -> Option<Rect> {
        if self.modal().is_some() {
            return None;
        }
        self.ui.text_caret()
    }
    fn inline_ime(&self) -> bool {
        self.modal().is_none() && self.ui.inline_ime()
    }
    fn ime_preedit(&mut self, text: &str, cursor: usize) -> bool {
        self.modal().is_none() && self.ui.ime_preedit(text, cursor)
    }
    fn ime_commit(&mut self, text: &str) -> bool {
        if self.modal().is_some() {
            return false;
        }
        let handled = self.ui.ime_commit(text);
        self.dispatch(handled)
    }
    fn accessibility(&self) -> &[AccessibilityNode] {
        if let Some(modal) = self.modal() {
            return modal.core.accessibility();
        }
        self.ui.accessibility()
    }
    fn accessibility_action(&mut self, node: u64, action: &AccessibilityAction) -> bool {
        if let Some(modal) = self.modal_mut() {
            if modal.closing() {
                return false;
            }
            let handled = modal.core.accessibility_action(node, action.clone());
            return self.dispatch(handled);
        }
        let handled = self.ui.accessibility_action(node, action.clone());
        self.dispatch(handled)
    }
    fn mouse_down(&mut self, button: MouseButton, x: f32, y: f32) -> bool {
        if self.modal().is_some() {
            return matches!(button, MouseButton::Left) && self.pointer_down(x, y);
        }
        match button {
            MouseButton::Left => self.pointer_down(x, y),
            MouseButton::Right => {
                let handled = self.ui.right_click(x, y);
                self.dispatch(handled)
            }
            MouseButton::Middle => false,
        }
    }
    fn double_click(&mut self, button: MouseButton, x: f32, y: f32) -> bool {
        if self.modal().is_some() || !matches!(button, MouseButton::Left) {
            return false;
        }
        let handled = self.ui.double_click(x, y);
        self.dispatch(handled)
    }
    fn key_input(&mut self, vk: u16, modifiers: Modifiers) -> bool {
        if self.key_with_modifiers(vk, modifiers.shift, modifiers.ctrl) {
            return true;
        }
        if self.modal().is_none() {
            if let Some(handler) = &self.on_key {
                if let Some(msg) = handler(vk, modifiers) {
                    self.update(msg);
                    return true;
                }
            }
        }
        false
    }
    #[cfg(feature = "file-drop")]
    fn accepts_file_drop(&self) -> bool {
        self.on_drop_files.is_some()
    }
    #[cfg(feature = "file-drop")]
    fn files_dropped(&mut self, paths: Vec<PathBuf>) -> bool {
        let Some(handler) = &self.on_drop_files else {
            return false;
        };
        if let Some(msg) = handler(paths) {
            self.update(msg);
            return true;
        }
        false
    }
    fn paint(&mut self, target: &ID2D1HwndRenderTarget, fonts: &Fonts, w: f32, h: f32) {
        let start = self.inspector.then(Instant::now);
        let palette = self.theme.palette_with(
            &self.animation,
            self.app.options.tokens.dark_palette,
            self.app.options.tokens.light_palette,
        );
        paint::clear(target, palette.bg);
        let viewport = Size2::new(w, h);
        let view = self.page(viewport);
        self.ui
            .paint_scrolled_at(&view, target, fonts, palette, viewport, 0.0, 0.0);
        if let Some(modal) = self.modal_mut() {
            modal.paint(target, fonts, palette, viewport);
        } else if let Some(toast) = &self.toast {
            if let Some(status) = toast.paint(target, fonts, palette, viewport) {
                self.ui.accessibility.push(status);
            }
        }
        if let Some(start) = start {
            self.snapshot(viewport, start.elapsed())
                .draw(target, fonts, palette);
        }
    }
}
