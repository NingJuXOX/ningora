use crate::prelude::*;
use crate::ui::{
    AccessibilityAction as Action, AccessibilityRole as Role, TextMeasure, TextRequest, Ui,
};
use std::time::Instant;

struct Meter;
impl TextMeasure for Meter {
    fn measure(&self, request: &TextRequest<'_>) -> Size2 {
        let w = request.text.chars().count() as f32 * 10.0;
        let limit = request.max_width.unwrap_or(w).max(1.0);
        Size2::new(w.min(limit), (w / limit).ceil() * 20.0)
    }
}

fn prepare<M>(ui: &mut Ui<M>, view: &View<M>, w: f32, h: f32) {
    ui.prepare_scrolled(view, Size2::new(w, h), &Meter);
}

#[test]
fn breakpoint_uses_inner_width_and_preserves_focus_and_input() -> Result<(), &'static str> {
    let view = View::card(
        row![
            View::text("Label").key("label"),
            View::text_input("", "Input", |s| s).key("edit")
        ]
        .gap(8.0)
        .padding(10.0)
        .stack_below(300.0),
    );
    let mut ui = Ui::new();
    prepare(&mut ui, &view, 352.0, 300.0);
    let input = ui.accessibility_node("edit").ok_or("edit")?;
    let id = input.id;
    assert_eq!(input.bounds.y, 26.0);
    assert!(input.bounds.x > 26.0);
    assert!(ui.key(9, false));
    prepare(&mut ui, &view, 351.0, 300.0);
    let input = ui.accessibility_node("edit").ok_or("edit")?;
    assert_eq!(input.bounds.x, 26.0);
    assert_eq!(input.bounds.y, 54.0);
    assert_eq!(input.bounds.w, 299.0);
    assert_eq!(ui.focused(), Some(id));
    assert!(ui.insert_char('好'));
    assert_eq!(ui.take_events()[0].message, "好");
    prepare(&mut ui, &view, 352.0, 300.0);
    assert_eq!(ui.focused(), Some(id));
    Ok(())
}

#[test]
fn resizing_reveals_the_active_edit_but_manual_scroll_still_works() -> Result<(), &'static str> {
    let view = row![
        View::space(130.0),
        View::text_input("", "Input", |s| s).key("edit"),
    ]
    .stack_below(320.0);
    let mut ui = Ui::new();
    prepare(&mut ui, &view, 400.0, 90.0);
    assert!(ui.key(9, false));
    prepare(&mut ui, &view, 240.0, 90.0);
    let edit = ui.accessibility_node("edit").ok_or("edit")?;
    assert!(edit.visible && edit.focused && edit.bounds.bottom() <= 90.0);
    assert!(ui.scroll_offset() > 0.0);
    assert!(ui.wheel(120, 150.0));
    prepare(&mut ui, &view, 240.0, 90.0);
    assert_eq!(ui.scroll_offset(), 0.0);
    assert!(!ui.accessibility_node("edit").ok_or("edit")?.visible);
    Ok(())
}

#[test]
fn setting_row_stacks_and_preserves_custom_names() -> Result<(), &'static str> {
    let view = View::section(
        "Sound",
        View::setting_row(
            "Level",
            "Volume",
            View::slider(0.5, |v| v)
                .accessible_name("Gain")
                .key("level"),
        ),
    );
    let mut ui = Ui::new();
    prepare(&mut ui, &view, 520.0, 200.0);
    let level = ui.accessibility_node("level").ok_or("slider")?;
    assert_eq!(level.name, "Gain");
    assert_eq!(level.description.as_deref(), Some("Volume"));
    assert!(level.bounds.x > 100.0);
    let top = level.bounds.y;
    prepare(&mut ui, &view, 260.0, 100.0);
    let level = ui.accessibility_node("level").ok_or("slider")?;
    assert_eq!(level.bounds.x, 16.0);
    assert_eq!(level.bounds.w, 228.0);
    assert!(level.bounds.y > top && ui.scroll_max() > 0.0);
    Ok(())
}

#[test]
fn switch_row_is_a_single_control_and_respects_disabled_ancestors() {
    let view = View::card(View::switch_row("Music", "Play a sound", true, 1).key("sound"));
    let mut ui = Ui::new();
    prepare(&mut ui, &view, 280.0, 180.0);
    assert_eq!(ui.accessibility().len(), 2);
    let switch = &ui.accessibility()[1];
    let id = switch.id.raw();
    assert_eq!(switch.role, Role::Switch);
    assert_eq!(switch.checked, Some(true));
    assert_eq!(switch.name, "Music");
    ui.pointer_down(20.0, 24.0);
    ui.pointer_up(20.0, 24.0);
    assert_eq!(ui.take_events().len(), 1);
    assert!(ui.accessibility_action(id, Action::Click));
    assert_eq!(ui.take_events().len(), 1);
    prepare(&mut ui, &view.disabled(true), 280.0, 180.0);
    assert!(!ui.accessibility()[1].enabled);
    assert_eq!(ui.focused(), None);
    assert!(!ui.accessibility_action(id, Action::Click));
    assert!(!ui.key(9, false));
    ui.pointer_down(20.0, 24.0);
    ui.pointer_up(20.0, 24.0);
    assert!(ui.take_events().is_empty());
}

#[test]
fn tabs_and_navigation_keep_arrow_keys_inside_the_group() {
    let view = col![
        View::tabs(0, [("One", 1), ("Two", 2)]),
        View::navigation(1, [("A", 3), ("B", 4)]),
    ];
    let mut ui = Ui::new();
    prepare(&mut ui, &view, 340.0, 300.0);
    let tabs: Vec<_> = ui
        .accessibility()
        .iter()
        .filter(|n| n.role == Role::Tab)
        .collect();
    assert_eq!(tabs[0].bounds.y, tabs[1].bounds.y);
    assert!(tabs[2].bounds.y < tabs[3].bounds.y);
    assert_eq!(tabs[0].selected, Some(true));
    assert_eq!(tabs[1].selected, Some(false));
    let first_nav = tabs[2].id.raw();
    assert!(ui.key(9, false));
    assert!(ui.key(0x25, false));
    assert_eq!(ui.take_events()[0].message, 2);
    assert!(ui.accessibility_action(first_nav, Action::Focus));
    assert!(ui.key(0x28, false));
    assert_eq!(ui.take_events()[0].message, 4);
    prepare(&mut ui, &view, 120.0, 300.0);
    let tabs: Vec<_> = ui
        .accessibility()
        .iter()
        .filter(|n| n.role == Role::Tab)
        .collect();
    assert!(tabs[0].bounds.y < tabs[1].bounds.y);
    assert!(tabs[3].focused);
}

#[test]
fn inline_select_opens_navigates_commits_and_cancels() {
    let list = |open| View::select(0, open, 0, [("A", 1), ("B", 2)]);
    let mut ui = Ui::new();
    prepare(&mut ui, &list(false), 240.0, 90.0);
    let header = ui.accessibility()[1].id;
    assert!(ui.key(9, false));
    assert!(ui.key(0x28, false));
    assert_eq!(ui.take_events()[0].message, 0);
    prepare(&mut ui, &list(true), 240.0, 90.0);
    assert_eq!(
        ui.accessibility()[1].role,
        Role::Disclosure { expanded: true }
    );
    assert!(ui.key(0x28, false));
    assert!(ui.key(0x28, false));
    assert!(ui.scroll_offset() > 0.0);
    assert!(ui.key(13, false));
    assert_eq!(ui.take_events()[0].message, 2);
    assert_eq!(ui.focused(), Some(header));
    assert!(ui.key(0x28, false));
    assert!(ui.key(27, false));
    assert_eq!(ui.take_events()[0].message, 0);
    assert_eq!(ui.focused(), Some(header));
    let empty = View::select(99, true, 0, Vec::<(&str, i32)>::new());
    prepare(&mut ui, &empty, 240.0, 90.0);
    assert!(!ui.key(9, false));
    assert_eq!(ui.focused(), None);
}

#[test]
fn progress_is_read_only_and_spinners_only_animate_inside_viewport() {
    let view: View<()> = col![
        View::progress(1.2),
        View::progress(f32::NAN),
        View::space(160.0),
        View::spinner().accessible_name("Loading"),
    ];
    let mut ui = Ui::new();
    prepare(&mut ui, &view, 260.0, 100.0);
    let bar = &ui.accessibility()[1];
    assert_eq!(bar.role, Role::Progress);
    assert_eq!(bar.numeric_value, Some(1.0));
    assert_eq!(ui.accessibility()[2].numeric_value, Some(0.0));
    assert!(!ui.accessibility_action(bar.id.raw(), Action::SetNumericValue(0.1)));
    assert!(!ui.wants_frames());
    assert!(ui.wheel(-120, 200.0));
    prepare(&mut ui, &view, 260.0, 100.0);
    assert!(ui.wants_frames());
    assert!(ui.tick(Instant::now(), 0.016));
    assert!(ui.wheel(120, 200.0));
    prepare(&mut ui, &view, 260.0, 100.0);
    assert!(!ui.wants_frames());
    prepare(&mut ui, &View::empty_state("Empty", ""), 260.0, 100.0);
    assert!(!ui.wants_frames());
    assert!(!ui.key(9, false));
}
