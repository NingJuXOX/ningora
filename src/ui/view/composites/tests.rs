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

#[test]
fn checkbox_mixed_and_radio_group_support_click_and_arrows() -> Result<(), &'static str> {
    #[derive(Clone, Debug, PartialEq, Eq)]
    enum Msg {
        Check,
        Pick(usize),
    }

    let view = col![
        View::checkbox_mark(CheckMark::Mixed, "All items", Msg::Check).key("all"),
        View::radio_group(0, [("Fast", Msg::Pick(0)), ("Balanced", Msg::Pick(1))]).key("mode"),
    ]
    .gap(8.0);
    let mut ui = Ui::new();
    prepare(&mut ui, &view, 320.0, 200.0);

    let all = ui.accessibility_node("all").ok_or("all")?;
    assert_eq!(all.role, Role::Checkbox { mixed: true });
    assert_eq!(all.checked, Some(false));
    let (ax, ay) = all.bounds.center();
    ui.pointer_down(ax, ay);
    ui.pointer_up(ax, ay);
    assert_eq!(ui.take_events()[0].message, Msg::Check);

    let radios: Vec<_> = ui
        .accessibility()
        .iter()
        .filter(|n| n.role == Role::Radio)
        .collect();
    assert_eq!(radios.len(), 2);
    assert_eq!(radios[0].selected, Some(true));
    assert_eq!(radios[1].selected, Some(false));
    let first_id = radios[0].id.raw();
    assert!(ui.accessibility_action(first_id, Action::Focus));
    assert!(ui.key(0x28, false)); // Down arrow cycles to Balanced and activates it
    assert_eq!(ui.take_events()[0].message, Msg::Pick(1));
    assert!(ui.key(0x26, false)); // Up arrow cycles back to Fast
    assert_eq!(ui.take_events()[0].message, Msg::Pick(0));
    Ok(())
}

#[test]
fn badge_and_image_validate_and_measure_correctly() -> Result<(), &'static str> {
    assert!(ImageData::from_rgba(0, 4, vec![]).is_none());
    assert!(ImageData::from_rgba(2, 2, vec![0; 12]).is_none());
    let data = ImageData::from_rgba(16, 10, vec![255; 16 * 10 * 4]).ok_or("valid 16x10 image")?;
    assert_eq!((data.width(), data.height()), (16, 10));
    let logo_data = ImageData::from_rgba(8, 8, vec![255; 8 * 8 * 4]).ok_or("valid 8x8 image")?;

    let view: View<()> = col![
        View::badge("Ready", BadgeTone::Success).key("badge"),
        View::image(data),
        View::image(logo_data)
            .image_fit(ImageFit::Fill)
            .accessible_name("Logo")
            .key("logo"),
    ];
    let mut ui = Ui::new();
    prepare(&mut ui, &view, 320.0, 200.0);
    let badge = ui.accessibility_node("badge");
    assert_eq!(badge.map(|n| n.role), Some(Role::Text));
    assert_eq!(badge.map(|n| n.name.as_str()), Some("Ready"));
    // Decorative image without key/accessible_name is omitted from accessibility.
    assert_eq!(
        ui.accessibility()
            .iter()
            .filter(|n| n.role == Role::Group)
            .count(),
        2 // root column + keyed "logo" image
    );
    let logo = ui.accessibility_node("logo");
    assert_eq!(logo.map(|n| (n.bounds.w, n.bounds.h)), Some((320.0, 8.0)));
    Ok(())
}

#[test]
fn dropdown_floats_without_reflow_intercepts_clicks_flips_and_handles_keys(
) -> Result<(), &'static str> {
    #[derive(Clone, Debug, PartialEq, Eq)]
    enum Msg {
        Toggle,
        Select(usize),
        Below,
    }

    let build = |open: bool| {
        col![
            View::dropdown(
                0,
                open,
                Msg::Toggle,
                [("Alpha", Msg::Select(0)), ("Beta", Msg::Select(1))]
            )
            .key("drop"),
            View::button("Below", Msg::Below).key("below"),
        ]
        .gap(8.0)
    };
    let mut ui = Ui::new();
    prepare(&mut ui, &build(false), 320.0, 240.0);
    let below_closed = ui.accessibility_node("below").ok_or("below")?.bounds;
    let trigger_id = ui.accessibility_node("drop").ok_or("drop")?.id;
    assert!(ui.accessibility_action(trigger_id.raw(), Action::Focus));

    // Open dropdown: sibling "below" MUST NOT move.
    prepare(&mut ui, &build(true), 320.0, 240.0);
    let below_open = ui.accessibility_node("below").ok_or("below")?.bounds;
    assert_eq!(below_closed, below_open);

    // Floating option overlaps "below" and intercepts the click.
    let beta = ui
        .accessibility()
        .iter()
        .find(|n| n.role == Role::Option && n.name == "Beta")
        .ok_or("beta")?;
    let (bx, by) = beta.bounds.center();
    assert!(below_open.contains(bx, by) || by > below_open.y);
    ui.pointer_down(bx, by);
    ui.pointer_up(bx, by);
    let events = ui.take_events();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].message, Msg::Select(1));
    assert_eq!(ui.focused(), Some(trigger_id));

    // Clicking outside dismisses without clicking through to background.
    prepare(&mut ui, &build(true), 320.0, 240.0);
    ui.pointer_down(300.0, 220.0);
    ui.pointer_up(300.0, 220.0);
    let events = ui.take_events();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].message, Msg::Toggle);

    // Escape closes and restores focus to trigger.
    prepare(&mut ui, &build(true), 320.0, 240.0);
    assert!(ui.key(0x28, false)); // Down enters floating options
    assert!(ui.key(0x1b, false)); // Esc dismisses and focuses trigger
    assert_eq!(ui.take_events()[0].message, Msg::Toggle);
    assert_eq!(ui.focused(), Some(trigger_id));

    // Near the bottom edge, the floating menu flips above the anchor.
    let bottom = col![
        View::space(190.0),
        View::dropdown(
            0,
            true,
            Msg::Toggle,
            [("Alpha", Msg::Select(0)), ("Beta", Msg::Select(1))]
        )
        .key("drop"),
    ];
    prepare(&mut ui, &bottom, 320.0, 240.0);
    let trigger_y = ui.accessibility_node("drop").ok_or("drop")?.bounds.y;
    let alpha_y = ui
        .accessibility()
        .iter()
        .find(|n| n.role == Role::Option && n.name == "Alpha")
        .ok_or("alpha")?
        .bounds
        .y;
    assert!(alpha_y < trigger_y);
    Ok(())
}
