use super::tasks::Tasks;
use crate::ThemeMode;
use std::future::Future;
use std::time::Duration;

/// A two-button modal. Each action can emit one application message.
pub struct Dialog<M> {
    // Keep Command<M> and the shared event loop well-typed, but make the
    // dialog payload impossible to construct without the feature.
    #[cfg(not(feature = "dialog"))]
    _unavailable: std::convert::Infallible,
    #[cfg_attr(not(feature = "dialog"), allow(dead_code))]
    pub(super) title: String,
    #[cfg_attr(not(feature = "dialog"), allow(dead_code))]
    pub(super) description: String,
    #[cfg_attr(not(feature = "dialog"), allow(dead_code))]
    pub(super) confirm: (String, Option<M>),
    #[cfg_attr(not(feature = "dialog"), allow(dead_code))]
    pub(super) cancel: (String, Option<M>),
    #[cfg_attr(not(feature = "dialog"), allow(dead_code))]
    pub(super) danger: bool,
}

#[cfg(feature = "dialog")]
impl<M> Dialog<M> {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            description: String::new(),
            confirm: ("OK".into(), None),
            cancel: ("Cancel".into(), None),
            danger: false,
        }
    }
    pub fn description(mut self, text: impl Into<String>) -> Self {
        self.description = text.into();
        self
    }
    pub fn confirm(mut self, label: impl Into<String>, message: M) -> Self {
        self.confirm = (label.into(), Some(message));
        self
    }
    pub fn cancel(mut self, label: impl Into<String>, message: M) -> Self {
        self.cancel = (label.into(), Some(message));
        self
    }
    /// Override the Cancel button label without attaching a message.
    pub fn cancel_label(mut self, label: impl Into<String>) -> Self {
        self.cancel.0 = label.into();
        self
    }
    /// Use danger styling and give Cancel initial focus.
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }
}

pub(super) enum Command<M> {
    Title(String),
    Minimize,
    Close,
    Redraw,
    Theme(ThemeMode),
    Accent([u8; 3]),
    Focus(String),
    Scroll(String),
    Toast(String, Duration),
    #[cfg_attr(not(feature = "dialog"), allow(dead_code))]
    Dialog(Dialog<M>),
    #[cfg(feature = "backdrop")]
    Backdrop(crate::frame::Backdrop),
    Tokens(crate::ThemeTokens),
    PreviewDpi(Option<u32>),
    OpenWindow(Box<dyn crate::frame::Scene>),
}

/// UI commands available during [`super::App::update_with`].
/// Commands are applied after the callback returns.
pub struct Context<M> {
    pub(super) commands: Vec<Command<M>>,
    pub(super) hwnd: isize,
    pub(super) tasks: Tasks<M>,
}

impl<M> Context<M> {
    pub(super) fn new() -> Self {
        Self {
            commands: Vec::new(),
            hwnd: 0,
            tasks: Tasks::new(),
        }
    }
    pub fn set_title(&mut self, title: impl Into<String>) {
        self.commands.push(Command::Title(title.into()));
    }
    pub fn minimize(&mut self) {
        self.commands.push(Command::Minimize);
    }
    pub fn close(&mut self) {
        self.commands.push(Command::Close);
    }
    pub fn request_redraw(&mut self) {
        self.commands.push(Command::Redraw);
    }
    pub fn set_theme(&mut self, mode: ThemeMode) {
        self.commands.push(Command::Theme(mode));
    }
    pub fn set_accent(&mut self, accent: [u8; 3]) {
        self.commands.push(Command::Accent(accent));
    }
    /// Focus an enabled control in the next layout, revealing it if needed.
    pub fn focus(&mut self, key: impl Into<String>) {
        self.commands.push(Command::Focus(key.into()));
    }
    /// Reveal a keyed view without changing keyboard focus.
    pub fn scroll_to(&mut self, key: impl Into<String>) {
        self.commands.push(Command::Scroll(key.into()));
    }
    /// Show a status for three seconds. New status messages replace old ones.
    pub fn toast(&mut self, text: impl Into<String>) {
        self.toast_for(text, Duration::from_secs(3));
    }
    pub fn toast_for(&mut self, text: impl Into<String>, duration: Duration) {
        self.commands.push(Command::Toast(text.into(), duration));
    }
    /// Show a modal confirmation (requires the default `dialog` feature).
    #[cfg(feature = "dialog")]
    pub fn dialog(&mut self, dialog: Dialog<M>) {
        self.commands.push(Command::Dialog(dialog));
    }
    /// Update the window's Windows 11 DWM backdrop material at runtime (`backdrop` feature).
    #[cfg(feature = "backdrop")]
    pub fn set_backdrop(&mut self, backdrop: crate::frame::Backdrop) {
        self.commands.push(Command::Backdrop(backdrop));
    }
    /// Update typography and optional dark/light palette overrides at runtime.
    pub fn set_tokens(&mut self, tokens: crate::ThemeTokens) {
        self.commands.push(Command::Tokens(tokens));
    }
    /// Override the window's effective DPI for live preview (`None` follows monitor DPI).
    pub fn set_preview_dpi(&mut self, dpi: Option<u32>) {
        self.commands.push(Command::PreviewDpi(dpi));
    }
    /// Return a cloneable sender handle for child windows or background threads.
    pub fn sender(&self) -> super::tasks::AppSender<M> {
        self.tasks.sender(self.hwnd)
    }
    /// Open an additional window sharing this UI thread's message pump.
    pub fn open_window(&mut self, scene: Box<dyn crate::frame::Scene>) {
        self.commands.push(Command::OpenWindow(scene));
    }
}

impl<M: Send + 'static> Context<M> {
    /// Run blocking work on a dedicated thread. The returned message is
    /// delivered on the UI thread if the window is still alive.
    pub fn spawn(&self, job: impl FnOnce() -> M + Send + 'static) -> std::io::Result<()> {
        self.spawn_async(async move { job() })
    }

    /// Open a native Windows file-open dialog on a worker thread (`file-dialog` feature).
    #[cfg(feature = "file-dialog")]
    pub fn open_file(
        &self,
        title: impl Into<String>,
        filters: Vec<(String, String)>,
        on_pick: impl FnOnce(Option<std::path::PathBuf>) -> M + Send + 'static,
    ) -> std::io::Result<()> {
        let hwnd = self.hwnd;
        let title = title.into();
        self.spawn(move || {
            let borrowed: Vec<(&str, &str)> = filters
                .iter()
                .map(|(a, b)| (a.as_str(), b.as_str()))
                .collect();
            on_pick(crate::file_dialog::open_file(hwnd, &title, &borrowed))
        })
    }

    /// Open a native Windows file-save dialog on a worker thread (`file-dialog` feature).
    #[cfg(feature = "file-dialog")]
    pub fn save_file(
        &self,
        title: impl Into<String>,
        default_name: impl Into<String>,
        filters: Vec<(String, String)>,
        on_pick: impl FnOnce(Option<std::path::PathBuf>) -> M + Send + 'static,
    ) -> std::io::Result<()> {
        let hwnd = self.hwnd;
        let title = title.into();
        let default_name = default_name.into();
        self.spawn(move || {
            let borrowed: Vec<(&str, &str)> = filters
                .iter()
                .map(|(a, b)| (a.as_str(), b.as_str()))
                .collect();
            on_pick(crate::file_dialog::save_file(
                hwnd,
                &title,
                &default_name,
                &borrowed,
            ))
        })
    }

    /// Open a native Windows folder-picker dialog on a worker thread (`file-dialog` feature).
    #[cfg(feature = "file-dialog")]
    pub fn pick_folder(
        &self,
        title: impl Into<String>,
        on_pick: impl FnOnce(Option<std::path::PathBuf>) -> M + Send + 'static,
    ) -> std::io::Result<()> {
        let hwnd = self.hwnd;
        let title = title.into();
        self.spawn(move || on_pick(crate::file_dialog::pick_folder(hwnd, &title)))
    }

    /// Run a self-contained future on a background thread. No async I/O
    /// runtime is installed. Pending futures are woken and dropped on close.
    pub fn spawn_async(
        &self,
        future: impl Future<Output = M> + Send + 'static,
    ) -> std::io::Result<()> {
        self.tasks.start(self.hwnd, future)
    }
}
