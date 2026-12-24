use super::super::layout::{Align, FontRole, LayoutElement, Style, TextMeasure, TextRequest};
use super::text::preedit_preview;
use super::*;
use std::time::Duration;

#[test]
fn ime_preview_is_transient_and_commit_replaces_selection_once() {
    let view = View::text_input("VK M5", "name", Msg::Text)
        .key("name")
        .width(220.0);
    let mut ui = ui_with(&view);
    let rect = hit(&ui, "name");
    ui.pointer_down(rect.x + 15.0, rect.y + 10.0);
    ui.pointer_up(rect.x + 15.0, rect.y + 10.0);
    ui.key_with_modifiers(0x41, false, true);
    assert!(ui.inline_ime());
    ui.ime_preedit("nan'k", 3);
    assert_eq!(
        ui.focus.and_then(|id| ui.text_value(id)).as_deref(),
        Some("VK M5")
    );
    assert!(ui.take_events().is_empty());
    ui.ime_preedit("", 0);
    assert!(
        ui.take_events().is_empty(),
        "cancelling cannot edit the name"
    );
    ui.ime_preedit("ni", 2);
    ui.ime_commit("你");
    assert_eq!(ui.take_events().len(), 1);
    assert_eq!(
        ui.focus.and_then(|id| ui.text_value(id)).as_deref(),
        Some("你")
    );
    assert!(ui.preedit.is_none());
    assert_eq!(
        preedit_preview("A🦀B", 2, false, "你好", 1),
        ("A🦀你好B".into(), 3)
    );
    ui.set_focus(None);
    assert!(!ui.inline_ime());
}

#[cfg(feature = "text-area")]
#[test]
fn multiline_ime_commits_once_and_filtered_fields_keep_their_rules() {
    let view = View::text_area("{\n  \"名称\": \"鼠标\"\n}", "protocol", Msg::Text)
        .key("protocol")
        .width(240.0)
        .height(140.0);
    let mut ui = ui_with(&view);
    ui.key(0x09, false);
    assert!(ui.inline_ime());
    ui.key_with_modifiers(0x41, false, true);
    ui.ime_preedit("zhong'wen", 5);
    assert!(ui.take_events().is_empty());
    ui.ime_preedit("", 0);
    assert!(ui.take_events().is_empty());
    ui.ime_preedit("zhong'wen", 9);
    ui.ime_commit("中文\n第二行");
    let events = ui.take_events();
    assert!(
        matches!(events.as_slice(), [UiEvent { message: Msg::Text(text), .. }] if text == "中文\n第二行")
    );
    assert!(ui.preedit.is_none());
    for filter in [TextFilter::Digits, TextFilter::HexColor] {
        let view = View::text_input("12", "filtered", Msg::Text)
            .key("filtered")
            .text_filter(filter)
            .width(96.0);
        let mut ui = ui_with(&view);
        ui.key(0x09, false);
        assert!(ui.inline_ime());
        ui.ime_preedit("zhong", 5);
        ui.ime_commit("中");
        assert!(ui.take_events().is_empty());
        assert_eq!(
            ui.focus.and_then(|id| ui.text_value(id)).as_deref(),
            Some("12")
        );
    }
}

struct Meter;
impl TextMeasure for Meter {
    fn measure(&self, request: &TextRequest<'_>) -> Size2 {
        let width = request.text.chars().count() as f32 * 12.0;
        if let Some(max_width) = request.max_width {
            let lines = ((width / max_width.max(1.0)).ceil()).max(1.0);
            Size2::new(width.min(max_width), lines * 20.0)
        } else {
            Size2::new(width, 20.0)
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Save,
    Move(String, String),
    Toggle,
    Size(f32),
    Text(String),
}

const VIEWPORT: Size2 = Size2::new(400.0, 220.0);

fn sample() -> View<Msg> {
    View::column()
        .padding(10.0)
        .gap(10.0)
        .child(
            View::row()
                .gap(10.0)
                .child(
                    View::button("保存", Msg::Save)
                        .key("save")
                        .width(80.0)
                        .height(34.0),
                )
                .child(View::toggle(false, Msg::Toggle).key("toggle"))
                .child(
                    View::slider(0.5, Msg::Size)
                        .key("size")
                        .width(100.0)
                        .height(26.0),
                ),
        )
        .child(View::caption("状态").key("status"))
}

fn cards([a, b, c]: [&str; 3]) -> View<Msg> {
    let card = |key: &str| {
        View::custom(100.0, 40.0, |_, _, _| {})
            .key(format!("card-{key}"))
            .on_click(Msg::Save)
    };
    View::column()
        .gap(10.0)
        .child(
            View::row()
                .height(40.0)
                .gap(10.0)
                .child(card(a))
                .child(card(b)),
        )
        .child(View::row().height(40.0).child(card(c)))
}

#[test]
fn reorder_tracks_grab_point_slides_across_rows_and_lands_by_key() -> Result<(), &'static str> {
    let mut ui = Ui::new();
    let view = cards(["a", "b", "c"]);
    ui.prepare_scrolled(&view, VIEWPORT, &Meter);
    ui.pointer_down(12.0, 10.0);
    ui.begin_reorder("card-", 8.0, Msg::Move);
    ui.pointer_move(32.0, 70.0);
    ui.tick(Instant::now() + Duration::from_millis(80), 0.08);
    ui.prepare_scrolled(&view, VIEWPORT, &Meter);
    let drag = ui.reorder.as_ref().ok_or("missing drag")?;
    assert_eq!(
        drag.position("card-a"),
        Some((Rect::new(20.0, 60.0, 100.0, 40.0), true))
    );
    let (b, _) = drag.position("card-b").ok_or("missing b")?;
    let (c, _) = drag.position("card-c").ok_or("missing c")?;
    assert!(b.x > 0.0 && b.x < 110.0);
    assert!(c.x > 0.0 && c.x < 110.0 && c.y > 0.0 && c.y < 50.0);
    assert!(ui.take_events().is_empty());
    ui.pointer_up(32.0, 70.0);
    let events = ui.take_events();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].message, Msg::Move("a".into(), "c".into()));
    let committed = cards(["b", "c", "a"]);
    ui.prepare_scrolled(&committed, VIEWPORT, &Meter);
    ui.tick(Instant::now() + Duration::from_millis(80), 0.08);
    let (a, _) = ui
        .reorder
        .as_ref()
        .and_then(|d| d.position("card-a"))
        .ok_or("missing landing")?;
    assert!(a.x > 0.0 && a.x < 20.0 && a.y > 50.0 && a.y < 60.0);
    ui.tick(Instant::now() + Duration::from_secs(1), 0.05);
    ui.prepare_scrolled(&committed, VIEWPORT, &Meter);
    assert!(ui.reorder.is_none());
    assert!(!ui.wants_frames());
    Ok(())
}

#[test]
fn cancelling_from_the_handle_keeps_the_card_visible_and_restores_order() -> Result<(), &'static str>
{
    let mut ui = Ui::new();
    let view = cards(["a", "b", "c"]);
    ui.prepare_scrolled(&view, VIEWPORT, &Meter);
    ui.pointer_down(95.0, 60.0);
    ui.begin_reorder("card-", 8.0, Msg::Move);
    ui.pointer_move(30.0, 20.0);
    let drag = ui.reorder.as_ref().ok_or("missing drag")?;
    assert_eq!(
        drag.position("card-c"),
        Some((Rect::new(0.0, 10.0, 100.0, 40.0), true))
    );
    ui.cancel_pointer();
    ui.prepare_scrolled(&view, VIEWPORT, &Meter);
    ui.tick(Instant::now() + Duration::from_secs(1), 0.05);
    ui.prepare_scrolled(&view, VIEWPORT, &Meter);
    assert!(ui.reorder.is_none());
    assert!(ui.take_events().is_empty());
    Ok(())
}

#[test]
fn returning_drag_does_not_click_but_small_pointer_jitter_does() {
    let mut ui = Ui::new();
    let view = cards(["a", "b", "c"]);
    ui.prepare_scrolled(&view, VIEWPORT, &Meter);
    ui.pointer_down(12.0, 10.0);
    ui.begin_reorder("card-", 8.0, Msg::Move);
    ui.pointer_move(130.0, 10.0);
    ui.pointer_move(12.0, 10.0);
    ui.pointer_up(12.0, 10.0);
    assert!(ui.take_events().is_empty());
    ui.pointer_down(12.0, 10.0);
    ui.begin_reorder("card-", 8.0, Msg::Move);
    ui.pointer_up(13.0, 11.0);
    assert_eq!(ui.take_events()[0].message, Msg::Save);
}

#[test]
fn cancelled_press_cannot_activate_on_return() {
    let mut ui = ui_with(&sample());
    let rect = hit(&ui, "save");
    let other = hit(&ui, "toggle");
    ui.pointer_down(rect.x + 2.0, rect.y + 2.0);
    assert_eq!(ui.drag_keys(rect.x + 2.0, rect.y + 2.0), None);
    assert_eq!(
        ui.drag_keys(other.x + 2.0, other.y + 2.0),
        Some(("save", "toggle"))
    );
    ui.cancel_pointer();
    assert_eq!(ui.drag_keys(other.x + 2.0, other.y + 2.0), None);
    ui.pointer_up(rect.x + 2.0, rect.y + 2.0);
    assert!(ui.take_events().is_empty());
}

#[test]
fn replaced_controls_do_not_accumulate_tracks() {
    let mut ui = Ui::new();
    for i in 0..512 {
        let view = View::toggle(true, Msg::Toggle).key(format!("item-{i}"));
        ui.prepare_scrolled(&view, VIEWPORT, &Meter);
        assert_eq!(ui.anim.track_count(), 4);
    }
    ui.prepare_scrolled(&View::column(), VIEWPORT, &Meter);
    assert_eq!(ui.anim.track_count(), 0);
}

fn ui_with(view: &View<Msg>) -> Ui<Msg> {
    let mut ui = Ui::new();
    ui.prepare_for_test(view, VIEWPORT, &Meter);
    ui
}

fn hit(ui: &Ui<Msg>, key: &str) -> Rect {
    let needle = Some(key.to_owned());
    let control = ui.controls.iter().find(|(_, entry)| entry.key == needle);
    assert!(control.is_some(), "missing control {key}");
    let Some((id, _)) = control else {
        return Rect::new(0.0, 0.0, 0.0, 0.0);
    };
    let hit = ui.hit_of(*id);
    assert!(hit.is_some(), "missing hit {key}");
    hit.map(|value| value.rect)
        .unwrap_or(Rect::new(0.0, 0.0, 0.0, 0.0))
}

#[test]
fn click_emits_the_button_action_with_stable_key() {
    let view = sample();
    let mut ui = ui_with(&view);
    let rect = hit(&ui, "save");
    let (x, y) = (rect.x + 10.0, rect.y + 10.0);
    ui.pointer_move(x, y);
    assert_eq!(ui.focused(), None);
    ui.pointer_down(x, y);
    assert!(ui.focused().is_some());
    ui.pointer_up(x, y);
    let events = ui.take_events();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].key.as_deref(), Some("save"));
    assert_eq!(events[0].message, Msg::Save);
    assert!(ui.take_events().is_empty());
}

#[test]
fn release_outside_or_disabled_button_does_not_emit() {
    let view = sample();
    let mut ui = ui_with(&view);
    let rect = hit(&ui, "save");
    ui.pointer_down(rect.x + 10.0, rect.y + 10.0);
    ui.pointer_up(rect.right() + 50.0, rect.y + 10.0);
    assert!(ui.take_events().is_empty());
    let disabled =
        View::<Msg>::column().child(View::button("保存", Msg::Save).key("save").disabled(true));
    let mut ui = ui_with(&disabled);
    let layout = ui.last_layout.as_ref();
    assert!(layout.is_some());
    ui.pointer_down(20.0, 20.0);
    ui.pointer_up(20.0, 20.0);
    assert!(!ui.key(0x09, false));
    assert!(ui.take_events().is_empty());
}

#[test]
fn toggle_emits_its_action_on_release() {
    let view = sample();
    let mut ui = ui_with(&view);
    let rect = hit(&ui, "toggle");
    let (x, y) = (rect.x + 5.0, rect.y + 5.0);
    ui.pointer_down(x, y);
    ui.pointer_up(x, y);
    let events = ui.take_events();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].message, Msg::Toggle);
    assert_eq!(events[0].key.as_deref(), Some("toggle"));
}

#[test]
fn slider_emits_on_down_drag_and_not_on_up() {
    let view = sample();
    let mut ui = ui_with(&view);
    let rect = hit(&ui, "size");
    let start_x = rect.x + 8.0 + (rect.w - 16.0) * 0.5;
    let end_x = rect.x + 8.0 + (rect.w - 16.0) * 0.75;
    let y = rect.y + rect.h * 0.5;
    ui.pointer_down(start_x, y);
    ui.pointer_move(end_x, y);
    ui.pointer_up(end_x, y);
    let events = ui.take_events();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].key.as_deref(), Some("size"));
    let values: Vec<f32> = events
        .iter()
        .filter_map(|event| match &event.message {
            Msg::Size(value) => Some(*value),
            _ => None,
        })
        .collect();
    assert_eq!(values.len(), 2);
    assert!((values[0] - 0.5).abs() < 0.02, "first {}", values[0]);
    assert!((values[1] - 0.75).abs() < 0.02, "second {}", values[1]);
}

#[test]
fn keyboard_tab_activates_and_adjusts_without_a_pointer() {
    let view = sample();
    let mut ui = ui_with(&view);
    assert!(ui.key(0x09, false));
    assert!(ui.key(0x0D, false));
    assert!(ui.key(0x09, false));
    assert!(ui.key(0x20, false));
    assert!(ui.key(0x09, false));
    assert!(ui.key(0x27, false));
    assert!(ui.key(0x27, true));
    let events = ui.take_events();
    assert_eq!(events.len(), 4);
    assert_eq!(events[0].message, Msg::Save);
    assert_eq!(events[1].message, Msg::Toggle);
    let values: Vec<f32> = events
        .iter()
        .filter_map(|event| match &event.message {
            Msg::Size(value) => Some(*value),
            _ => None,
        })
        .collect();
    assert_eq!(values.len(), 2);
    assert!((values[0] - 0.55).abs() < 0.0001, "first {}", values[0]);
    assert!((values[1] - 0.65).abs() < 0.0001, "second {}", values[1]);
    assert!(ui.key(0x1B, false));
    assert_eq!(ui.focused(), None);
}

#[test]
fn keyboard_focus_reveals_controls_below_the_fold_and_back() {
    let mut view = View::<Msg>::column().padding(10.0).gap(8.0);
    for index in 0..8 {
        view = view.child(
            View::button(format!("Action {index}"), Msg::Save)
                .key(format!("action-{index}"))
                .height(40.0),
        );
    }
    let viewport = Size2::new(240.0, 120.0);
    let mut ui = Ui::new();
    let maximum = ui.prepare_scrolled(&view, viewport, &Meter);
    assert!(maximum > 0.0, "fixture must overflow the viewport");
    assert!(
        ui.accessibility_node("action-7")
            .is_some_and(|node| { node.role == AccessibilityRole::Button && !node.visible }),
        "offscreen controls remain in the semantic tree but are marked hidden"
    );
    for _ in 0..8 {
        assert!(ui.key(0x09, false));
        ui.prepare_scrolled_for_test(&view, viewport, &Meter);
    }
    assert_eq!(ui.focused_key(), Some("action-7"));
    assert!(
        ui.scroll_offset() > 0.0,
        "reaching the last row scrolls the page"
    );
    assert!(ui
        .accessibility_node("action-7")
        .is_some_and(|node| node.focused && node.visible));
    let last = hit(&ui, "action-7");
    assert!(last.y >= 0.0 && last.bottom() <= viewport.height);
    assert!(ui.key(0x0D, false));
    assert_eq!(ui.take_events()[0].message, Msg::Save);
    assert!(ui.key(0x09, false), "Tab wraps back to the first row");
    ui.prepare_scrolled_for_test(&view, viewport, &Meter);
    assert_eq!(ui.focused_key(), Some("action-0"));
    assert!(
        ui.scroll_offset() < maximum,
        "wrapping back scrolls upward, keeping the row inside the eight-pixel margin"
    );
    let first = hit(&ui, "action-0");
    assert!(first.y >= 8.0 && first.bottom() <= viewport.height);
    assert!(ui.key(0x09, true), "Shift+Tab wraps to the last row again");
    ui.prepare_scrolled_for_test(&view, viewport, &Meter);
    assert_eq!(ui.focused_key(), Some("action-7"));
    assert!(ui.scroll_offset() > 0.0);
    assert!(ui.key(0x09, true), "backward focus stays within viewport");
    ui.prepare_scrolled_for_test(&view, viewport, &Meter);
    assert_eq!(ui.focused_key(), Some("action-6"));
    let previous = hit(&ui, "action-6");
    assert!(previous.bottom() <= viewport.height);
}

#[cfg(feature = "text-area")]
#[test]
fn accessibility_snapshot_reports_roles_names_states_and_values() {
    let view = View::<Msg>::column()
        .padding(10.0)
        .gap(8.0)
        .child(
            View::button("保存", Msg::Save)
                .key("save")
                .accessible_name("保存设置")
                .accessible_description("写入配置"),
        )
        .child(
            View::toggle(true, Msg::Toggle)
                .key("notify")
                .accessible_name("低电量通知"),
        )
        .child(
            View::slider(0.25, Msg::Size)
                .key("size")
                .accessible_name("图标大小")
                .width(100.0),
        )
        .child(
            View::text_input("12a", "输入秒数", Msg::Text)
                .key("seconds")
                .accessible_name("刷新间隔")
                .text_filter(TextFilter::Digits),
        )
        .child(
            View::text_area("one\ntwo", "协议", Msg::Text)
                .key("protocol")
                .accessible_name("协议内容")
                .width(200.0)
                .height(50.0),
        )
        .child(
            View::button("删除", Msg::Save)
                .key("unavailable")
                .disabled(true),
        )
        .child(View::text("说明文字"));
    let mut ui = ui_with(&view);
    let nodes = ui.accessibility();
    assert_eq!(
        nodes.len(),
        8,
        "root and seven leaf controls are all described"
    );
    let save = ui.accessibility_node("save");
    assert!(save.is_some_and(|node| {
        node.role == AccessibilityRole::Button
            && node.name == "保存设置"
            && node.description.as_deref() == Some("写入配置")
            && node.enabled
            && node.visible
            && !node.focused
    }));
    assert!(ui.accessibility_node("notify").is_some_and(|node| {
        node.role == AccessibilityRole::Switch
            && node.name == "低电量通知"
            && node.checked == Some(true)
    }));
    assert!(ui.accessibility_node("size").is_some_and(|node| {
        node.role == AccessibilityRole::Slider
            && node.name == "图标大小"
            && node.numeric_value == Some(0.25)
            && node.value.as_deref() == Some("25%")
    }));
    assert!(ui.accessibility_node("seconds").is_some_and(|node| {
        node.role == AccessibilityRole::TextInput
            && node.name == "刷新间隔"
            && node.value.as_deref() == Some("12")
    }));
    assert!(ui.accessibility_node("protocol").is_some_and(|node| {
        node.role == AccessibilityRole::TextArea && node.value.as_deref() == Some("one\ntwo")
    }));
    assert!(ui.accessibility_node("unavailable").is_some_and(|node| {
        node.role == AccessibilityRole::Button && node.name == "删除" && !node.enabled
    }));
    assert!(ui.accessibility().iter().any(|node| {
        node.parent.is_some() && node.role == AccessibilityRole::Text && node.name == "说明文字"
    }));
    assert!(ui.accessibility()[0].parent.is_none());
    assert!(ui.key(0x09, false));
    ui.prepare_scrolled(&view, VIEWPORT, &Meter);
    assert!(ui
        .accessibility_node("save")
        .is_some_and(|node| node.focused));
}

#[test]
fn hover_animation_requests_frames_then_settles() {
    let view = sample();
    let mut ui = ui_with(&view);
    let rect = hit(&ui, "save");
    ui.pointer_move(rect.x + 5.0, rect.y + 5.0);
    assert!(ui.hovered().is_some());
    assert!(ui.wants_frames());
    let now = Instant::now();
    ui.tick(now + Duration::from_secs(1), 1.0);
    assert!(!ui.wants_frames());
    ui.pointer_leave();
    assert_eq!(ui.hovered(), None);
    assert!(ui.wants_frames());
}

#[test]
fn layout_keeps_its_style_on_a_view_and_children_are_offset_by_padding() {
    let view = sample();
    let ui = ui_with(&view);
    assert!(ui.last_layout().is_some(), "missing layout");
    if let Some(layout) = ui.last_layout() {
        assert!((layout.rect.w - 400.0).abs() < 0.01);
        assert!((layout.children[0].rect.x - 10.0).abs() < 0.01);
        let status = &layout.children[1];
        assert!((status.rect.x - 10.0).abs() < 0.01);
        assert!(status.rect.y > 10.0);
    }
}

#[test]
fn styled_views_carry_align_and_grow() {
    let view = View::<Msg>::row()
        .align_items(Align::Center)
        .gap(5.0)
        .child(View::text("a"))
        .child(View::column().grow(1.0));
    let style = LayoutElement::style(&view);
    assert_eq!(style.align_items, Align::Center);
    assert!((LayoutElement::style(&view.children[1]).flex_grow - 1.0).abs() < 0.001);
    let _ = (Style::default(), FontRole::Body);
}

#[test]
fn custom_decorated_container_lays_out_hit_tests_and_describes_children() {
    let view = View::<Msg>::custom(320.0, 140.0, |_, _, _| {})
        .key("decorated")
        .accessible_name("步骤面板")
        .padding(16.0)
        .child(
            View::button("内部按钮", Msg::Save)
                .key("inside")
                .accessible_selected(true),
        )
        .child(View::text("说明"));
    let mut ui = Ui::new();
    ui.prepare_scrolled(&view, Size2::new(400.0, 300.0), &Meter);
    let layout = ui.last_layout();
    assert!(layout.is_some_and(|layout| layout.children.len() == 2));
    let shell = ui.accessibility_node("decorated");
    assert!(
        shell.is_some_and(|node| node.role == AccessibilityRole::Custom && node.name == "步骤面板")
    );
    let Some(shell_bounds) = shell.map(|node| node.bounds) else {
        return;
    };
    assert!(
        ui.accessibility_node("inside").is_some(),
        "child button must be described inside a decorated custom container"
    );
    let Some(inside) = ui.accessibility_node("inside") else {
        return;
    };
    assert_eq!(inside.role, AccessibilityRole::Button);
    assert_eq!(inside.name, "内部按钮");
    assert_eq!(inside.selected, Some(true));
    assert!(inside.parent == shell.map(|node| node.id));
    assert!(inside.bounds.x >= shell_bounds.x && inside.bounds.bottom() <= shell_bounds.bottom());
    let bounds = inside.bounds;
    ui.pointer_down(bounds.x + bounds.w / 2.0, bounds.y + bounds.h / 2.0);
    ui.pointer_up(bounds.x + bounds.w / 2.0, bounds.y + bounds.h / 2.0);
    assert!(
        matches!(ui.take_events().as_slice(), [UiEvent { key: Some(key), message: Msg::Save, .. }] if key == "inside")
    );
}

#[test]
fn custom_leaf_takes_a_runtime_box_and_emits_on_click() {
    let view = View::<Msg>::column().child(
        View::custom(120.0, 40.0, |_, _, _| {})
            .key("device-card")
            .on_click(Msg::Save),
    );
    let mut ui = ui_with(&view);
    let rect = hit(&ui, "device-card");
    assert_eq!((rect.w, rect.h), (120.0, 40.0));
    ui.pointer_down(rect.x + 20.0, rect.y + 20.0);
    ui.pointer_up(rect.x + 20.0, rect.y + 20.0);
    let events = ui.take_events();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].message, Msg::Save);
    assert_eq!(events[0].key.as_deref(), Some("device-card"));
}

#[test]
fn paste_hex_replaces_existing_colour_and_ctrl_a_allows_retyping() {
    let view = View::text_input("2F9E5B", "", Msg::Text)
        .key("color")
        .text_filter(TextFilter::HexColor);
    let mut ui = ui_with(&view);
    let id = ui.accessibility_node("color").map(|n| n.id);
    assert!(id.is_some());
    let Some(id) = id else { return };
    ui.set_focus(Some(id));
    ui.insert_text(id, " #abc ");
    assert_eq!(ui.text_value(id).as_deref(), Some("AABBCC"));
    ui.insert_text(id, "#fa105e");
    ui.insert_text(id, "#BAD9999");
    ui.insert_text(id, "#66xx22");
    ui.insert_char('0');
    assert_eq!(ui.text_value(id).as_deref(), Some("FA105E"));
    assert!(ui.key_with_modifiers(0x41, false, true));
    ui.insert_char('3');
    assert_eq!(ui.text_value(id).as_deref(), Some("3"));
    assert!(ui.key_with_modifiers(0x41, false, true));
    ui.key(0x08, false);
    assert_eq!(ui.text_value(id).as_deref(), Some(""));
}

#[test]
fn text_input_filters_edits_and_keeps_caret_across_rebuilds() {
    let view = View::<Msg>::column().padding(10.0).child(
        View::text_input("12", "number", Msg::Text)
            .key("number")
            .text_filter(TextFilter::Digits)
            .width(120.0),
    );
    let mut ui = ui_with(&view);
    let rect = hit(&ui, "number");
    ui.pointer_down(rect.x + 5.0, rect.y + 10.0);
    ui.pointer_up(rect.x + 5.0, rect.y + 10.0);
    assert!(ui.has_text_focus());
    assert!(ui.take_events().is_empty(), "focus alone does not edit");
    assert!(ui.key(0x23, false));
    assert!(ui.insert_char('3'));
    assert!(
        ui.insert_char('x'),
        "rejected input is consumed by the focused field"
    );
    let events = ui.take_events();
    assert_eq!(events.len(), 1);
    assert!(matches!(&events[0].message, Msg::Text(value) if value == "123"));
    let mut rebuilt = view;
    if let NodeKind::TextInput { value, .. } = &mut rebuilt.children[0].kind {
        *value = "123".to_owned();
    }
    ui.prepare_for_test(&rebuilt, VIEWPORT, &Meter);
    assert!(ui.key(0x08, false));
    let events = ui.take_events();
    assert!(matches!(&events[0].message, Msg::Text(value) if value == "12"));
    assert!(ui.key(0x24, false));
    assert!(ui.insert_char('0'));
    assert!(ui.key(0x2E, false));
    let events = ui.take_events();
    assert!(matches!(&events[0].message, Msg::Text(value) if value == "012"));
    assert!(matches!(&events[1].message, Msg::Text(value) if value == "02"));
    assert!(ui.key(0x1B, false));
    assert!(!ui.insert_char('9'));
}

#[test]
fn scroll_page_uses_natural_height_and_clips_offscreen_hits() {
    let view =
        View::<Msg>::column()
            .gap(10.0)
            .children((0..10).map(|index| {
                View::button(format!("row {index}"), Msg::Save).key(format!("row-{index}"))
            }));
    let mut ui = Ui::new();
    let viewport = Size2::new(300.0, 140.0);
    let maximum = ui.prepare_scrolled_for_test(&view, viewport, &Meter);
    assert!(maximum > 0.0, "the tall page overflows its viewport");
    let top = hit(&ui, "row-0");
    assert!(ui.wheel(-1, 20.0));
    assert!((ui.scroll_offset() - 20.0).abs() < 0.01);
    ui.prepare_scrolled_for_test(&view, viewport, &Meter);
    let moved = hit(&ui, "row-0");
    assert_eq!(moved.y, 0.0, "the hit rect is clipped to the viewport");
    assert!((moved.bottom() - (top.bottom() - 20.0)).abs() < 0.01);
    assert!(ui.wheel(1, 1000.0));
    assert_eq!(ui.scroll_offset(), 0.0);
    ui.prepare_scrolled_for_test(&view, viewport, &Meter);
    assert!(ui.wheel(-1, 1000.0));
    assert!((ui.scroll_offset() - maximum).abs() < 0.01);
    ui.prepare_scrolled_for_test(&view, viewport, &Meter);
    let first = ui
        .controls
        .iter()
        .find(|(_, entry)| entry.key.as_deref() == Some("row-0"));
    let last = ui
        .controls
        .iter()
        .find(|(_, entry)| entry.key.as_deref() == Some("row-9"));
    assert!(first.is_some() && last.is_some());
    if let (Some((first_id, _)), Some((last_id, _))) = (first, last) {
        assert!(
            ui.hit_of(*first_id).is_none(),
            "offscreen row must not steal pointers"
        );
        assert!(
            ui.hit_of(*last_id).is_some(),
            "bottom row becomes clickable after scroll"
        );
    }
    let short = View::<Msg>::column().child(View::text("short"));
    ui.prepare_scrolled_for_test(&short, viewport, &Meter);
    assert_eq!(ui.scroll_max(), 0.0);
    assert_eq!(ui.scroll_offset(), 0.0);
    assert!(!ui.wheel(-1, 48.0));
}

#[cfg(feature = "text-area")]
#[test]
fn multiline_text_area_edits_selection_and_reports_whole_values() {
    let mut view = View::<Msg>::column().padding(10.0).child(
        View::text_area("one", "protocol JSON", Msg::Text)
            .key("protocol")
            .width(240.0)
            .height(140.0),
    );
    let mut ui = ui_with(&view);
    assert!(ui.key(0x09, false));
    assert!(ui.has_text_focus());
    let rect = hit(&ui, "protocol");
    ui.pointer_move(rect.x + 20.0, rect.y + 20.0);
    assert!(ui.hovered_text(), "multiline fields request a text cursor");
    assert!(ui.insert_char('\n'));
    assert!(ui.insert_char('{'));
    let events = ui.take_events();
    assert_eq!(events.len(), 2);
    assert!(matches!(
        &events[1].message,
        Msg::Text(value) if value == "one\n{"
    ));
    assert!(ui.key(0x08, false));
    let events = ui.take_events();
    assert!(matches!(&events[0].message, Msg::Text(value) if value == "one\n"));
    if let NodeKind::TextArea { value, .. } = &mut view.children[0].kind {
        *value = "one\n".to_owned();
    }
    ui.prepare_for_test(&view, VIEWPORT, &Meter);
    assert!(ui.key_with_modifiers(0x41, false, true));
    assert!(
        ui.key_with_modifiers(0x43, false, true),
        "copying a selection is consumed"
    );
    assert!(ui.insert_char('x'));
    let events = ui.take_events();
    assert_eq!(events.len(), 1);
    assert!(matches!(&events[0].message, Msg::Text(value) if value == "x"));
    assert!(ui.key(0x1B, false));
    assert!(!ui.insert_char('9'));
}

#[cfg(feature = "text-area")]
#[test]
fn accessibility_actions_share_controls_events_and_reject_invalid_requests() {
    use crate::ui::{AccessibilityAction as Action, AccessibilityRole as Role};
    fn node(ui: &Ui<Msg>, key: &str) -> u64 {
        ui.accessibility_node(key).map_or(0, |node| node.id.raw())
    }
    fn fixture(seconds: &str, protocol: &str) -> View<Msg> {
        View::<Msg>::column()
            .padding(10.0)
            .gap(8.0)
            .child(View::button("保存", Msg::Save).key("save"))
            .child(
                View::button("禁用", Msg::Save)
                    .key("disabled")
                    .disabled(true),
            )
            .child(View::toggle(false, Msg::Toggle).key("notify"))
            .child(View::slider(0.25, Msg::Size).key("size").width(160.0))
            .child(
                View::text_input(seconds, "秒数", Msg::Text)
                    .key("seconds")
                    .text_filter(crate::ui::TextFilter::Digits),
            )
            .child(View::text_area(protocol, "协议", Msg::Text).key("protocol"))
    }
    let mut seconds = "12".to_owned();
    let mut protocol = "one\ntwo".to_owned();
    let mut view = fixture(&seconds, &protocol);
    let mut ui = ui_with(&view);
    assert_eq!(
        ui.accessibility_node("disabled")
            .map(|node| (node.role, node.enabled)),
        Some((Role::Button, false))
    );
    assert!(!ui.accessibility_action(node(&ui, "disabled"), Action::Click));
    assert!(!ui.accessibility_action(node(&ui, "disabled"), Action::Focus));
    assert!(ui.take_events().is_empty());

    assert!(ui.accessibility_action(node(&ui, "save"), Action::Focus));
    assert_eq!(ui.focused_key(), Some("save"));
    assert!(ui.accessibility_action(node(&ui, "save"), Action::Click));
    assert_eq!(
        ui.take_events()
            .into_iter()
            .map(|event| event.message)
            .collect::<Vec<_>>(),
        vec![Msg::Save]
    );
    assert!(!ui.accessibility_action(node(&ui, "save"), Action::SetValue("x".into())));
    assert!(!ui.accessibility_action(node(&ui, "save"), Action::SetNumericValue(0.8)));
    assert!(ui.take_events().is_empty());

    assert!(ui.accessibility_action(node(&ui, "notify"), Action::Click));
    assert_eq!(
        ui.take_events()
            .into_iter()
            .map(|event| event.message)
            .collect::<Vec<_>>(),
        vec![Msg::Toggle]
    );
    assert!(ui.accessibility_action(node(&ui, "size"), Action::SetNumericValue(0.6)));
    let events = ui.take_events();
    assert!(matches!(&events[0].message, Msg::Size(value) if (value - 0.6).abs() < 0.001));
    assert!(ui.accessibility_action(node(&ui, "size"), Action::Increment));
    let events = ui.take_events();
    assert!(matches!(&events[0].message, Msg::Size(value) if (value - 0.65).abs() < 0.001));
    assert!(ui.accessibility_action(node(&ui, "size"), Action::Decrement));
    let events = ui.take_events();
    assert!(matches!(&events[0].message, Msg::Size(value) if (value - 0.6).abs() < 0.001));
    assert!(!ui.accessibility_action(node(&ui, "notify"), Action::Increment));
    assert!(!ui.accessibility_action(node(&ui, "size"), Action::SetNumericValue(f32::NAN)));
    assert!(!ui.accessibility_action(node(&ui, "size"), Action::Click));
    assert!(ui.take_events().is_empty());

    assert!(ui.accessibility_action(node(&ui, "seconds"), Action::SetValue("2048".into())));
    // Like a React-style controlled input, the scene adopts the emitted
    // whole value before rebuilding. Verify that round trip leaves the
    // accessible snapshot and subsequent validation on the new model.
    let events = ui.take_events();
    assert_eq!(events.len(), 1);
    seconds = match events.first().map(|event| &event.message) {
        Some(Msg::Text(value)) if value == "2048" => value.clone(),
        _ => String::new(),
    };
    view = fixture(&seconds, &protocol);
    ui.prepare_for_test(&view, VIEWPORT, &Meter);
    assert_eq!(
        ui.accessibility_node("seconds")
            .and_then(|node| node.value.clone()),
        Some("2048".into())
    );
    assert!(!ui.accessibility_action(node(&ui, "seconds"), Action::SetValue("20x".into())));
    assert!(ui.take_events().is_empty());
    assert_eq!(
        ui.accessibility_node("seconds")
            .and_then(|node| node.value.clone()),
        Some("2048".into())
    );
    assert!(ui.accessibility_action(
        node(&ui, "protocol"),
        Action::SetValue("new\nprotocol".into())
    ));
    let events = ui.take_events();
    assert_eq!(events.len(), 1);
    protocol = match events.first().map(|event| &event.message) {
        Some(Msg::Text(value)) if value == "new\nprotocol" => value.clone(),
        _ => String::new(),
    };
    view = fixture(&seconds, &protocol);
    ui.prepare_for_test(&view, VIEWPORT, &Meter);
    assert_eq!(
        ui.accessibility_node("protocol")
            .and_then(|node| node.value.clone()),
        Some("new\nprotocol".into())
    );
    assert!(ui.accessibility_action(node(&ui, "protocol"), Action::Focus));
    assert!(ui.insert_char('!'));
    assert_eq!(
        ui.take_events()
            .into_iter()
            .map(|event| event.message)
            .collect::<Vec<_>>(),
        vec![Msg::Text("new\nprotocol!".into())],
        "SetValue resets the multiline caret to the end of the replacement"
    );
}
