//! CSS-like flex layout for Ningora's declarative UI tree.
//!
//! This module is deliberately headless: it knows nothing about Direct2D or
//! the window host. `LayoutElement` is implemented by the view tree and by
//! test fixtures; text measurement is injected. Box model is border-box with
//! non-negative padding and margins, flex grow/shrink, gaps, percentage sizes
//! and min/max constraints. Grid, absolute positioning and wrapping are not
//! part of this first contract.

use crate::geom::Rect;

/// A CSS-like size. Percent is relative to the parent's content box on that axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dimension {
    Auto,
    Px(f32),
    Percent(f32),
}

impl Dimension {
    pub const fn px(value: f32) -> Self {
        Self::Px(value)
    }

    pub const fn percent(value: f32) -> Self {
        Self::Percent(value)
    }

    fn resolve(self, reference: Option<f32>) -> Option<f32> {
        match self {
            Self::Auto => None,
            Self::Px(value) => Some(nonneg(value)),
            Self::Percent(value) => reference.map(|total| nonneg(total * nonneg(value) / 100.0)),
        }
    }
}

/// Padding or margin. The engine treats all values as non-negative.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Edges {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl Edges {
    pub fn nonneg(self) -> Self {
        Self {
            top: nonneg(self.top),
            right: nonneg(self.right),
            bottom: nonneg(self.bottom),
            left: nonneg(self.left),
        }
    }

    pub const fn all(value: f32) -> Self {
        Self {
            top: value,
            right: value,
            bottom: value,
            left: value,
        }
    }

    pub const fn xy(x: f32, y: f32) -> Self {
        Self {
            top: y,
            right: x,
            bottom: y,
            left: x,
        }
    }

    pub fn horizontal(self) -> f32 {
        nonneg(self.left) + nonneg(self.right)
    }

    pub fn vertical(self) -> f32 {
        nonneg(self.top) + nonneg(self.bottom)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Row,
    Column,
}

/// Cross-axis alignment (`align-items` / `align-self`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Start,
    Center,
    End,
    Stretch,
}

/// Main-axis distribution (`justify-content`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Justify {
    Start,
    Center,
    End,
    SpaceBetween,
}

/// Column sizing strategy for [`Style::grid`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GridColumns {
    /// Fixed number of equal-width columns (clamped to at least 1).
    Fixed(usize),
    /// Responsive auto-fill: as many columns of at least `min_width` DIP as fit.
    AutoFill(f32),
}

/// The small, explicit style vocabulary exposed by the declarative `ui` module.
#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    pub direction: Direction,
    pub gap: f32,
    pub row_gap: Option<f32>,
    pub wrap: bool,
    pub grid: Option<GridColumns>,
    pub padding: Edges,
    pub margin: Edges,
    pub width: Dimension,
    pub height: Dimension,
    pub min_width: Dimension,
    pub max_width: Dimension,
    pub min_height: Dimension,
    pub max_height: Dimension,
    pub flex_grow: f32,
    pub flex_shrink: f32,
    pub flex_basis: Dimension,
    pub align_items: Align,
    pub align_self: Option<Align>,
    pub justify_content: Justify,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            direction: Direction::Column,
            gap: 0.0,
            row_gap: None,
            wrap: false,
            grid: None,
            padding: Edges::default(),
            margin: Edges::default(),
            width: Dimension::Auto,
            height: Dimension::Auto,
            min_width: Dimension::Auto,
            max_width: Dimension::Auto,
            min_height: Dimension::Auto,
            max_height: Dimension::Auto,
            flex_grow: 0.0,
            flex_shrink: 1.0,
            flex_basis: Dimension::Auto,
            align_items: Align::Stretch,
            align_self: None,
            justify_content: Justify::Start,
        }
    }
}

impl Style {
    pub fn row() -> Self {
        Self {
            direction: Direction::Row,
            ..Self::default()
        }
    }

    pub fn column() -> Self {
        Self::default()
    }

    pub fn direction(mut self, value: Direction) -> Self {
        self.direction = value;
        self
    }
    pub fn gap(mut self, value: f32) -> Self {
        self.gap = nonneg(value);
        self
    }
    pub fn row_gap(mut self, value: f32) -> Self {
        self.row_gap = Some(nonneg(value));
        self
    }
    pub fn wrap(mut self, enabled: bool) -> Self {
        self.wrap = enabled;
        self
    }
    pub fn grid(mut self, columns: GridColumns) -> Self {
        self.grid = Some(columns);
        self
    }
    pub fn padding(mut self, value: f32) -> Self {
        self.padding = Edges::all(nonneg(value));
        self
    }
    pub fn padding_xy(mut self, x: f32, y: f32) -> Self {
        self.padding = Edges::xy(x, y);
        self
    }
    pub fn padding_edges(mut self, value: Edges) -> Self {
        self.padding = value;
        self
    }
    pub fn margin(mut self, value: f32) -> Self {
        self.margin = Edges::all(nonneg(value));
        self
    }
    pub fn margin_xy(mut self, x: f32, y: f32) -> Self {
        self.margin = Edges::xy(x, y);
        self
    }
    pub fn width(mut self, value: f32) -> Self {
        self.width = Dimension::Px(value);
        self
    }
    pub fn height(mut self, value: f32) -> Self {
        self.height = Dimension::Px(value);
        self
    }
    pub fn width_percent(mut self, value: f32) -> Self {
        self.width = Dimension::Percent(value);
        self
    }
    pub fn height_percent(mut self, value: f32) -> Self {
        self.height = Dimension::Percent(value);
        self
    }
    pub fn min_width(mut self, value: f32) -> Self {
        self.min_width = Dimension::Px(value);
        self
    }
    pub fn max_width(mut self, value: f32) -> Self {
        self.max_width = Dimension::Px(value);
        self
    }
    pub fn min_height(mut self, value: f32) -> Self {
        self.min_height = Dimension::Px(value);
        self
    }
    pub fn max_height(mut self, value: f32) -> Self {
        self.max_height = Dimension::Px(value);
        self
    }
    pub fn grow(mut self, value: f32) -> Self {
        self.flex_grow = nonneg(value);
        self
    }
    pub fn shrink(mut self, value: f32) -> Self {
        self.flex_shrink = nonneg(value);
        self
    }
    pub fn basis(mut self, value: f32) -> Self {
        self.flex_basis = Dimension::Px(value);
        self
    }
    pub fn basis_percent(mut self, value: f32) -> Self {
        self.flex_basis = Dimension::Percent(value);
        self
    }
    pub fn align_items(mut self, value: Align) -> Self {
        self.align_items = value;
        self
    }
    pub fn align_self(mut self, value: Align) -> Self {
        self.align_self = Some(value);
        self
    }
    pub fn justify_content(mut self, value: Justify) -> Self {
        self.justify_content = value;
        self
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size2 {
    pub width: f32,
    pub height: f32,
}

impl Size2 {
    pub const fn new(width: f32, height: f32) -> Self {
        Self { width, height }
    }
}

/// Font family role used by injected text measurement. The layout engine only
/// forwards it; theme colors and DPI belong to the renderer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontRole {
    Title,
    Body,
    Caption,
    Mono,
}

/// A leaf's content-size request in DIP. `max_width` is the wrapping width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextRequest<'a> {
    pub text: &'a str,
    pub font: FontRole,
    pub max_width: Option<f32>,
}

/// Inject real DirectWrite metrics in the app or a deterministic mock in tests.
pub trait TextMeasure {
    fn measure(&self, request: &TextRequest<'_>) -> Size2;
}

/// Adapter implemented by `View` and by headless layout fixtures.
pub trait LayoutElement {
    fn style(&self) -> &Style;
    /// Resolve a local breakpoint after padding and parent flex sizing.
    fn direction_at(&self, _content_width: f32) -> Direction {
        self.style().direction
    }
    /// True for containers whose content scrolls vertically inside a fixed/max height.
    fn scrolls_y(&self) -> bool {
        false
    }
    fn children(&self) -> &[Self]
    where
        Self: Sized;
    /// Content size for leaves (excluding padding). Containers return `None`.
    fn measure(&self, max_width: Option<f32>, meter: &dyn TextMeasure) -> Option<Size2>
    where
        Self: Sized;
}

/// Computed border box and children in parent-relative coordinates. The root
/// always starts at (0, 0); children are already offset by padding and margins.
#[derive(Clone, Debug, PartialEq)]
pub struct LayoutBox {
    pub rect: Rect,
    pub children: Vec<LayoutBox>,
}

pub fn compute_layout<T: LayoutElement>(
    root: &T,
    viewport: Size2,
    meter: &dyn TextMeasure,
) -> LayoutBox {
    arrange(
        root,
        Some(nonneg(viewport.width)),
        Some(nonneg(viewport.height)),
        Some(nonneg(viewport.width)),
        Some(nonneg(viewport.height)),
        meter,
    )
}

/// Lay out a vertically scrollable page without forcing its root to the
/// viewport height. The returned root height is the full content height; the
/// runtime owns the scroll offset and the viewport clip.
pub(crate) fn compute_content_layout<T: LayoutElement>(
    root: &T,
    viewport_width: f32,
    meter: &dyn TextMeasure,
) -> LayoutBox {
    let width = Some(nonneg(viewport_width));
    arrange(root, width, None, width, None, meter)
}

fn nonneg(value: f32) -> f32 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}

fn clamp_dimension(value: f32, min: Dimension, max: Dimension, reference: Option<f32>) -> f32 {
    let lower = min.resolve(reference).unwrap_or(0.0);
    let upper = max.resolve(reference).unwrap_or(f32::INFINITY).max(lower);
    nonneg(value).max(lower).min(upper)
}

fn intrinsic<T: LayoutElement>(
    node: &T,
    available_width: Option<f32>,
    meter: &dyn TextMeasure,
) -> Size2 {
    let style = node.style();
    let pad_w = style.padding.horizontal();
    let pad_h = style.padding.vertical();
    let content_available = available_width.map(|width| nonneg(width - pad_w));
    let (mut width, mut height) = if let Some(measured) = node.measure(content_available, meter) {
        (
            nonneg(measured.width) + pad_w,
            nonneg(measured.height) + pad_h,
        )
    } else {
        let children = node.children();
        let gap = nonneg(style.gap) * children.len().saturating_sub(1) as f32;
        if children.is_empty() {
            (pad_w, pad_h)
        } else if let (Some(_), Some(avail_w)) = (style.grid, content_available) {
            let laid = layout_children(node, Direction::Column, avail_w, None, meter);
            (avail_w + pad_w, laid.used_main + pad_h)
        } else if style.wrap && style.direction == Direction::Row {
            if let Some(avail_w) = content_available {
                let laid = layout_children(node, Direction::Row, avail_w, None, meter);
                (laid.used_main.min(avail_w) + pad_w, laid.used_cross + pad_h)
            } else {
                let mut row_width = 0.0f32;
                let mut row_height = 0.0f32;
                for child in children {
                    let size = intrinsic(child, None, meter);
                    let margin = child.style().margin;
                    row_width += size.width + margin.horizontal();
                    row_height = row_height.max(size.height + margin.vertical());
                }
                (row_width + gap + pad_w, row_height + pad_h)
            }
        } else if style.direction == Direction::Row {
            let mut row_width = 0.0f32;
            let mut row_height = 0.0f32;
            for child in children {
                let size = intrinsic(child, None, meter);
                let margin = child.style().margin;
                row_width += size.width + margin.horizontal();
                row_height = row_height.max(size.height + margin.vertical());
            }
            (row_width + gap + pad_w, row_height + pad_h)
        } else {
            let mut column_width = 0.0f32;
            let mut column_height = 0.0f32;
            for child in children {
                let size = intrinsic(child, None, meter);
                let margin = child.style().margin;
                column_width = column_width.max(size.width + margin.horizontal());
                column_height += size.height + margin.vertical();
            }
            (column_width + pad_w, column_height + gap + pad_h)
        }
    };
    if let Some(explicit) = style.width.resolve(available_width) {
        width = explicit;
    }
    if let Some(explicit) = style.height.resolve(None) {
        height = explicit;
    }
    let width = clamp_dimension(width, style.min_width, style.max_width, available_width);
    let height = clamp_dimension(height, style.min_height, style.max_height, None);
    Size2::new(width, height)
}

fn arrange<T: LayoutElement>(
    node: &T,
    available_width: Option<f32>,
    available_height: Option<f32>,
    forced_width: Option<f32>,
    forced_height: Option<f32>,
    meter: &dyn TextMeasure,
) -> LayoutBox {
    let style = node.style();
    let pad = style.padding;
    let pad_w = pad.horizontal();
    let pad_h = pad.vertical();
    // The parent's flex decision wins on the main axis. Stretch only supplies
    // the cross axis when the child's own cross dimension is auto.
    let width_base = forced_width
        .or_else(|| style.width.resolve(available_width))
        .unwrap_or_else(|| intrinsic(node, available_width, meter).width);
    let width = clamp_dimension(
        width_base,
        style.min_width,
        style.max_width,
        available_width,
    );
    let content_w = nonneg(width - pad_w);
    let direction = if style.grid.is_some() {
        Direction::Column
    } else {
        node.direction_at(content_w)
    };
    let explicit_or_forced_h = forced_height.or_else(|| style.height.resolve(available_height));
    let height = if let Some(value) = explicit_or_forced_h {
        clamp_dimension(value, style.min_height, style.max_height, available_height)
    } else if let Some(content) = node.measure(Some(content_w), meter) {
        clamp_dimension(
            nonneg(content.height) + pad_h,
            style.min_height,
            style.max_height,
            available_height,
        )
    } else {
        let children = layout_children(node, direction, content_w, None, meter);
        let auto_height = pad_h + children.content_height(direction);
        clamp_dimension(
            auto_height,
            style.min_height,
            style.max_height,
            available_height,
        )
    };
    let content_h = nonneg(height - pad_h);
    let inner_height = if node.scrolls_y() {
        None
    } else {
        Some(content_h)
    };
    let inner = if node.children().is_empty() {
        Vec::new()
    } else {
        layout_children(node, direction, content_w, inner_height, meter).children
    };
    LayoutBox {
        rect: Rect::new(0.0, 0.0, width, height),
        children: inner,
    }
}

struct ChildrenLayout {
    children: Vec<LayoutBox>,
    used_main: f32,
    used_cross: f32,
}

impl ChildrenLayout {
    fn content_height(&self, direction: Direction) -> f32 {
        match direction {
            Direction::Row => self.used_cross,
            Direction::Column => self.used_main,
        }
    }
}

fn main_margin(style: &Style, horizontal: bool) -> f32 {
    if horizontal {
        style.margin.horizontal()
    } else {
        style.margin.vertical()
    }
}

fn auto_cross_stretch(style: &Style, horizontal: bool) -> bool {
    if horizontal {
        style.height == Dimension::Auto
    } else {
        style.width == Dimension::Auto
    }
}

fn main_min_max(style: &Style, horizontal: bool, reference: Option<f32>) -> (f32, f32) {
    let (min_dim, max_dim) = if horizontal {
        (style.min_width, style.max_width)
    } else {
        (style.min_height, style.max_height)
    };
    let margin = main_margin(style, horizontal);
    let lower = min_dim.resolve(reference).unwrap_or(0.0) + margin;
    let upper = max_dim.resolve(reference).unwrap_or(f32::INFINITY) + margin;
    (lower, upper.max(lower))
}

fn layout_children<T: LayoutElement>(
    node: &T,
    direction: Direction,
    content_w: f32,
    content_h: Option<f32>,
    meter: &dyn TextMeasure,
) -> ChildrenLayout {
    let style = node.style();
    let children = node.children();
    if children.is_empty() {
        return ChildrenLayout {
            children: Vec::new(),
            used_main: 0.0,
            used_cross: 0.0,
        };
    }
    if let Some(spec) = style.grid {
        return layout_grid(style, children, spec, content_w, meter);
    }
    if style.wrap && direction == Direction::Row {
        return layout_wrap_row(style, children, content_w, meter);
    }
    let horizontal = direction == Direction::Row;
    // A stacked row fills the narrower column. Per-child alignment still wins.
    let align_items = if direction == style.direction {
        style.align_items
    } else {
        Align::Stretch
    };
    let gap = nonneg(style.gap);
    let total_gap = gap * children.len().saturating_sub(1) as f32;
    let inner_main = if horizontal {
        Some(content_w)
    } else {
        content_h
    };
    let cross_space = if horizontal {
        content_h
    } else {
        Some(content_w)
    };
    let mut bases = Vec::with_capacity(children.len());
    // A nested card or section often keeps exactly its measured height.
    // Retain the column probe for this pass instead of traversing it again.
    let mut probes = Vec::with_capacity(children.len());
    let mut minimums = Vec::with_capacity(children.len());
    let mut maximums = Vec::with_capacity(children.len());
    for child in children {
        let child_style = child.style();
        let (min_main, max_main) = main_min_max(child_style, horizontal, inner_main);
        minimums.push(min_main);
        maximums.push(max_main);
        // A fixed main size already gives the basis. Avoid laying out its
        // entire subtree just to read that one dimension back.
        let main = if horizontal {
            child_style.width
        } else {
            child_style.height
        };
        let basis = child_style
            .flex_basis
            .resolve(inner_main)
            .or_else(|| main.resolve(None));
        let mut measured = None;
        let base = if let Some(explicit_basis) = basis {
            explicit_basis + main_margin(child_style, horizontal)
        } else if horizontal {
            let probe = arrange(child, None, None, None, None, meter);
            probe.rect.w + child_style.margin.horizontal()
        } else {
            // Column flex basis depends on wrapping at the final cross width.
            // Probe with that width instead of using unwrapped intrinsic height.
            let margin = child_style.margin;
            let child_cross = nonneg(content_w - margin.horizontal());
            let align = child_style.align_self.unwrap_or(align_items);
            let stretch = if align == Align::Stretch && auto_cross_stretch(child_style, false) {
                Some(child_cross)
            } else {
                None
            };
            let probe = arrange(child, Some(child_cross), content_h, stretch, None, meter);
            let height = probe.rect.h + margin.vertical();
            if child_cross == content_w {
                measured = Some(probe);
            }
            height
        };
        probes.push(measured);
        bases.push(base.max(min_main).min(max_main));
    }
    let mut targets = bases.clone();
    let base_total: f32 = bases.iter().sum::<f32>() + total_gap;
    if let Some(available) = inner_main {
        let free = available - base_total;
        if free > 0.01 {
            let mut remaining = free;
            let mut active: Vec<usize> = (0..children.len())
                .filter(|index| children[*index].style().flex_grow > 0.0)
                .collect();
            for _ in 0..=children.len() {
                if active.is_empty() || remaining <= 0.005 {
                    break;
                }
                let total_grow: f32 = active
                    .iter()
                    .map(|index| children[*index].style().flex_grow)
                    .sum();
                if total_grow <= 0.0 {
                    break;
                }
                let mut consumed = 0.0f32;
                for index in active.iter().copied() {
                    let share = remaining * (children[index].style().flex_grow / total_grow);
                    let old = targets[index];
                    let next = (old + share).clamp(minimums[index], maximums[index]);
                    targets[index] = next;
                    consumed += next - old;
                }
                remaining -= consumed;
                active.retain(|index| targets[*index] < maximums[*index] - 0.01);
                if consumed <= 0.005 {
                    break;
                }
            }
        } else if free < -0.01 {
            let shrink_weight: f32 = bases
                .iter()
                .enumerate()
                .map(|(index, base)| base * children[index].style().flex_shrink)
                .sum();
            if shrink_weight > 0.0 {
                for (index, target) in targets.iter_mut().enumerate() {
                    // Fixed spacers (shrink = 0) keep their full basis.
                    let factor =
                        (1.0 + free * children[index].style().flex_shrink / shrink_weight).max(0.0);
                    *target = (*target * factor).clamp(minimums[index], maximums[index]);
                }
            }
        }
    }
    let pad = style.padding;
    let mut placed = Vec::with_capacity(children.len());
    let mut actual_mains = Vec::with_capacity(children.len());
    let mut used_cross = 0.0f32;
    for (index, child) in children.iter().enumerate() {
        let child_style = child.style();
        let margin = child_style.margin;
        let margin_main = main_margin(child_style, horizontal);
        let target_main = nonneg(targets[index] - margin_main);
        let align = child_style.align_self.unwrap_or(align_items);
        let stretch = align == Align::Stretch && auto_cross_stretch(child_style, horizontal);
        let (forced_w, forced_h) = if horizontal {
            let cross = if stretch {
                cross_space.map(|total| nonneg(total - margin.vertical()))
            } else {
                None
            };
            (Some(target_main), cross)
        } else {
            let cross = if stretch {
                Some(nonneg(content_w - margin.horizontal()))
            } else {
                None
            };
            (cross, Some(target_main))
        };
        let mut laid = match probes[index].take() {
            Some(probe) if probe.rect.h == target_main => probe,
            _ => arrange(child, Some(content_w), content_h, forced_w, forced_h, meter),
        };
        let actual_main = if horizontal {
            laid.rect.w + margin.horizontal()
        } else {
            laid.rect.h + margin.vertical()
        };
        let actual_cross = if horizontal {
            laid.rect.h + margin.vertical()
        } else {
            laid.rect.w + margin.horizontal()
        };
        laid.rect.x = 0.0;
        laid.rect.y = 0.0;
        actual_mains.push(actual_main);
        used_cross = used_cross.max(actual_cross);
        placed.push(laid);
    }
    let used_main = actual_mains.iter().sum::<f32>() + total_gap;
    let inner_cross = cross_space
        .unwrap_or(used_cross)
        .max(used_cross.min(cross_space.unwrap_or(used_cross)));
    let leftover = inner_main
        .map(|total| nonneg(total - used_main))
        .unwrap_or(0.0);
    let (start, extra_gap) = match style.justify_content {
        Justify::Start => (0.0, 0.0),
        Justify::Center => (leftover * 0.5, 0.0),
        Justify::End => (leftover, 0.0),
        Justify::SpaceBetween => {
            if children.len() > 1 {
                (0.0, leftover / (children.len() - 1) as f32)
            } else {
                (0.0, 0.0)
            }
        }
    };
    let mut cursor = start;
    for (index, child) in placed.iter_mut().enumerate() {
        let child_style = children[index].style();
        let margin = child_style.margin;
        let align = child_style.align_self.unwrap_or(align_items);
        let actual_cross = if horizontal {
            child.rect.h + margin.vertical()
        } else {
            child.rect.w + margin.horizontal()
        };
        let cross_free = nonneg(inner_cross - actual_cross);
        let cross_offset = match align {
            Align::Center => cross_free * 0.5,
            Align::End => cross_free,
            Align::Start | Align::Stretch => 0.0,
        };
        if horizontal {
            child.rect.x = pad.left + cursor + margin.left;
            child.rect.y = pad.top + cross_offset + margin.top;
        } else {
            child.rect.x = pad.left + cross_offset + margin.left;
            child.rect.y = pad.top + cursor + margin.top;
        }
        cursor += actual_mains[index] + gap + extra_gap;
    }
    ChildrenLayout {
        children: placed,
        used_main,
        used_cross,
    }
}

fn layout_grid<T: LayoutElement>(
    style: &Style,
    children: &[T],
    spec: GridColumns,
    content_w: f32,
    meter: &dyn TextMeasure,
) -> ChildrenLayout {
    let col_gap = nonneg(style.gap);
    let row_gap = nonneg(style.row_gap.unwrap_or(style.gap));
    let cols = match spec {
        GridColumns::Fixed(n) => n.max(1),
        GridColumns::AutoFill(min_w) => {
            let min_w = nonneg(min_w).max(1.0);
            ((content_w + col_gap) / (min_w + col_gap)).floor().max(1.0) as usize
        }
    };
    let col_w = nonneg((content_w - col_gap * cols.saturating_sub(1) as f32) / cols as f32);
    let pad = style.padding;
    let mut placed = Vec::with_capacity(children.len());
    let mut y_cursor = 0.0f32;
    let row_count = children.len().div_ceil(cols);
    for (row_idx, chunk) in children.chunks(cols).enumerate() {
        let mut row_boxes = Vec::with_capacity(chunk.len());
        let mut row_h = 0.0f32;
        for child in chunk {
            let margin = child.style().margin;
            let forced_w = Some(nonneg(col_w - margin.horizontal()));
            let laid = arrange(child, Some(col_w), None, forced_w, None, meter);
            row_h = row_h.max(laid.rect.h + margin.vertical());
            row_boxes.push(laid);
        }
        for (col_idx, (child, mut laid)) in chunk.iter().zip(row_boxes).enumerate() {
            let child_style = child.style();
            let margin = child_style.margin;
            let align = child_style.align_self.unwrap_or(style.align_items);
            if align == Align::Stretch
                && child_style.height == Dimension::Auto
                && laid.rect.h + margin.vertical() < row_h - 0.01
            {
                let forced_w = Some(nonneg(col_w - margin.horizontal()));
                let forced_h = Some(nonneg(row_h - margin.vertical()));
                laid = arrange(child, Some(col_w), Some(row_h), forced_w, forced_h, meter);
            }
            let free_y = nonneg(row_h - (laid.rect.h + margin.vertical()));
            let offset_y = match align {
                Align::Center => free_y * 0.5,
                Align::End => free_y,
                Align::Start | Align::Stretch => 0.0,
            };
            laid.rect.x = pad.left + col_idx as f32 * (col_w + col_gap) + margin.left;
            laid.rect.y = pad.top + y_cursor + offset_y + margin.top;
            placed.push(laid);
        }
        y_cursor += row_h;
        if row_idx + 1 < row_count {
            y_cursor += row_gap;
        }
    }
    ChildrenLayout {
        children: placed,
        used_main: y_cursor,
        used_cross: content_w,
    }
}

fn layout_wrap_row<T: LayoutElement>(
    style: &Style,
    children: &[T],
    content_w: f32,
    meter: &dyn TextMeasure,
) -> ChildrenLayout {
    let col_gap = nonneg(style.gap);
    let row_gap = nonneg(style.row_gap.unwrap_or(style.gap));
    let pad = style.padding;
    let mut lines: Vec<Vec<(usize, LayoutBox, f32)>> = Vec::new();
    let mut current: Vec<(usize, LayoutBox, f32)> = Vec::new();
    let mut line_w = 0.0f32;
    for (index, child) in children.iter().enumerate() {
        let child_style = child.style();
        let margin = child_style.margin;
        let max_item_w = nonneg(content_w - margin.horizontal());
        let basis = child_style
            .flex_basis
            .resolve(Some(content_w))
            .or_else(|| child_style.width.resolve(Some(content_w)));
        let forced_w = basis.map(|w| w.min(max_item_w));
        let mut laid = arrange(child, Some(max_item_w), None, forced_w, None, meter);
        if laid.rect.w > max_item_w {
            laid = arrange(child, Some(max_item_w), None, Some(max_item_w), None, meter);
        }
        let item_w = laid.rect.w + margin.horizontal();
        if !current.is_empty() && line_w + col_gap + item_w > content_w + 0.01 {
            lines.push(current);
            current = Vec::new();
            line_w = 0.0;
        }
        if !current.is_empty() {
            line_w += col_gap;
        }
        line_w += item_w;
        current.push((index, laid, item_w));
    }
    if !current.is_empty() {
        lines.push(current);
    }
    let mut placed = Vec::with_capacity(children.len());
    let mut y_cursor = 0.0f32;
    let mut max_line_w = 0.0f32;
    let line_count = lines.len();
    for (line_idx, line) in lines.into_iter().enumerate() {
        let line_used_w = line.iter().map(|(_, _, w)| *w).sum::<f32>()
            + col_gap * line.len().saturating_sub(1) as f32;
        max_line_w = max_line_w.max(line_used_w);
        let line_h = line
            .iter()
            .map(|(i, b, _)| b.rect.h + children[*i].style().margin.vertical())
            .fold(0.0f32, f32::max);
        let leftover = nonneg(content_w - line_used_w);
        let (start, extra_gap) = match style.justify_content {
            Justify::Start => (0.0, 0.0),
            Justify::Center => (leftover * 0.5, 0.0),
            Justify::End => (leftover, 0.0),
            Justify::SpaceBetween => {
                if line.len() > 1 {
                    (0.0, leftover / (line.len() - 1) as f32)
                } else {
                    (0.0, 0.0)
                }
            }
        };
        let mut cursor = start;
        for (i, mut laid, item_w) in line {
            let child_style = children[i].style();
            let margin = child_style.margin;
            let align = child_style.align_self.unwrap_or(style.align_items);
            if align == Align::Stretch
                && child_style.height == Dimension::Auto
                && laid.rect.h + margin.vertical() < line_h - 0.01
            {
                let forced_w = Some(laid.rect.w);
                let forced_h = Some(nonneg(line_h - margin.vertical()));
                laid = arrange(
                    &children[i],
                    Some(content_w),
                    Some(line_h),
                    forced_w,
                    forced_h,
                    meter,
                );
            }
            let free_y = nonneg(line_h - (laid.rect.h + margin.vertical()));
            let offset_y = match align {
                Align::Center => free_y * 0.5,
                Align::End => free_y,
                Align::Start | Align::Stretch => 0.0,
            };
            laid.rect.x = pad.left + cursor + margin.left;
            laid.rect.y = pad.top + y_cursor + offset_y + margin.top;
            placed.push(laid);
            cursor += item_w + col_gap + extra_gap;
        }
        y_cursor += line_h;
        if line_idx + 1 < line_count {
            y_cursor += row_gap;
        }
    }
    ChildrenLayout {
        children: placed,
        used_main: max_line_w,
        used_cross: y_cursor,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockMeter;
    impl TextMeasure for MockMeter {
        fn measure(&self, request: &TextRequest<'_>) -> Size2 {
            let natural = request.text.chars().count() as f32 * 10.0;
            let line_height = 20.0;
            if let Some(max_width) = request.max_width {
                let width = max_width.max(1.0);
                if natural > width {
                    let lines = (natural / width).ceil().max(1.0);
                    return Size2::new(width, lines * line_height);
                }
            }
            Size2::new(natural, line_height)
        }
    }

    struct TestNode {
        style: Style,
        text: Option<String>,
        children: Vec<TestNode>,
    }

    impl TestNode {
        fn boxed(style: Style) -> Self {
            Self {
                style,
                text: None,
                children: Vec::new(),
            }
        }

        fn text(value: &str) -> Self {
            Self {
                style: Style::default(),
                text: Some(value.to_owned()),
                children: Vec::new(),
            }
        }

        fn with(mut self, children: Vec<TestNode>) -> Self {
            self.children = children;
            self
        }
    }

    impl LayoutElement for TestNode {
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
            self.text.as_deref().map(|text| {
                meter.measure(&TextRequest {
                    text,
                    font: FontRole::Body,
                    max_width,
                })
            })
        }
    }

    fn close(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 0.01,
            "expected {expected}, got {actual}"
        );
    }

    fn layout(root: &TestNode, width: f32, height: f32) -> LayoutBox {
        compute_layout(root, Size2::new(width, height), &MockMeter)
    }

    #[test]
    fn column_stacks_by_gap_and_padding_and_stretches_children() {
        let root = TestNode::boxed(Style::column().padding(10.0).gap(8.0)).with(vec![
            TestNode::text("hello"),
            TestNode::boxed(Style::default().height(30.0)),
        ]);
        let placed = layout(&root, 200.0, 120.0);
        close(placed.rect.w, 200.0);
        close(placed.children[0].rect.x, 10.0);
        close(placed.children[0].rect.y, 10.0);
        close(placed.children[0].rect.w, 180.0);
        close(placed.children[0].rect.h, 20.0);
        close(placed.children[1].rect.x, 10.0);
        close(placed.children[1].rect.y, 38.0);
        close(placed.children[1].rect.w, 180.0);
        close(placed.children[1].rect.h, 30.0);
    }

    #[test]
    fn row_grows_auto_children_into_free_space() {
        let root = TestNode::boxed(Style::row().gap(10.0)).with(vec![
            TestNode::boxed(Style::default().width(50.0).height(20.0)),
            TestNode::boxed(Style::default().grow(1.0)),
            TestNode::boxed(Style::default().grow(1.0)),
            TestNode::boxed(Style::default().width(50.0).height(20.0)),
        ]);
        let placed = layout(&root, 300.0, 50.0);
        close(placed.children[0].rect.w, 50.0);
        close(placed.children[1].rect.x, 60.0);
        close(placed.children[1].rect.w, 85.0);
        close(placed.children[2].rect.x, 155.0);
        close(placed.children[2].rect.w, 85.0);
        close(placed.children[3].rect.x, 250.0);
        close(placed.children[3].rect.w, 50.0);
        close(placed.children[1].rect.h, 50.0);
    }

    #[test]
    fn grow_redistributes_space_when_a_child_hits_max_width() {
        let root = TestNode::boxed(Style::row()).with(vec![
            TestNode::boxed(Style::default().grow(1.0).max_width(100.0)),
            TestNode::boxed(Style::default().grow(1.0)),
        ]);
        let placed = layout(&root, 400.0, 40.0);
        close(placed.children[0].rect.w, 100.0);
        close(placed.children[1].rect.w, 300.0);
        close(placed.children[1].rect.x, 100.0);
    }

    #[test]
    fn shrink_keeps_total_main_size_within_the_row() {
        let root = TestNode::boxed(Style::row()).with(vec![
            TestNode::boxed(Style::default().width(100.0).height(20.0).shrink(1.0)),
            TestNode::boxed(Style::default().width(100.0).height(20.0).shrink(1.0)),
        ]);
        let placed = layout(&root, 150.0, 30.0);
        close(placed.children[0].rect.w, 75.0);
        close(placed.children[1].rect.w, 75.0);
        close(placed.children[1].rect.x, 75.0);
    }

    #[test]
    fn percent_sizes_and_min_max_constraints_are_resolved() {
        let root = TestNode::boxed(Style::column().align_items(Align::Start)).with(vec![
            TestNode::boxed(Style::default().width_percent(50.0).height_percent(25.0)),
            TestNode::boxed(Style::default().width(10.0).min_width(80.0).height(20.0)),
        ]);
        let placed = layout(&root, 200.0, 100.0);
        close(placed.children[0].rect.w, 100.0);
        close(placed.children[0].rect.h, 25.0);
        close(placed.children[1].rect.w, 80.0);
        close(placed.children[1].rect.h, 20.0);
        close(placed.children[1].rect.y, 25.0);
    }

    #[test]
    fn stretched_text_wraps_and_pushes_the_next_row_down() {
        let root = TestNode::boxed(Style::column().gap(5.0)).with(vec![
            TestNode::text("abcdefghijklmnopqrstuvwxyz"),
            TestNode::text("ok"),
        ]);
        let placed = layout(&root, 120.0, 160.0);
        close(placed.children[0].rect.w, 120.0);
        close(placed.children[0].rect.h, 60.0);
        close(placed.children[1].rect.y, 65.0);
        close(placed.children[1].rect.h, 20.0);
    }

    #[test]
    fn center_alignment_and_space_between_use_the_remaining_space() {
        let centered = TestNode::boxed(
            Style::row()
                .gap(10.0)
                .align_items(Align::Center)
                .justify_content(Justify::Center),
        )
        .with(vec![
            TestNode::boxed(Style::default().width(40.0).height(20.0)),
            TestNode::boxed(Style::default().width(60.0).height(20.0)),
        ]);
        let placed = layout(&centered, 300.0, 60.0);
        close(placed.children[0].rect.x, 95.0);
        close(placed.children[0].rect.y, 20.0);
        close(placed.children[1].rect.x, 145.0);
        close(placed.children[1].rect.y, 20.0);
        let spread =
            TestNode::boxed(Style::row().justify_content(Justify::SpaceBetween)).with(vec![
                TestNode::boxed(Style::default().width(40.0).height(20.0)),
                TestNode::boxed(Style::default().width(40.0).height(20.0)),
                TestNode::boxed(Style::default().width(40.0).height(20.0)),
            ]);
        let placed = layout(&spread, 300.0, 30.0);
        close(placed.children[0].rect.x, 0.0);
        close(placed.children[1].rect.x, 130.0);
        close(placed.children[2].rect.x, 260.0);
    }

    #[test]
    fn margins_occupy_space_inside_the_content_box() {
        let root = TestNode::boxed(Style::row().padding(10.0).gap(10.0)).with(vec![
            TestNode::boxed(
                Style::default()
                    .width(50.0)
                    .height(20.0)
                    .margin_xy(5.0, 0.0),
            ),
            TestNode::boxed(Style::default().width(50.0).height(20.0)),
        ]);
        let placed = layout(&root, 200.0, 60.0);
        close(placed.children[0].rect.x, 15.0);
        close(placed.children[0].rect.w, 50.0);
        close(placed.children[1].rect.x, 80.0);
    }

    #[test]
    fn auto_height_nested_column_includes_its_padding_and_gap() {
        let inner = TestNode::boxed(Style::column().padding(5.0).gap(5.0))
            .with(vec![TestNode::text("first"), TestNode::text("second")]);
        let root = TestNode::boxed(Style::column())
            .with(vec![inner, TestNode::boxed(Style::default().height(20.0))]);
        let placed = layout(&root, 200.0, 100.0);
        close(placed.children[0].rect.h, 55.0);
        close(placed.children[1].rect.y, 55.0);
        close(placed.children[1].rect.h, 20.0);
    }

    #[test]
    fn percent_basis_can_override_auto_basis() {
        let root = TestNode::boxed(Style::row().gap(10.0)).with(vec![
            TestNode::boxed(Style::default().basis_percent(25.0).height(20.0)),
            TestNode::boxed(Style::default().grow(1.0)),
        ]);
        let placed = layout(&root, 400.0, 30.0);
        close(placed.children[0].rect.w, 100.0);
        close(placed.children[1].rect.x, 110.0);
        close(placed.children[1].rect.w, 290.0);
    }

    #[test]
    fn wrap_row_breaks_into_multiple_lines_and_computes_total_height() {
        let root = TestNode::boxed(Style::row().wrap(true).gap(10.0).row_gap(6.0).padding(4.0))
            .with(vec![
                TestNode::boxed(Style::default().width(80.0).height(20.0)),
                TestNode::boxed(Style::default().width(80.0).height(24.0)),
                TestNode::boxed(Style::default().width(80.0).height(18.0)),
            ]);
        let placed = compute_content_layout(&root, 200.0, &MockMeter);
        // Inner width is 192: items 0 & 1 fit (80 + 10 + 80 = 170), item 2 wraps.
        close(placed.children[0].rect.x, 4.0);
        close(placed.children[0].rect.y, 4.0);
        close(placed.children[1].rect.x, 94.0);
        close(placed.children[1].rect.y, 4.0);
        close(placed.children[2].rect.x, 4.0);
        close(placed.children[2].rect.y, 34.0); // 4 + 24 + 6
        close(placed.rect.h, 56.0); // 4 + 24 + 6 + 18 + 4
    }

    #[test]
    fn fixed_grid_distributes_columns_and_stretches_row_heights() {
        let root = TestNode::boxed(
            Style::column()
                .grid(GridColumns::Fixed(2))
                .gap(10.0)
                .row_gap(8.0),
        )
        .with(vec![
            TestNode::boxed(Style::default()), // auto height, should stretch to 40
            TestNode::boxed(Style::default().height(40.0)),
            TestNode::boxed(Style::default().height(20.0)),
        ]);
        let placed = compute_content_layout(&root, 210.0, &MockMeter);
        close(placed.children[0].rect.w, 100.0);
        close(placed.children[0].rect.h, 40.0);
        close(placed.children[1].rect.x, 110.0);
        close(placed.children[1].rect.w, 100.0);
        close(placed.children[2].rect.x, 0.0);
        close(placed.children[2].rect.y, 48.0);
        close(placed.rect.h, 68.0);
    }

    #[test]
    fn auto_grid_adapts_column_count_to_container_width() {
        let make = || {
            TestNode::boxed(Style::column().grid(GridColumns::AutoFill(100.0)).gap(10.0)).with(
                vec![
                    TestNode::boxed(Style::default().height(30.0)),
                    TestNode::boxed(Style::default().height(30.0)),
                    TestNode::boxed(Style::default().height(30.0)),
                ],
            )
        };
        let wide = compute_content_layout(&make(), 350.0, &MockMeter);
        // 3 columns fit (3 * 100 + 2 * 10 = 320 <= 350)
        assert_eq!(wide.children[2].rect.y, 0.0);
        let narrow = compute_content_layout(&make(), 220.0, &MockMeter);
        // 2 columns fit (2 * 100 + 10 = 210 <= 220); item 2 wraps to row 2
        close(narrow.children[2].rect.y, 40.0);
    }

    struct ScrollNode {
        style: Style,
        children: Vec<ScrollNode>,
    }

    impl LayoutElement for ScrollNode {
        fn style(&self) -> &Style {
            &self.style
        }
        fn scrolls_y(&self) -> bool {
            true
        }
        fn children(&self) -> &[Self] {
            &self.children
        }
        fn measure(&self, _: Option<f32>, _: &dyn TextMeasure) -> Option<Size2> {
            None
        }
    }

    #[test]
    fn scroll_area_keeps_child_natural_height_without_shrinking() {
        let child = ScrollNode {
            style: Style::column(),
            children: vec![
                ScrollNode {
                    style: Style::default().height(120.0),
                    children: Vec::new(),
                },
                ScrollNode {
                    style: Style::default().height(180.0),
                    children: Vec::new(),
                },
            ],
        };
        let scroller = ScrollNode {
            style: Style::column().height(100.0),
            children: vec![child],
        };
        let placed = compute_content_layout(&scroller, 200.0, &MockMeter);
        close(placed.rect.h, 100.0);
        close(placed.children[0].rect.h, 300.0);
    }
}
