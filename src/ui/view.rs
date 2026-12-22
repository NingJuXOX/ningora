//! Ergonomic value-style builders for a declarative view tree.
//!
//! Views are cheap to rebuild every frame: they only describe what the current
//! state should look like. Layout and interaction state live in `Ui`.

mod composites;

use super::layout::{
    Align, Dimension, Direction, FontRole, Justify, LayoutElement, Size2, Style, TextMeasure,
    TextRequest,
};
use super::AccessibilityRole;
use crate::geom::Rect;
use crate::interact::{Role, Visual};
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

/// What a node paints. Text roles map to the existing DirectWrite fonts;
/// controls delegate to the established immediate-mode widgets.
pub(crate) enum NodeKind<M> {
    Container,
    Card,
    Progress(Option<f32>),
    Text {
        text: String,
        role: FontRole,
    },
    Button {
        label: String,
        role: Role,
        semantic: AccessibilityRole,
        action: Option<Rc<M>>,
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
    /// An application-painted leaf. Ui owns its box, hit testing and visual
    /// animation; the callback draws the product-specific content inside it.
    Custom {
        render: CustomRender,
        action: Option<Rc<M>>,
    },
    Divider,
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
            children: Vec::new(),
        }
    }

    pub fn column() -> Self {
        Self::new(NodeKind::Container, Style::column())
    }
    pub fn row() -> Self {
        Self::new(NodeKind::Container, Style::row())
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
        Self::new(NodeKind::Divider, Style::default())
    }

    /// A small rounded colour sample, useful beside a colour text field.
    pub fn swatch(color: [u8; 3]) -> Self {
        Self::new(NodeKind::Swatch { color }, Style::default())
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
        self.accessible_name = Some(name.into());
        self
    }

    /// Supply helper text for the accessible description.
    pub fn accessible_description(mut self, description: impl Into<String>) -> Self {
        self.accessible_description = Some(description.into());
        self
    }

    /// Mark this control as the chosen entry in a set (theme, icon, device).
    pub fn accessible_selected(mut self, selected: bool) -> Self {
        self.accessible_selected = Some(selected);
        self
    }

    pub fn on_click(mut self, message: M) -> Self {
        if let NodeKind::Custom { action, .. } = &mut self.kind {
            *action = Some(Rc::new(message));
        }
        self
    }

    /// Replace the complete style when sharing a design token.
    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }
    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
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
            NodeKind::Text { text, role } => Some(meter.measure(&TextRequest {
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
            NodeKind::Progress(Some(_)) => Some(Size2::new(160.0, 6.0)),
            NodeKind::Progress(None) => Some(Size2::new(24.0, 24.0)),
            NodeKind::Slider { .. } => Some(Size2::new(180.0, 26.0)),
            NodeKind::TextInput { .. } => Some(Size2::new(140.0, 34.0)),
            #[cfg(feature = "text-area")]
            NodeKind::TextArea { .. } => Some(Size2::new(320.0, 140.0)),
            NodeKind::Swatch { .. } => Some(Size2::new(28.0, 28.0)),
            NodeKind::Custom { .. } if self.children.is_empty() => Some(Size2::new(0.0, 0.0)),
            NodeKind::Divider => Some(Size2::new(0.0, 1.0)),
            NodeKind::Custom { .. }
            | NodeKind::Container
            | NodeKind::Card
            | NodeKind::SwitchRow { .. } => None,
        }
    }
}
