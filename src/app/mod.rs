//! Single-window application builder on top of the shared scene host.
mod context;
mod motion;
mod overlay;
mod scene;
mod tasks;

pub use context::{Context, Dialog};
pub use motion::ViewContext;
pub use scene::testing;
pub use tasks::AppSender;

use crate::interact::Modifiers;
use crate::ui::{Size2, View};
use crate::{frame, ThemeMode, ThemeTokens, ACCENTS};
use std::any::Any;
#[cfg(feature = "file-drop")]
use std::path::PathBuf;

/// A state value, a view function and a message handler on the UI thread.
/// Configure the view before the handler so its message type is inferred.
///
/// ```no_run
/// use ningora::prelude::*;
///
/// fn main() -> ningora::Result<()> {
///     App::new("Counter", 0)
///         .size(400, 280)
///         .view(|n| col![View::title(n.to_string()), View::button("+1", 1)])
///         .update(|n, delta: i32| *n += delta)
///         .run()
/// }
/// ```
pub struct App<S, V = (), U = ()> {
    options: Options,
    state: S,
    view: V,
    update: U,
}

type Build<S, M> = Box<dyn Fn(&S, &mut ViewContext<'_>) -> View<M>>;
type Update<S, M> = Box<dyn FnMut(&mut S, M, &mut Context<M>)>;

/// A named return type for a shared application factory. See [`App::boxed`].
pub type BoxedApp<S, M> = App<S, Build<S, M>, Update<S, M>>;

pub(super) type KeyHandler<M> = Box<dyn Fn(u16, Modifiers) -> Option<M>>;
#[cfg(feature = "file-drop")]
pub(super) type DropHandler<M> = Box<dyn Fn(Vec<PathBuf>) -> Option<M>>;

struct Options {
    title: String,
    size: (u32, u32),
    min_size: (u32, u32),
    mode: ThemeMode,
    accent: [u8; 3],
    tokens: ThemeTokens,
    #[cfg(feature = "backdrop")]
    backdrop: frame::Backdrop,
    debug: bool,
    on_key: Option<Box<dyn Any>>,
    #[cfg(feature = "file-drop")]
    on_drop_files: Option<Box<dyn Any>>,
}

impl<S> App<S> {
    /// Defaults to an 800 × 600 DIP client area with the system theme.
    pub fn new(title: impl Into<String>, state: S) -> Self {
        Self {
            options: Options {
                title: title.into(),
                size: (800, 600),
                min_size: (240, 160),
                mode: ThemeMode::System,
                accent: ACCENTS[0].0,
                tokens: ThemeTokens::default(),
                #[cfg(feature = "backdrop")]
                backdrop: frame::Backdrop::None,
                debug: false,
                on_key: None,
                #[cfg(feature = "file-drop")]
                on_drop_files: None,
            },
            state,
            view: (),
            update: (),
        }
    }

    /// Build the current view from state. Called during painting, including
    /// animation frames, so keep this function free of side effects.
    pub fn view<M>(
        self,
        view: impl Fn(&S) -> View<M>,
    ) -> App<S, impl Fn(&S, &mut ViewContext<'_>) -> View<M>> {
        self.view_with_size(move |state, _| view(state))
    }

    /// Build a responsive page using the current client size in logical DIP.
    /// For a local breakpoint inside a card, see [`View::stack_below`].
    pub fn view_with_size<M>(
        self,
        view: impl Fn(&S, Size2) -> View<M>,
    ) -> App<S, impl Fn(&S, &mut ViewContext<'_>) -> View<M>> {
        self.view_with(move |state, ctx| view(state, ctx.size()))
    }

    /// Build the page with access to the viewport and named animation tracks.
    pub fn view_with<M, V: Fn(&S, &mut ViewContext<'_>) -> View<M>>(self, view: V) -> App<S, V> {
        App {
            options: self.options,
            state: self.state,
            view,
            update: (),
        }
    }
}

impl<S, M, V: Fn(&S, &mut ViewContext<'_>) -> View<M>> App<S, V> {
    /// Handle each control message in input order, before the next paint.
    pub fn update(
        self,
        mut update: impl FnMut(&mut S, M),
    ) -> App<S, V, impl FnMut(&mut S, M, &mut Context<M>)> {
        self.update_with(move |state, message, _| update(state, message))
    }

    /// Handle messages with access to UI commands and background work.
    pub fn update_with<U: FnMut(&mut S, M, &mut Context<M>)>(self, update: U) -> App<S, V, U> {
        App {
            options: self.options,
            state: self.state,
            view: self.view,
            update,
        }
    }
}

impl<S, V, U> App<S, V, U> {
    /// Enable the layout inspector. F2 toggles the overlay in this window.
    pub fn debug(mut self, enabled: bool) -> Self {
        self.options.debug = enabled;
        self
    }

    /// Initial client size in logical DIP units.
    pub fn size(mut self, width: u32, height: u32) -> Self {
        self.options.size = (width, height);
        self
    }

    /// Minimum outer window size in DIP, following [`frame::Scene::min_size`].
    pub fn min_size(mut self, width: u32, height: u32) -> Self {
        self.options.min_size = (width, height);
        self
    }

    /// Windows high contrast takes priority over this preference.
    pub fn theme(mut self, mode: ThemeMode) -> Self {
        self.options.mode = mode;
        self
    }

    /// Set the RGB accent used by the window's theme.
    pub fn accent(mut self, color: [u8; 3]) -> Self {
        self.options.accent = color;
        self
    }

    /// Customize typography and optional dark/light palette overrides.
    pub fn tokens(mut self, tokens: ThemeTokens) -> Self {
        self.options.tokens = tokens;
        self
    }

    /// Select an optional Windows 11 DWM backdrop material (`backdrop` feature).
    #[cfg(feature = "backdrop")]
    pub fn backdrop(mut self, backdrop: frame::Backdrop) -> Self {
        self.options.backdrop = backdrop;
        self
    }

    /// Register a global keyboard shortcut handler invoked for unhandled keys.
    pub fn on_key<M: 'static>(
        mut self,
        handler: impl Fn(u16, Modifiers) -> Option<M> + 'static,
    ) -> Self {
        let boxed: KeyHandler<M> = Box::new(handler);
        self.options.on_key = Some(Box::new(boxed));
        self
    }

    /// Enable OS file drag-and-drop and emit a message with dropped paths (`file-drop` feature).
    #[cfg(feature = "file-drop")]
    pub fn on_drop_files<M: 'static>(
        mut self,
        handler: impl Fn(Vec<PathBuf>) -> Option<M> + 'static,
    ) -> Self {
        let boxed: DropHandler<M> = Box::new(handler);
        self.options.on_drop_files = Some(Box::new(boxed));
        self
    }
}

impl<S, M, V, U> App<S, V, U>
where
    S: 'static,
    M: Clone + 'static,
    V: Fn(&S, &mut ViewContext<'_>) -> View<M> + 'static,
    U: FnMut(&mut S, M, &mut Context<M>) + 'static,
{
    /// Open one window and run the calling thread's message loop until close.
    pub fn run(self) -> crate::Result<()> {
        frame::run_scene(self.into_scene())
    }

    /// Convert this application into a [`frame::Scene`] suitable for
    /// [`Context::open_window`] or [`frame::open_scene`].
    pub fn into_scene(self) -> Box<dyn frame::Scene> {
        Box::new(scene::AppScene::new(self))
    }

    /// Drive the same view and update callbacks without creating a window.
    pub fn test(self) -> testing::TestApp<S, M> {
        testing::TestApp::from_app(self.boxed())
    }

    /// Erase closure types when returning the builder from a function.
    pub fn boxed(self) -> BoxedApp<S, M> {
        App {
            options: self.options,
            state: self.state,
            view: Box::new(self.view),
            update: Box::new(self.update),
        }
    }
}
