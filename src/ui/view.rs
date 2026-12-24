//! Ergonomic value-style builders for a declarative view tree.
//!
//! Views are cheap to rebuild every frame: they only describe what the current
//! state should look like. Layout and interaction state live in `Ui`.

mod composites;

use super::layout::{
    Align, Dimension, Direction, FontRole, GridColumns, Justify, LayoutElement, Size2, Style,
    TextMeasure, TextRequest,
};
use super::AccessibilityRole;
use crate::geom::Rect;
use crate::interact::{CheckMark, Role, Visual};
use std::rc::Rc;

/// Build a row of views in source order. Accepts a trailing comma.
#[macro_export]
macro_rules! row {
    ($($child:expr),* $(,)?) => {
        $crate::ui::View::row()$(.child($child))*
    };
}

/// Build a column of views in source order. Accepts a trailing comma.
#[macro_export]
macro_rules! column {
    ($($child:expr),* $(,)?) => {
        $crate::ui::View::column()$(.child($child))*
    };
}

pub(super) type CustomRender = Rc<dyn for<'a> Fn(&mut crate::widgets::Paint<'a>, Rect, Visual)>;
#[cfg(feature = "virtual-list")]
pub(super) type VirtualRowBuilder<M> = Rc<dyn Fn(usize) -> View<M>>;

/// Semantic colour tone for [`View::badge`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadgeTone {
    Neutral,
    Accent,
    Success,
    Warn,
    Danger,
}

/// Horizontal alignment for declarative text nodes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextAlign {
    #[default]
    Start,
    Center,
    End,
}

/// How [`View::image`] scales its pixels inside the allocated rectangle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageFit {
    /// Preserve aspect ratio and letterbox inside the box.
    Contain,
    /// Preserve aspect ratio and crop evenly to fill the entire box.
    Cover,
    /// Stretch to fill the entire box.
    Fill,
}

/// Shared RGBA bitmap payload for [`View::image`].
#[derive(Clone, Debug)]
pub struct ImageData {
    key: u64,
    width: u32,
    height: u32,
    rgba: Rc<[u8]>,
}

impl ImageData {
    /// Build image data from straight RGBA bytes. Returns `None` if dimensions
    /// are zero or `rgba.len() != width * height * 4`.
    pub fn from_rgba(width: u32, height: u32, rgba: impl Into<Vec<u8>>) -> Option<Self> {
        let expected = usize::try_from(width)
            .ok()?
            .checked_mul(usize::try_from(height).ok()?)?
            .checked_mul(4)?;
        let bytes = rgba.into();
        if width == 0 || height == 0 || bytes.len() != expected {
            return None;
        }
        let mut hash = 0xcbf2_9ce4_8422_2325_u64;
        for byte in width
            .to_le_bytes()
            .into_iter()
            .chain(height.to_le_bytes())
            .chain(bytes.iter().copied())
        {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        Some(Self {
            key: if hash == 0 { 1 } else { hash },
            width,
            height,
            rgba: Rc::from(bytes),
        })
    }

    pub const fn key(&self) -> u64 {
        self.key
    }
    pub const fn width(&self) -> u32 {
        self.width
    }
    pub const fn height(&self) -> u32 {
        self.height
    }
    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }
}

/// What a node paints. Text roles map to the existing DirectWrite fonts;
/// controls delegate to the established immediate-mode widgets.
pub(crate) enum NodeKind<M> {
    Container,
    Card,
    Progress(Option<f32>),
    Text {
        text: String,
        role: FontRole,
        tint: Option<BadgeTone>,
        align: TextAlign,
    },
    Button {
        label: String,
        role: Role,
        semantic: AccessibilityRole,
        action: Option<Rc<M>>,
    },
    Checkbox {
        mark: CheckMark,
        label: String,
        action: Option<Rc<M>>,
    },
    Radio {
        selected: bool,
        label: String,
        action: Option<Rc<M>>,
    },
    Badge {
        label: String,
        tone: BadgeTone,
    },
    Image {
        data: ImageData,
        fit: ImageFit,
    },
    Popover {
        open: bool,
        dismiss: Option<Rc<M>>,
        content: Option<Box<View<M>>>,
    },
    #[cfg(feature = "dialog")]
    Modal {
        open: bool,
        dismiss: Option<Rc<M>>,
        content: Option<Box<View<M>>>,
    },
    ScrollArea,
    #[cfg(feature = "virtual-list")]
    VirtualList {
        count: usize,
        item_height: f32,
        render_row: VirtualRowBuilder<M>,
    },
    SwitchRow {
        value: bool,
        action: Option<Rc<M>>,
    },
    Switch {
        value: bool,
        action: Option<Rc<M>>,
    },
    Slider {
        value: f32,
        on_change: Option<Rc<dyn Fn(f32) -> M>>,
    },
    TextInput {
        value: String,
        placeholder: String,
        filter: TextFilter,
        on_change: Option<Rc<dyn Fn(String) -> M>>,
    },
    #[cfg(feature = "text-area")]
    TextArea {
        value: String,
        placeholder: String,
        on_change: Option<Rc<dyn Fn(String) -> M>>,
    },
    Swatch {
        color: [u8; 3],
    },
    ColorChoice {
        color: [u8; 3],
        selected: bool,
        action: Option<Rc<M>>,
    },
    /// An application-painted leaf. Ui owns its box, hit testing and visual
    /// animation; the callback draws the product-specific content inside it.
    Custom {
        render: CustomRender,
        action: Option<Rc<M>>,
    },
    Divider {
        vertical: bool,
    },
}

/// Input restriction for a single-line field. It shapes the value before the
/// application receives `on_change`; the library only knows text syntax.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextFilter {
    Any,
    Digits,
    HexColor,
}

impl TextFilter {
    pub(crate) fn accepts(self, ch: char) -> bool {
        match self {
            Self::Any => !ch.is_control(),
            Self::Digits => ch.is_ascii_digit(),
            Self::HexColor => ch.is_ascii_hexdigit(),
        }
    }

    pub(crate) fn clean(self, value: &str) -> String {
        value.chars().filter(|ch| self.accepts(*ch)).collect()
    }
}

/// A declarative node. `M` is the application's own message type: the layout
/// library never interprets it. Slider callbacks receive the new 0..1 value.
pub struct View<M> {
    pub(crate) style: Style,
    pub(crate) opacity: f32,
    pub(crate) offset_y: f32,
    stack_threshold: Option<f32>,
    pub(crate) kind: NodeKind<M>,
    pub(crate) key: Option<String>,
    pub(crate) disabled: bool,
    pub(crate) accessible_name: Option<String>,
    pub(crate) accessible_description: Option<String>,
    pub(crate) accessible_selected: Option<bool>,
    pub(crate) tooltip: Option<String>,
    pub(crate) context_menu: Option<Rc<M>>,
    pub(crate) double_click: Option<Rc<M>>,
    pub(crate) click: Option<Rc<M>>,
    pub(crate) children: Vec<View<M>>,
}

impl<M> View<M> {
    fn new(kind: NodeKind<M>, style: Style) -> Self {
        Self {
            style,
            opacity: 1.0,
            offset_y: 0.0,
            stack_threshold: None,
            kind,
            key: None,
            disabled: false,
            accessible_name: None,
            accessible_description: None,
            accessible_selected: None,
            tooltip: None,
            context_menu: None,
            double_click: None,
            click: None,
            children: Vec::new(),
        }
    }

    pub fn column() -> Self {
        Self::new(NodeKind::Container, Style::column())
    }
    pub fn row() -> Self {
        Self::new(NodeKind::Container, Style::row())
    }
    /// Horizontal row that wraps children onto additional lines when needed.
    pub fn wrap_row() -> Self {
        Self::row().wrap(true)
    }
    /// Equal-width multi-column grid container.
    pub fn grid(columns: usize) -> Self {
        Self::new(
            NodeKind::Container,
            Style::column().grid(GridColumns::Fixed(columns.max(1))),
        )
    }
    /// Responsive grid that fits as many columns of at least `min_col_width` DIP as possible.
    pub fn auto_grid(min_col_width: f32) -> Self {
        Self::new(
            NodeKind::Container,
            Style::column().grid(GridColumns::AutoFill(min_col_width.max(1.0))),
        )
    }
    /// Independent vertical scroll viewport. Set a height, max height, or `grow(1.0)`.
    pub fn scroll_area(content: Self) -> Self {
        let mut node = Self::new(NodeKind::ScrollArea, Style::column());
        node.children.push(content);
        node
    }
    /// Virtualized vertical list. Only rows overlapping the visible viewport
    /// (plus a small overscan buffer) are built, laid out, and painted.
    #[cfg(feature = "virtual-list")]
    pub fn virtual_list(
        count: usize,
        item_height: f32,
        render_row: impl Fn(usize) -> View<M> + 'static,
    ) -> Self {
        let item_height = if item_height.is_finite() {
            item_height.max(1.0)
        } else {
            32.0
        };
        Self::new(
            NodeKind::VirtualList {
                count,
                item_height,
                render_row: Rc::new(render_row),
            },
            Style::column(),
        )
    }

    /// Virtualized vertical list built from a shared slice without manual indexing.
    #[cfg(feature = "virtual-list")]
    pub fn virtual_list_from<T: 'static>(
        items: impl Into<Rc<[T]>>,
        item_height: f32,
        render_row: impl Fn(usize, &T) -> View<M> + 'static,
    ) -> Self {
        let items: Rc<[T]> = items.into();
        let count = items.len();
        Self::virtual_list(count, item_height, move |i| {
            items
                .get(i)
                .map_or_else(Self::column, |item| render_row(i, item))
        })
    }

    /// Prefix every explicit `.key(...)` inside `view` with `"{prefix}."` to
    /// avoid key collisions across reusable subtrees.
    pub fn scope(prefix: &str, view: Self) -> Self {
        view.scoped(prefix)
    }

    /// Prefix every explicit `.key(...)` inside this subtree with `"{prefix}."`.
    pub fn scoped(mut self, prefix: &str) -> Self {
        if prefix.is_empty() {
            return self;
        }
        self.prefix_keys(prefix);
        self
    }

    fn prefix_keys(&mut self, prefix: &str) {
        if let Some(key) = &mut self.key {
            *key = format!("{prefix}.{key}");
        }
        match &mut self.kind {
            NodeKind::Popover {
                content: Some(content),
                ..
            } => content.prefix_keys(prefix),
            #[cfg(feature = "dialog")]
            NodeKind::Modal {
                content: Some(content),
                ..
            } => content.prefix_keys(prefix),
            _ => {}
        }
        for child in &mut self.children {
            child.prefix_keys(prefix);
        }
    }

    /// Composite the subtree as one layer. Zero hides the subtree from
    /// input and accessibility while retaining its layout space.
    pub fn opacity(mut self, value: f32) -> Self {
        self.opacity = if value.is_finite() {
            value.clamp(0.0, 1.0)
        } else {
            1.0
        };
        self
    }

    /// Shift drawing, hit testing and semantic bounds without reflowing siblings.
    pub fn translate_y(mut self, dip: f32) -> Self {
        self.offset_y = if dip.is_finite() { dip } else { 0.0 };
        self
    }

    /// Stack this row vertically when its content width (excluding padding)
    /// falls below the given DIP threshold. Children retain their identities.
    pub fn stack_below(mut self, width: f32) -> Self {
        self.stack_threshold = Some(width.max(0.0));
        self
    }

    /// Take up remaining space along the parent row or column.
    pub fn spacer() -> Self {
        Self::column().grow(1.0)
    }

    /// Reserve a fixed gap along the parent's main axis.
    pub fn space(dip: f32) -> Self {
        Self::column().basis(dip.max(0.0)).shrink(0.0)
    }

    /// Center the child along both axes of this container.
    pub fn center(content: Self) -> Self {
        Self::column()
            .align_items(Align::Center)
            .justify_content(Justify::Center)
            .child(content)
    }

    /// Wrap content in a themed card. Override the default inset with `.padding()`.
    pub fn card(content: Self) -> Self {
        Self::new(NodeKind::Card, Style::column())
            .padding(16.0)
            .child(content)
    }

    /// Body text. Use `.title()`, `.caption()` or `.mono()` for other roles.
    pub fn text(value: impl Into<String>) -> Self {
        Self::new(
            NodeKind::Text {
                text: value.into(),
                role: FontRole::Body,
                tint: None,
                align: TextAlign::Start,
            },
            Style::default(),
        )
    }

    pub fn title(value: impl Into<String>) -> Self {
        Self::text(value).role(FontRole::Title)
    }
    pub fn caption(value: impl Into<String>) -> Self {
        Self::text(value).role(FontRole::Caption)
    }
    pub fn mono(value: impl Into<String>) -> Self {
        Self::text(value).role(FontRole::Mono)
    }

    /// The role controls appearance; the action is emitted as an event on click.
    pub fn button(label: impl Into<String>, action: impl Into<Option<M>>) -> Self {
        let action: Option<M> = action.into();
        Self::new(
            NodeKind::Button {
                label: label.into(),
                role: Role::Subtle,
                semantic: AccessibilityRole::Button,
                action: action.map(Rc::new),
            },
            Style::default(),
        )
    }

    pub fn primary_button(label: impl Into<String>, action: impl Into<Option<M>>) -> Self {
        Self::button(label, action).primary()
    }
    pub fn danger_button(label: impl Into<String>, action: impl Into<Option<M>>) -> Self {
        Self::button(label, action).danger()
    }

    pub fn toggle(value: bool, action: impl Into<Option<M>>) -> Self {
        let action: Option<M> = action.into();
        Self::new(
            NodeKind::Switch {
                value,
                action: action.map(Rc::new),
            },
            Style::default(),
        )
    }

    /// Two-state checkbox with an inline label.
    pub fn checkbox(checked: bool, label: impl Into<String>, action: impl Into<Option<M>>) -> Self {
        Self::checkbox_mark(
            if checked {
                CheckMark::On
            } else {
                CheckMark::Off
            },
            label,
            action,
        )
    }

    /// Checkbox supporting `Off`, `On` and `Mixed` visual and UIA states.
    pub fn checkbox_mark(
        mark: CheckMark,
        label: impl Into<String>,
        action: impl Into<Option<M>>,
    ) -> Self {
        let action: Option<M> = action.into();
        Self::new(
            NodeKind::Checkbox {
                mark,
                label: label.into(),
                action: action.map(Rc::new),
            },
            Style::default(),
        )
    }

    /// Mutually exclusive radio choice with an inline label.
    pub fn radio(selected: bool, label: impl Into<String>, action: impl Into<Option<M>>) -> Self {
        let action: Option<M> = action.into();
        Self::new(
            NodeKind::Radio {
                selected,
                label: label.into(),
                action: action.map(Rc::new),
            },
            Style::default(),
        )
    }

    /// Read-only semantic pill badge.
    pub fn badge(label: impl Into<String>, tone: BadgeTone) -> Self {
        Self::new(
            NodeKind::Badge {
                label: label.into(),
                tone,
            },
            Style::default(),
        )
    }

    /// Display an RGBA bitmap cached by content key. Defaults to `ImageFit::Contain`.
    pub fn image(data: ImageData) -> Self {
        Self::new(
            NodeKind::Image {
                data,
                fit: ImageFit::Contain,
            },
            Style::default(),
        )
    }

    /// Set how an image scales inside its layout rectangle.
    pub fn image_fit(mut self, fit: ImageFit) -> Self {
        if let NodeKind::Image { fit: current, .. } = &mut self.kind {
            *current = fit;
        }
        self
    }

    /// Anchor a floating overlay to `anchor` without shifting sibling layout.
    /// When `open` is true, `content` renders above the page, intercepts pointer
    /// hits, flips above the anchor near the bottom edge, and emits `dismiss`
    /// on Escape or clicking outside.
    pub fn popover(open: bool, dismiss: impl Into<Option<M>>, anchor: Self, content: Self) -> Self {
        let dismiss: Option<M> = dismiss.into();
        let mut node = Self::new(
            NodeKind::Popover {
                open,
                dismiss: dismiss.map(Rc::new),
                content: open.then(|| Box::new(content)),
            },
            Style::column(),
        );
        node.children.push(anchor);
        node
    }

    /// Wrap this page in a reactive modal overlay without altering base layout
    /// spacing. While `open` is true, input, focus and accessibility are trapped
    /// inside `content`. Pressing Escape or clicking the backdrop emits `dismiss`.
    #[cfg(feature = "dialog")]
    pub fn with_modal(self, open: bool, dismiss: impl Into<Option<M>>, content: Self) -> Self {
        let dismiss: Option<M> = dismiss.into();
        let mut node = Self::new(
            NodeKind::Modal {
                open,
                dismiss: dismiss.map(Rc::new),
                content: open.then(|| Box::new(content)),
            },
            Style::column(),
        );
        node.children.push(self);
        node
    }

    /// `on_change` is called with the new 0..1 position during a drag and on arrow keys.
    pub fn slider(value: f32, on_change: impl Fn(f32) -> M + 'static) -> Self {
        let mapped: Rc<dyn Fn(f32) -> M> = Rc::new(on_change);
        Self::new(
            NodeKind::Slider {
                value: value.clamp(0.0, 1.0),
                on_change: Some(mapped),
            },
            Style::default(),
        )
    }

    /// Single-line editable text. `on_change` receives the complete value after
    /// each accepted edit, so the caller keeps the canonical model.
    pub fn text_input(
        value: impl Into<String>,
        placeholder: impl Into<String>,
        on_change: impl Fn(String) -> M + 'static,
    ) -> Self {
        Self::new(
            NodeKind::TextInput {
                value: value.into(),
                placeholder: placeholder.into(),
                filter: TextFilter::Any,
                on_change: Some(Rc::new(on_change)),
            },
            Style::default(),
        )
    }

    #[cfg(feature = "text-area")]
    /// Multiline editable text backed by the library's shared `TextEdit`
    /// state machine: caret, selection, clipboard and its own scrolling.
    /// Requires the default `text-area` feature.
    pub fn text_area(
        value: impl Into<String>,
        placeholder: impl Into<String>,
        on_change: impl Fn(String) -> M + 'static,
    ) -> Self {
        Self::new(
            NodeKind::TextArea {
                value: value.into(),
                placeholder: placeholder.into(),
                on_change: Some(Rc::new(on_change)),
            },
            Style::default(),
        )
    }

    /// Restrict this field to a syntax the widget understands (`Any`, `Digits` or `HexColor`).
    pub fn text_filter(mut self, filter: TextFilter) -> Self {
        if let NodeKind::TextInput {
            filter: current, ..
        } = &mut self.kind
        {
            *current = filter;
        }
        self
    }

    pub fn divider() -> Self {
        Self::new(NodeKind::Divider { vertical: false }, Style::default())
    }

    /// A thin vertical separator line for toolbars and horizontal rows.
    pub fn vertical_divider() -> Self {
        Self::new(NodeKind::Divider { vertical: true }, Style::default())
    }

    /// A small rounded colour sample, useful beside a colour text field.
    pub fn swatch(color: [u8; 3]) -> Self {
        Self::new(NodeKind::Swatch { color }, Style::default())
    }

    /// A selectable accent swatch circle matching the Fluent colour picker.
    pub fn color_choice(color: [u8; 3], selected: bool, action: impl Into<Option<M>>) -> Self {
        let action: Option<M> = action.into();
        Self::new(
            NodeKind::ColorChoice {
                color,
                selected,
                action: action.map(Rc::new),
            },
            Style::default(),
        )
        .accessible_selected(selected)
    }

    /// Apply a semantic colour tint to a text node (contrast-adjusted automatically).
    pub fn tint(mut self, tone: BadgeTone) -> Self {
        if let NodeKind::Text { tint, .. } = &mut self.kind {
            *tint = Some(tone);
        }
        self
    }

    /// Set horizontal text alignment on a text node.
    pub fn text_align(mut self, align: TextAlign) -> Self {
        if let NodeKind::Text { align: current, .. } = &mut self.kind {
            *current = align;
        }
        self
    }

    /// A fixed-size leaf drawn by the application through the shared Paint
    /// primitives. Use `.on_click(message)` to let Ui own hover/press/focus
    /// animation and click-on-release semantics for it.
    pub fn custom(
        width: f32,
        height: f32,
        render: impl for<'a> Fn(&mut crate::widgets::Paint<'a>, Rect, Visual) + 'static,
    ) -> Self {
        let renderer: CustomRender = Rc::new(render);
        Self::new(
            NodeKind::Custom {
                render: renderer,
                action: None,
            },
            Style::default(),
        )
        .width(width)
        .height(height)
    }

    /// Supply the accessible name for a control whose visible label lives in a
    /// sibling (for example an edit paired with a caption, or a custom card).
    /// This is metadata for accessibility providers, not visible text.
    pub fn accessible_name(mut self, name: impl Into<String>) -> Self {
        if matches!(self.kind, NodeKind::Popover { .. }) {
            if let Some(anchor) = self.children.first_mut() {
                anchor.accessible_name = Some(name.into());
                return self;
            }
        }
        self.accessible_name = Some(name.into());
        self
    }

    /// Supply helper text for the accessible description.
    pub fn accessible_description(mut self, description: impl Into<String>) -> Self {
        if matches!(self.kind, NodeKind::Popover { .. }) {
            if let Some(anchor) = self.children.first_mut() {
                anchor.accessible_description = Some(description.into());
                return self;
            }
        }
        self.accessible_description = Some(description.into());
        self
    }

    /// Mark this control as the chosen entry in a set (theme, icon, device).
    pub fn accessible_selected(mut self, selected: bool) -> Self {
        self.accessible_selected = Some(selected);
        self
    }

    /// Show a hover tooltip after the library's arm delay (`anim::TIP_ARM`).
    pub fn tooltip(mut self, text: impl Into<String>) -> Self {
        let text = text.into();
        if matches!(self.kind, NodeKind::Popover { .. }) {
            if let Some(anchor) = self.children.first_mut() {
                anchor.tooltip = Some(text);
                return self;
            }
        }
        self.tooltip = Some(text);
        self
    }

    /// Emit `message` on right-click inside this view's visible bounds.
    pub fn on_context_menu(mut self, message: M) -> Self {
        let msg = Rc::new(message);
        if matches!(self.kind, NodeKind::Popover { .. }) {
            if let Some(anchor) = self.children.first_mut() {
                anchor.context_menu = Some(msg);
                return self;
            }
        }
        self.context_menu = Some(msg);
        self
    }

    /// Emit `message` on left double-click inside this view's visible bounds.
    pub fn on_double_click(mut self, message: M) -> Self {
        let msg = Rc::new(message);
        if matches!(self.kind, NodeKind::Popover { .. }) {
            if let Some(anchor) = self.children.first_mut() {
                anchor.double_click = Some(msg);
                return self;
            }
        }
        self.double_click = Some(msg);
        self
    }

    /// Emit `message` on left-click release inside this view's visible bounds.
    /// Works on `Custom` nodes as well as any declarative container or leaf view.
    pub fn on_click(mut self, message: M) -> Self {
        if matches!(self.kind, NodeKind::Popover { .. }) {
            if let Some(anchor) = self.children.first_mut() {
                return std::mem::replace(anchor, Self::column())
                    .on_click(message)
                    .into_popover_anchor(self);
            }
        }
        let msg = Rc::new(message);
        if let NodeKind::Custom { action, .. } = &mut self.kind {
            *action = Some(msg);
        } else {
            self.click = Some(msg);
        }
        self
    }

    fn into_popover_anchor(self, mut popover: Self) -> Self {
        if let Some(slot) = popover.children.first_mut() {
            *slot = self;
        }
        popover
    }

    /// Replace the complete style when sharing a design token.
    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }
    pub fn key(mut self, key: impl Into<String>) -> Self {
        let key = key.into();
        if matches!(self.kind, NodeKind::Popover { .. }) {
            if let Some(anchor) = self.children.first_mut() {
                anchor.key = Some(key);
                return self;
            }
        }
        self.key = Some(key);
        self
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
        if matches!(self.kind, NodeKind::Popover { .. }) {
            if let Some(anchor) = self.children.first_mut() {
                anchor.disabled = disabled;
                return self;
            }
        }
        self.disabled = disabled;
        self
    }
    pub fn child(mut self, child: View<M>) -> Self {
        self.children.push(child);
        self
    }
    pub fn children(mut self, children: impl IntoIterator<Item = View<M>>) -> Self {
        self.children.extend(children);
        self
    }

    pub fn role(mut self, role: FontRole) -> Self {
        if let NodeKind::Text { role: current, .. } = &mut self.kind {
            *current = role;
        }
        self
    }

    pub fn primary(mut self) -> Self {
        self.set_role(Role::Primary);
        self
    }
    pub fn danger(mut self) -> Self {
        self.set_role(Role::Danger);
        self
    }
    fn set_role(&mut self, value: Role) {
        if let NodeKind::Button { role, .. } = &mut self.kind {
            *role = value;
        }
    }

    pub fn padding(mut self, value: f32) -> Self {
        self.style.padding = super::layout::Edges::all(value).nonneg();
        self
    }
    pub fn padding_xy(mut self, x: f32, y: f32) -> Self {
        self.style.padding = super::layout::Edges::xy(x, y).nonneg();
        self
    }
    pub fn margin(mut self, value: f32) -> Self {
        self.style.margin = super::layout::Edges::all(value).nonneg();
        self
    }
    pub fn margin_xy(mut self, x: f32, y: f32) -> Self {
        self.style.margin = super::layout::Edges::xy(x, y).nonneg();
        self
    }
    pub fn gap(mut self, value: f32) -> Self {
        self.style.gap = value.max(0.0);
        self
    }
    pub fn row_gap(mut self, value: f32) -> Self {
        self.style.row_gap = Some(value.max(0.0));
        self
    }
    pub fn wrap(mut self, enabled: bool) -> Self {
        self.style.wrap = enabled;
        self
    }
    pub fn width(mut self, value: f32) -> Self {
        self.style.width = Dimension::Px(value);
        self
    }
    pub fn height(mut self, value: f32) -> Self {
        self.style.height = Dimension::Px(value);
        self
    }
    pub fn width_percent(mut self, value: f32) -> Self {
        self.style.width = Dimension::Percent(value);
        self
    }
    pub fn height_percent(mut self, value: f32) -> Self {
        self.style.height = Dimension::Percent(value);
        self
    }
    pub fn min_width(mut self, value: f32) -> Self {
        self.style.min_width = Dimension::Px(value);
        self
    }
    pub fn max_width(mut self, value: f32) -> Self {
        self.style.max_width = Dimension::Px(value);
        self
    }
    pub fn min_height(mut self, value: f32) -> Self {
        self.style.min_height = Dimension::Px(value);
        self
    }
    pub fn max_height(mut self, value: f32) -> Self {
        self.style.max_height = Dimension::Px(value);
        self
    }
    pub fn grow(mut self, value: f32) -> Self {
        self.style.flex_grow = value.max(0.0);
        self
    }
    pub fn shrink(mut self, value: f32) -> Self {
        self.style.flex_shrink = value.max(0.0);
        self
    }
    pub fn basis(mut self, value: f32) -> Self {
        self.style.flex_basis = Dimension::Px(value);
        self
    }
    pub fn align_items(mut self, value: Align) -> Self {
        self.style.align_items = value;
        self
    }
    pub fn align_self(mut self, value: Align) -> Self {
        self.style.align_self = Some(value);
        self
    }
    pub fn justify_content(mut self, value: Justify) -> Self {
        self.style.justify_content = value;
        self
    }
}

impl<M> LayoutElement for View<M> {
    fn direction_at(&self, content_width: f32) -> Direction {
        if self
            .stack_threshold
            .is_some_and(|limit| content_width < limit)
        {
            Direction::Column
        } else {
            self.style.direction
        }
    }
    fn scrolls_y(&self) -> bool {
        #[cfg(feature = "virtual-list")]
        {
            matches!(
                self.kind,
                NodeKind::ScrollArea | NodeKind::VirtualList { .. }
            )
        }
        #[cfg(not(feature = "virtual-list"))]
        {
            matches!(self.kind, NodeKind::ScrollArea)
        }
    }
    fn style(&self) -> &Style {
        &self.style
    }
    fn children(&self) -> &[Self]
    where
        Self: Sized,
    {
        &self.children
    }

    fn measure(&self, max_width: Option<f32>, meter: &dyn TextMeasure) -> Option<Size2>
    where
        Self: Sized,
    {
        match &self.kind {
            NodeKind::Text { text, role, .. } => Some(meter.measure(&TextRequest {
                text,
                font: *role,
                max_width,
            })),
            NodeKind::Button { label, .. } => {
                let label_width = meter
                    .measure(&TextRequest {
                        text: label,
                        font: FontRole::Body,
                        max_width: None,
                    })
                    .width;
                Some(Size2::new((label_width + 28.0).max(64.0), 34.0))
            }
            NodeKind::Switch { .. } => Some(Size2::new(46.0, 26.0)),
            NodeKind::Checkbox { label, .. } | NodeKind::Radio { label, .. } => {
                let label_w = if label.is_empty() {
                    0.0
                } else {
                    meter
                        .measure(&TextRequest {
                            text: label,
                            font: FontRole::Body,
                            max_width: None,
                        })
                        .width
                };
                Some(Size2::new((32.0 + label_w).max(26.0), 28.0))
            }
            NodeKind::Badge { label, .. } => {
                let label_w = meter
                    .measure(&TextRequest {
                        text: label,
                        font: FontRole::Caption,
                        max_width: None,
                    })
                    .width;
                Some(Size2::new((label_w + 18.0).max(28.0), 22.0))
            }
            NodeKind::Image { data, .. } => {
                Some(Size2::new(data.width() as f32, data.height() as f32))
            }
            NodeKind::Progress(Some(_)) => Some(Size2::new(160.0, 6.0)),
            NodeKind::Progress(None) => Some(Size2::new(24.0, 24.0)),
            NodeKind::Slider { .. } => Some(Size2::new(180.0, 26.0)),
            NodeKind::TextInput { .. } => Some(Size2::new(140.0, 34.0)),
            #[cfg(feature = "text-area")]
            NodeKind::TextArea { .. } => Some(Size2::new(320.0, 140.0)),
            NodeKind::Swatch { .. } => Some(Size2::new(28.0, 28.0)),
            NodeKind::ColorChoice { .. } => Some(Size2::new(24.0, 24.0)),
            NodeKind::Custom { .. } if self.children.is_empty() => Some(Size2::new(0.0, 0.0)),
            NodeKind::Divider { vertical: false } => Some(Size2::new(0.0, 1.0)),
            NodeKind::Divider { vertical: true } => Some(Size2::new(1.0, 18.0)),
            NodeKind::Popover { .. } => None,
            #[cfg(feature = "dialog")]
            NodeKind::Modal { .. } => None,
            NodeKind::ScrollArea => None,
            #[cfg(feature = "virtual-list")]
            NodeKind::VirtualList { .. } => None,
            NodeKind::Custom { .. }
            | NodeKind::Container
            | NodeKind::Card
            | NodeKind::SwitchRow { .. } => None,
        }
    }
}
