use super::text::preedit_preview;
use super::*;

struct DrawContext<'a> {
    parent_disabled: bool,
    target: &'a ID2D1HwndRenderTarget,
    fonts: &'a Fonts,
    palette: Palette,
    lifted: Option<(CustomRender, Rect, f32)>,
}

impl<M> Ui<M> {
    fn visual(&self, id: NodeId, disabled: bool) -> Visual {
        let aid = id.anim_id();
        Visual {
            hover: if disabled {
                0.0
            } else {
                self.anim.get(TrackId::new(aid, CH_HOVER))
            },
            press: if disabled {
                0.0
            } else {
                self.anim.get(TrackId::new(aid, CH_PRESS))
            },
            focus: if disabled {
                0.0
            } else {
                self.anim.get(TrackId::new(aid, CH_FOCUS))
            },
            disabled,
        }
    }

    /// Layout, hit-test, draw and update controls. Rebuild `view` from your
    /// model each frame; interaction state and motion stay inside `Ui`.
    pub fn paint(
        &mut self,
        view: &View<M>,
        target: &ID2D1HwndRenderTarget,
        fonts: &Fonts,
        palette: Palette,
        viewport: Size2,
    ) {
        self.paint_at(view, target, fonts, palette, viewport, 0.0, 0.0);
    }

    /// Paint a viewport whose top-left is at `(origin_x, origin_y)` in window
    /// coordinates. Clipped hits and IME coordinates use the same origin.
    #[allow(clippy::too_many_arguments)]
    pub fn paint_at(
        &mut self,
        view: &View<M>,
        target: &ID2D1HwndRenderTarget,
        fonts: &Fonts,
        palette: Palette,
        viewport: Size2,
        origin_x: f32,
        origin_y: f32,
    ) {
        let meter = DirectMeter { fonts };
        let layout = compute_layout(view, viewport, &meter);
        self.scroll_y = 0.0;
        self.scroll_max = 0.0;
        self.paint_layout(
            view, layout, target, fonts, palette, viewport, origin_x, origin_y,
        );
    }

    /// Paint a vertically scrollable page. Its root is laid out at natural
    /// height, clipped to `viewport`, and shifted by the offset retained from
    /// [`Self::wheel`]. Returns the maximum scroll offset for this frame.
    #[allow(clippy::too_many_arguments)]
    pub fn paint_scrolled_at(
        &mut self,
        view: &View<M>,
        target: &ID2D1HwndRenderTarget,
        fonts: &Fonts,
        palette: Palette,
        viewport: Size2,
        origin_x: f32,
        origin_y: f32,
    ) -> f32 {
        let meter = DirectMeter { fonts };
        let layout = compute_content_layout(view, viewport.width, &meter);
        self.scroll_max = (layout.rect.h - viewport.height).max(0.0);
        self.scroll_y = self.scroll_y.clamp(0.0, self.scroll_max);
        self.paint_layout(
            view, layout, target, fonts, palette, viewport, origin_x, origin_y,
        );
        self.scroll_max
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_layout(
        &mut self,
        view: &View<M>,
        layout: LayoutBox,
        target: &ID2D1HwndRenderTarget,
        fonts: &Fonts,
        palette: Palette,
        viewport: Size2,
        origin_x: f32,
        origin_y: f32,
    ) {
        let clip = Rect::new(origin_x, origin_y, viewport.width, viewport.height);
        let meter = DirectMeter { fonts };
        self.prepare_viewport(view, &layout, clip, &meter);
        self.draw_layout(view, layout, target, fonts, palette, clip);
    }

    pub(crate) fn draw_layout(
        &mut self,
        view: &View<M>,
        layout: LayoutBox,
        target: &ID2D1HwndRenderTarget,
        fonts: &Fonts,
        palette: Palette,
        clip: Rect,
    ) {
        let content_y = clip.y - self.scroll_y;
        self.prepared_at = paint::meter_stamp();
        let mut context = DrawContext {
            parent_disabled: false,
            target,
            fonts,
            palette,
            lifted: None,
        };
        // Focus rings animate up to 6 DIP outside layout bounds (plus stroke).
        // Keep hit testing on the viewport, but leave room for visual overflow.
        paint::clip_push(target, clip.inset(-7.0));
        self.draw(
            view,
            &layout,
            ROOT_SEED,
            0,
            Point {
                x: clip.x,
                y: content_y,
            },
            &mut context,
        );
        if let Some((render, rect, radius)) = context.lifted {
            let mut hits = Vec::new();
            let mut paint = widgets::Paint {
                target,
                fonts,
                palette,
                hits: &mut hits,
            };
            paint::shadow(target, rect, radius, &palette);
            render(&mut paint, rect, Visual::pressed());
            paint::stroke(
                target,
                rect.inset(0.75),
                (radius - 0.75).max(0.0),
                palette.accent,
                1.0,
                1.5,
            );
        }
        paint::clip_pop(target);
        // Draw floating popover overlay outside the page scroll clip.
        if let Some(pop) = &self.popover {
            let bounds = pop.bounds;
            let owner_id = pop.owner_id;
            if let Some(content) = find_popover_content(view, ROOT_SEED, 0, owner_id) {
                let pop_layout = pop.layout.clone();
                let mut scratch = Vec::new();
                let mut painter = widgets::Paint {
                    target,
                    fonts,
                    palette,
                    hits: &mut scratch,
                };
                paint::shadow(target, bounds, crate::theme::CARD_RADIUS, &palette);
                widgets::frame(
                    &mut painter,
                    bounds,
                    crate::theme::CARD_RADIUS,
                    palette.line,
                    1.0,
                    1.0,
                    palette.card,
                    1.0,
                );
                paint::clip_push(target, bounds.inset(-7.0));
                let mut overlay_ctx = DrawContext {
                    parent_disabled: false,
                    target,
                    fonts,
                    palette,
                    lifted: None,
                };
                self.draw(
                    content,
                    &pop_layout,
                    owner_id.0,
                    1,
                    Point {
                        x: bounds.x,
                        y: bounds.y,
                    },
                    &mut overlay_ctx,
                );
                paint::clip_pop(target);
            }
        }
        // Draw reactive modal overlay outside the page scroll clip.
        #[cfg(feature = "dialog")]
        if let Some(modal) = &self.modal {
            let bounds = modal.bounds;
            let owner_id = modal.owner_id;
            let scroll_y = modal.scroll_y;
            if let Some(content) = find_modal_content(view, ROOT_SEED, 0, owner_id) {
                let modal_layout = modal.layout.clone();
                let scrim = if palette.dark { 0.55 } else { 0.32 };
                paint::fill(target, clip, 0.0, [0x08, 0x10, 0x18], scrim);
                let mut scratch = Vec::new();
                let mut painter = widgets::Paint {
                    target,
                    fonts,
                    palette,
                    hits: &mut scratch,
                };
                paint::shadow(target, bounds, crate::theme::CARD_RADIUS, &palette);
                widgets::frame(
                    &mut painter,
                    bounds,
                    crate::theme::CARD_RADIUS,
                    palette.line,
                    1.0,
                    1.0,
                    palette.card,
                    1.0,
                );
                paint::clip_push(target, bounds.inset(-7.0));
                let mut overlay_ctx = DrawContext {
                    parent_disabled: false,
                    target,
                    fonts,
                    palette,
                    lifted: None,
                };
                self.draw(
                    content,
                    &modal_layout,
                    owner_id.0,
                    1,
                    Point {
                        x: bounds.x,
                        y: bounds.y - scroll_y,
                    },
                    &mut overlay_ctx,
                );
                paint::clip_pop(target);
            }
        }
        // Draw revealed hover tooltip on top of everything.
        if let Some((text, anchor)) = self.active_tooltip() {
            let reveal = self.anim.get(TrackId::new(TOOLTIP_TRACK_ID, CH_REVEAL));
            let meter = DirectMeter { fonts };
            let measured = meter.measure(&TextRequest {
                text,
                font: FontRole::Caption,
                max_width: Some((clip.w - 36.0).max(32.0)),
            });
            let w = (measured.width + 20.0).min((clip.w - 16.0).max(32.0));
            let h = (measured.height + 12.0).max(28.0);
            let placed = crate::geom::place_popup(anchor, w, h, clip, false);
            let mut scratch = Vec::new();
            let mut painter = widgets::Paint {
                target,
                fonts,
                palette,
                hits: &mut scratch,
            };
            widgets::tooltip_bubble(&mut painter, placed, text, reveal);
        }
        self.last_layout = Some(layout);
    }

    fn draw(
        &mut self,
        view: &View<M>,
        layout: &LayoutBox,
        parent: u64,
        index: usize,
        origin: Point,
        context: &mut DrawContext<'_>,
    ) {
        if view.opacity == 0.0 {
            return;
        }
        let target = context.target;
        let _opacity = paint::opacity_layer(target, view.opacity);
        let inactive = context.parent_disabled || view.disabled;
        let fonts = context.fonts;
        let palette = context.palette;
        let id = NodeId::child(parent, index, view.key.as_deref());
        let rect = Rect::new(
            origin.x + layout.rect.x,
            origin.y + layout.rect.y + view.offset_y,
            layout.rect.w,
            layout.rect.h,
        );
        match &view.kind {
            NodeKind::Container | NodeKind::Popover { .. } => {}
            #[cfg(feature = "dialog")]
            NodeKind::Modal { .. } => {}
            NodeKind::ScrollArea => {
                let state = self
                    .scroll_areas
                    .iter()
                    .find(|entry| entry.id == id)
                    .map(|entry| entry.state);
                let offset = state.map_or(0.0, |s| s.offset);
                if let (Some(child), Some(child_layout)) =
                    (view.children.first(), layout.children.first())
                {
                    paint::clip_push(target, rect);
                    let previous = std::mem::replace(&mut context.parent_disabled, inactive);
                    self.draw(
                        child,
                        child_layout,
                        id.0,
                        0,
                        Point {
                            x: rect.x,
                            y: rect.y - offset,
                        },
                        context,
                    );
                    context.parent_disabled = previous;
                    paint::clip_pop(target);
                }
                if let Some(state) = state {
                    draw_scrollbar(
                        target,
                        rect,
                        state.offset,
                        state.max,
                        state.content_h,
                        palette,
                    );
                }
                return;
            }
            #[cfg(feature = "virtual-list")]
            NodeKind::VirtualList { render_row, .. } => {
                let state = self
                    .scroll_areas
                    .iter()
                    .find(|entry| entry.id == id)
                    .map(|entry| entry.state);
                let cached = vec_map_get(&self.virtual_lists, &id)
                    .map(|c| (c.first, c.stride, c.pad_left, c.pad_top, c.layouts.clone()));
                if let (Some(state), Some((first, stride, pad_left, pad_top, layouts))) =
                    (state, cached)
                {
                    paint::clip_push(target, rect);
                    let previous = std::mem::replace(&mut context.parent_disabled, inactive);
                    for (idx, row_layout) in layouts.iter().enumerate() {
                        let row_index = first + idx;
                        let row_view = render_row(row_index);
                        let row_y = rect.y + pad_top + row_index as f32 * stride - state.offset;
                        self.draw(
                            &row_view,
                            row_layout,
                            id.0,
                            row_index,
                            Point {
                                x: rect.x + pad_left,
                                y: row_y,
                            },
                            context,
                        );
                    }
                    context.parent_disabled = previous;
                    paint::clip_pop(target);
                    draw_scrollbar(
                        target,
                        rect,
                        state.offset,
                        state.max,
                        state.content_h,
                        palette,
                    );
                }
                return;
            }
            NodeKind::Card => {
                widgets::card_background(target, rect, &palette);
                if view.click.is_some() && !inactive {
                    let visual = self.visual(id, false);
                    let alpha = (visual.hover * 0.45 + visual.press * 0.2).clamp(0.0, 1.0);
                    if alpha > 0.01 {
                        paint::fill(
                            target,
                            rect,
                            crate::theme::CARD_RADIUS,
                            palette.control_hover,
                            alpha,
                        );
                    }
                    if visual.focus > 0.01 {
                        paint::focus_ring(
                            target,
                            rect,
                            crate::theme::CARD_RADIUS,
                            palette.accent,
                            visual.focus,
                        );
                    }
                }
            }
            NodeKind::Badge { label, tone } => {
                let mut scratch = Vec::new();
                let mut paint = widgets::Paint {
                    target,
                    fonts,
                    palette,
                    hits: &mut scratch,
                };
                widgets::badge(&mut paint, rect, label, badge_color(palette, *tone));
            }
            NodeKind::Image { data, fit } => {
                let (dest, src) = match fit {
                    ImageFit::Contain => (rect.fit(data.width(), data.height()), None),
                    ImageFit::Fill => (rect, None),
                    ImageFit::Cover => (rect, cover_source_rect(data.width(), data.height(), rect)),
                };
                let _drawn = paint::image_cropped(
                    target,
                    data.key(),
                    data.rgba(),
                    data.width(),
                    data.height(),
                    dest,
                    src,
                    1.0,
                );
            }
            NodeKind::Progress(value) => {
                if self
                    .hit_clip
                    .is_none_or(|clip| intersect(rect, clip).is_some())
                {
                    widgets::progress_indicator(target, rect, &palette, *value, self.spinner_phase);
                }
            }
            NodeKind::Text {
                text,
                role,
                tint,
                align,
            } => {
                let format = match (role, align) {
                    (FontRole::Body, crate::ui::TextAlign::Center) => &fonts.body_center,
                    (FontRole::Caption, crate::ui::TextAlign::Center) => &fonts.caption_center,
                    (FontRole::Title, _) => &fonts.title,
                    (FontRole::Body, _) => &fonts.body,
                    (FontRole::Caption, _) => &fonts.caption,
                    (FontRole::Mono, _) => &fonts.area,
                };
                let ink = if let Some(tone) = tint {
                    palette.tinted_text(badge_color(palette, *tone))
                } else {
                    match role {
                        FontRole::Title | FontRole::Body => palette.text,
                        FontRole::Caption | FontRole::Mono => palette.muted,
                    }
                };
                match (role, align) {
                    (FontRole::Title | FontRole::Mono, crate::ui::TextAlign::Center) => {
                        paint::text_aligned(
                            target,
                            format,
                            text,
                            rect,
                            ink,
                            1.0,
                            windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT_CENTER,
                        );
                    }
                    (_, crate::ui::TextAlign::End) => {
                        paint::text_aligned(
                            target,
                            format,
                            text,
                            rect,
                            ink,
                            1.0,
                            windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT_TRAILING,
                        );
                    }
                    _ => paint::text(target, format, text, rect, ink, 1.0),
                }
            }
            NodeKind::Button {
                label,
                role,
                semantic,
                action,
                ..
            } => {
                if view.children.is_empty()
                    && self
                        .hit_clip
                        .is_some_and(|clip| intersect(rect, clip).is_none())
                {
                    return;
                }
                let disabled = inactive || action.is_none();
                let visual = self.visual(id, disabled);
                if *semantic == AccessibilityRole::Tab {
                    let selected = matches!(*role, crate::interact::Role::Primary);
                    draw_tab_item(target, fonts, palette, rect, label, selected, visual);
                } else {
                    let mut scratch = Vec::new();
                    let mut paint = widgets::Paint {
                        target,
                        fonts,
                        palette,
                        hits: &mut scratch,
                    };
                    widgets::button(&mut paint, rect, label, *role, visual, None);
                }
            }
            NodeKind::Switch { value, action } | NodeKind::SwitchRow { value, action } => {
                let disabled = inactive || action.is_none();
                let visual = self.visual(id, disabled);
                if matches!(view.kind, NodeKind::SwitchRow { .. }) && !disabled {
                    let alpha = (visual.hover * 0.6 + visual.press * 0.25).clamp(0.0, 1.0);
                    if alpha > 0.01 {
                        paint::fill(
                            target,
                            rect,
                            crate::theme::CONTROL_RADIUS,
                            palette.control_hover,
                            alpha,
                        );
                    }
                    if visual.focus > 0.01 {
                        paint::focus_ring(
                            target,
                            rect,
                            crate::theme::CONTROL_RADIUS,
                            palette.accent,
                            visual.focus,
                        );
                    }
                }
                let knob = if disabled {
                    if *value {
                        1.0
                    } else {
                        0.0
                    }
                } else {
                    self.anim.get(TrackId::new(id.anim_id(), CH_VALUE))
                };
                let mut scratch = Vec::new();
                let mut paint = widgets::Paint {
                    target,
                    fonts,
                    palette,
                    hits: &mut scratch,
                };
                let track = if matches!(view.kind, NodeKind::SwitchRow { .. }) {
                    let slot = layout.children[1].rect;
                    Rect::new(rect.x + slot.x, rect.y + slot.y, slot.w, slot.h)
                } else {
                    rect
                };
                widgets::switch(&mut paint, track, knob, visual, None);
            }
            NodeKind::Checkbox {
                mark,
                label,
                action,
            } => {
                let disabled = inactive || action.is_none();
                let visual = self.visual(id, disabled);
                let amount = if disabled {
                    if *mark == CheckMark::Off {
                        0.0
                    } else {
                        1.0
                    }
                } else {
                    self.anim.get(TrackId::new(id.anim_id(), CH_VALUE))
                };
                let mut scratch = Vec::new();
                let mut paint = widgets::Paint {
                    target,
                    fonts,
                    palette,
                    hits: &mut scratch,
                };
                widgets::checkbox(&mut paint, rect, *mark, amount, label, visual, None);
            }
            NodeKind::Radio {
                selected,
                label,
                action,
            } => {
                let disabled = inactive || action.is_none();
                let visual = self.visual(id, disabled);
                let amount = if disabled {
                    if *selected {
                        1.0
                    } else {
                        0.0
                    }
                } else {
                    self.anim.get(TrackId::new(id.anim_id(), CH_VALUE))
                };
                let mut scratch = Vec::new();
                let mut paint = widgets::Paint {
                    target,
                    fonts,
                    palette,
                    hits: &mut scratch,
                };
                widgets::radio(&mut paint, rect, amount, label, visual, None);
            }
            NodeKind::Slider { value, on_change } => {
                let disabled = inactive || on_change.is_none();
                let visual = self.visual(id, disabled);
                let shown = if disabled {
                    value.clamp(0.0, 1.0)
                } else {
                    self.anim.get(TrackId::new(id.anim_id(), CH_VALUE))
                };
                let mut scratch = Vec::new();
                let mut paint = widgets::Paint {
                    target,
                    fonts,
                    palette,
                    hits: &mut scratch,
                };
                widgets::slider(&mut paint, rect, shown, visual, None);
            }
            NodeKind::TextInput {
                value,
                placeholder,
                on_change,
                ..
            } => {
                let disabled = inactive || on_change.is_none();
                let visual = self.visual(id, disabled);
                let editing = !disabled && self.focus == Some(id);
                let caret = editing.then(|| {
                    vec_map_get(&self.text_cursors, &id)
                        .map_or(value.chars().count(), |cursor| cursor.caret)
                        .min(value.chars().count())
                });
                let preview = self
                    .preedit
                    .as_ref()
                    .filter(|(owner, _, _)| *owner == id)
                    .map(|(_, text, cursor)| {
                        let selected =
                            vec_map_get(&self.text_cursors, &id).is_some_and(|c| c.selected_all);
                        preedit_preview(value, caret.unwrap_or(0), selected, text, *cursor)
                    });
                let (value, caret) = preview
                    .as_ref()
                    .map_or((value.as_str(), caret), |(text, cursor)| {
                        (text.as_str(), Some(*cursor))
                    });
                let mut scratch = Vec::new();
                let mut paint = widgets::Paint {
                    target,
                    fonts,
                    palette,
                    hits: &mut scratch,
                };
                widgets::text_field(&mut paint, rect, value, placeholder, caret, visual, None);
                if let Some((_, text, _)) =
                    self.preedit.as_ref().filter(|(owner, _, _)| *owner == id)
                {
                    let selected =
                        vec_map_get(&self.text_cursors, &id).is_some_and(|c| c.selected_all);
                    let start = if selected {
                        0
                    } else {
                        vec_map_get(&self.text_cursors, &id).map_or(0, |c| c.caret)
                    };
                    let left = rect.x + 12.0 + paint::text_prefix_width(value, start);
                    let right = rect.x
                        + 12.0
                        + paint::text_prefix_width(value, start + text.chars().count());
                    paint::clip_push(target, rect.inset(8.0));
                    paint::line(
                        target,
                        left,
                        rect.bottom() - 8.0,
                        right,
                        rect.bottom() - 8.0,
                        palette.text,
                        1.0,
                        1.0,
                    );
                    paint::clip_pop(target);
                }
                if let Some(index) = caret {
                    let x = rect.x + 12.0 + paint::text_prefix_width(value, index);
                    if vec_map_get(&self.text_cursors, &id)
                        .is_some_and(|cursor| cursor.selected_all)
                        && !value.is_empty()
                        && preview.is_none()
                    {
                        let width = paint::text_prefix_width(value, value.chars().count())
                            .min(rect.w - 20.);
                        paint::fill(
                            target,
                            Rect::new(rect.x + 12., rect.y + 8., width, rect.h - 16.),
                            2.,
                            palette.accent,
                            0.25,
                        );
                    }
                    self.text_caret =
                        Some(Rect::new(x, rect.y + 8.0, 1.5, (rect.h - 16.0).max(8.0)));
                }
            }
            #[cfg(feature = "text-area")]
            NodeKind::TextArea {
                value,
                placeholder,
                on_change,
            } => {
                let disabled = inactive || on_change.is_none();
                let visual = self.visual(id, disabled);
                let editing = !disabled && self.focus == Some(id);
                let mut scratch = Vec::new();
                let mut paint = widgets::Paint {
                    target,
                    fonts,
                    palette,
                    hits: &mut scratch,
                };
                let edit = vec_map_or_insert_with(&mut self.text_edits, id, TextEdit::default);
                let mut preview = self
                    .preedit
                    .as_ref()
                    .filter(|(owner, _, _)| *owner == id)
                    .map(|(_, text, cursor)| edit.preedit_preview(value, text, *cursor));
                let (value, edit, underline) = match preview.as_mut() {
                    Some((text, preview, range)) => (text.as_str(), preview, Some(range.clone())),
                    None => (value.as_str(), edit, None),
                };
                let _height = text_edit::text_area(
                    &mut paint,
                    rect,
                    value,
                    placeholder,
                    edit,
                    editing,
                    visual,
                    None,
                );
                if editing {
                    self.text_caret = edit.caret_rect(value);
                }
                if let Some(range) = underline {
                    let inner = rect.inset(10.0);
                    paint::clip_push(target, inner);
                    paint::area_underline(target, value, inner, edit.scroll(), range, palette.text);
                    paint::clip_pop(target);
                }
            }
            NodeKind::Swatch { color } => {
                paint::fill(target, rect, 6.0, *color, 1.0);
                paint::stroke(target, rect, 6.0, palette.line, 1.0, 1.0);
            }
            NodeKind::ColorChoice {
                color,
                selected,
                action,
            } => {
                let disabled = inactive || action.is_none();
                let visual = self.visual(id, disabled);
                let mut scratch = Vec::new();
                let mut paint = widgets::Paint {
                    target,
                    fonts,
                    palette,
                    hits: &mut scratch,
                };
                widgets::color_choice(&mut paint, rect, visual, *color, *selected);
            }
            NodeKind::Custom { render, action } => {
                let mut rect = rect;
                if let (Some(drag), Some(key)) = (&self.reorder, &view.key) {
                    if let Some((position, lifted)) = drag.position(key) {
                        if lifted {
                            context.lifted = Some((render.clone(), position, drag.radius));
                            return;
                        }
                        rect = position;
                    }
                }
                let disabled = inactive || action.is_none();
                let visual = self.visual(id, disabled);
                let mut scratch = Vec::new();
                let mut paint = widgets::Paint {
                    target,
                    fonts,
                    palette,
                    hits: &mut scratch,
                };
                render(&mut paint, rect, visual);
            }
            NodeKind::Divider { .. } => paint::fill(target, rect, 0.0, palette.line, 1.0),
        }
        let previous = std::mem::replace(&mut context.parent_disabled, inactive);
        for (child_index, (child, child_layout)) in
            view.children.iter().zip(layout.children.iter()).enumerate()
        {
            self.draw(
                child,
                child_layout,
                id.0,
                child_index,
                Point {
                    x: rect.x,
                    y: rect.y,
                },
                context,
            );
        }
        context.parent_disabled = previous;
    }
}

fn cover_source_rect(width: u32, height: u32, dest: Rect) -> Option<Rect> {
    if width == 0 || height == 0 || dest.w <= 0.0 || dest.h <= 0.0 {
        return None;
    }
    let sw = width as f32;
    let sh = height as f32;
    let src_ratio = sw / sh;
    let dst_ratio = dest.w / dest.h;
    if src_ratio > dst_ratio {
        let crop_w = sh * dst_ratio;
        Some(Rect::new((sw - crop_w) * 0.5, 0.0, crop_w, sh))
    } else {
        let crop_h = sw / dst_ratio;
        Some(Rect::new(0.0, (sh - crop_h) * 0.5, sw, crop_h))
    }
}

fn badge_color(palette: Palette, tone: BadgeTone) -> [u8; 3] {
    match tone {
        BadgeTone::Neutral => palette.muted,
        BadgeTone::Accent => palette.accent,
        BadgeTone::Success => palette.charge,
        BadgeTone::Warn => palette.warn,
        BadgeTone::Danger => palette.bad,
    }
}

fn draw_tab_item(
    target: &ID2D1HwndRenderTarget,
    fonts: &Fonts,
    palette: Palette,
    rect: Rect,
    label: &str,
    selected: bool,
    visual: Visual,
) {
    let radius = crate::theme::CONTROL_RADIUS;
    if selected {
        let base = crate::geom::mix(
            palette.card,
            palette.control_hover,
            if palette.dark { 0.85 } else { 0.65 },
        );
        let fill = crate::geom::mix(base, palette.accent, if palette.dark { 0.14 } else { 0.08 });
        let fill = if visual.disabled {
            fill
        } else {
            crate::geom::mix(
                fill,
                palette.control_hover,
                (visual.hover * 0.35 + visual.press * 0.25).clamp(0.0, 1.0),
            )
        };
        paint::fill(
            target,
            rect,
            radius,
            fill,
            if visual.disabled { 0.55 } else { 1.0 },
        );
    } else if !visual.disabled {
        let alpha = (visual.hover * 0.65 + visual.press * 0.25).clamp(0.0, 1.0);
        if alpha > 0.01 {
            paint::fill(target, rect, radius, palette.control_hover, alpha);
        }
    }

    let ink = if visual.disabled {
        palette.muted
    } else if selected || visual.hover > 0.2 {
        palette.text
    } else {
        palette.muted
    };
    let text_alpha = if visual.disabled { 0.55 } else { 1.0 };

    if rect.w >= 112.0 {
        if selected {
            let pill_h = (rect.h - 14.0).clamp(12.0, 18.0);
            let pill = Rect::new(rect.x + 2.0, rect.y + (rect.h - pill_h) * 0.5, 3.0, pill_h);
            paint::fill(target, pill, 1.5, palette.accent, text_alpha);
        }
        let text_rect = Rect::new(rect.x + 14.0, rect.y, (rect.w - 22.0).max(0.0), rect.h);
        paint::text(target, &fonts.body, label, text_rect, ink, text_alpha);
    } else {
        if selected {
            let pill_w = (rect.w - 20.0).clamp(16.0, 32.0);
            let pill = Rect::new(
                rect.x + (rect.w - pill_w) * 0.5,
                rect.bottom() - 3.5,
                pill_w,
                3.0,
            );
            paint::fill(target, pill, 1.5, palette.accent, text_alpha);
        }
        paint::text(target, &fonts.body_center, label, rect, ink, text_alpha);
    }

    if !visual.disabled {
        paint::focus_ring(target, rect, radius, palette.accent, visual.focus);
    }
}

fn draw_scrollbar(
    target: &ID2D1HwndRenderTarget,
    rect: Rect,
    offset: f32,
    max: f32,
    content_h: f32,
    palette: Palette,
) {
    if max <= 0.5 || rect.h <= 16.0 || content_h <= rect.h {
        return;
    }
    let track_h = (rect.h - 8.0).max(8.0);
    let thumb_h = ((rect.h / content_h) * track_h).clamp(24.0, track_h);
    let travel = (track_h - thumb_h).max(0.0);
    let frac = (offset / max).clamp(0.0, 1.0);
    let thumb = Rect::new(
        rect.right() - 7.0,
        rect.y + 4.0 + travel * frac,
        4.0,
        thumb_h,
    );
    paint::fill(target, thumb, 2.0, palette.muted, 0.38);
}

fn find_popover_content<M>(
    view: &View<M>,
    parent: u64,
    index: usize,
    target: NodeId,
) -> Option<&View<M>> {
    let id = NodeId::child(parent, index, view.key.as_deref());
    if let NodeKind::Popover {
        open: true,
        content: Some(content),
        ..
    } = &view.kind
    {
        if id == target {
            return Some(content.as_ref());
        }
    }
    for (child_index, child) in view.children.iter().enumerate() {
        if let Some(found) = find_popover_content(child, id.0, child_index, target) {
            return Some(found);
        }
    }
    None
}

#[cfg(feature = "dialog")]
fn find_modal_content<M>(
    view: &View<M>,
    parent: u64,
    index: usize,
    target: NodeId,
) -> Option<&View<M>> {
    let id = NodeId::child(parent, index, view.key.as_deref());
    if let NodeKind::Modal {
        open: true,
        content: Some(content),
        ..
    } = &view.kind
    {
        if id == target {
            return Some(content.as_ref());
        }
    }
    for (child_index, child) in view.children.iter().enumerate() {
        if let Some(found) = find_modal_content(child, id.0, child_index, target) {
            return Some(found);
        }
    }
    None
}
