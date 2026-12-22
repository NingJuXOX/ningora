//! Downstream-facing tests. These only use the public API.
use ningora::debug::IssueKind;
use ningora::prelude::*;
use ningora::testing::{Key, TestApp};
use ningora::ui::{AccessibilityAction, AccessibilityRole, TextMeasure, TextRequest};
use std::time::Duration;

#[test]
fn reports_layout_and_naming_errors_without_exposing_values() {
    let app = TestApp::new(
        (),
        |_| {
            col![
                View::button("First", ()).key("duplicate"),
                View::button("Second", ()).key("duplicate"),
                View::toggle(false, ()),
                View::text_input("private", "Input", |_| ()).width(960.0),
                View::space(1000.0),
                View::button("Below the fold", ()).key("lower"),
            ]
        },
        |_, ()| {},
    );
    let info = app.snapshot();
    let issues: Vec<_> = info.issues.iter().map(|issue| issue.kind).collect();
    assert_eq!(
        issues,
        [
            IssueKind::DuplicateKey,
            IssueKind::MissingName,
            IssueKind::Overflow
        ]
    );
    let report = info.to_string();
    assert!(report.contains("duplicate key") && report.contains("offscreen"));
    assert!(!report.contains("private"));
}

#[test]
fn rejects_ambiguous_disabled_and_covered_controls() {
    let mut app = TestApp::new(
        0,
        |_| {
            col![
                row![View::button("Left", 1).key("same")],
                row![View::button("Right", 1).key("same")],
                View::button("Unavailable", 1).key("off").disabled(true),
                View::button("Under", 1).key("under"),
                View::button("Over", 1).key("over").translate_y(-34.0),
            ]
        },
        |state, step: i32| *state += step,
    );
    assert!(app.snapshot().issues.is_empty());
    for key in ["missing", "same", "off", "under"] {
        assert!(app.click(key).is_err(), "{key}");
    }
    assert_eq!(*app.state(), 0);
}

#[test]
fn keys_clipboard_ime_and_instance_isolation() -> ningora::Result<()> {
    fn editor() -> TestApp<String, String> {
        TestApp::new(
            String::new(),
            |value| {
                col![
                    View::text_input(value, "Note", |s| s).key("note"),
                    View::button("Reset", String::new()).key("reset"),
                ]
            },
            |value, msg| *value = msg,
        )
    }
    let mut first = editor();
    let mut second = editor();
    assert_eq!(first.node("note")?.role, AccessibilityRole::TextInput);
    first.type_text("note", "宁")?;
    assert!(first.ime_preedit("hao", 3));
    assert_eq!(first.state(), "宁");
    assert!(first.ime_commit("好"));
    assert!(first.press(Key::SelectAll) && first.press(Key::Copy));
    assert_eq!(first.clipboard(), "宁好");
    assert_eq!(second.clipboard(), "");
    second.set_clipboard("New");
    second.focus("note")?;
    assert!(second.press(Key::Paste));
    assert_eq!(second.state(), "New");
    assert!(second.press(Key::Tab));
    assert_eq!(second.focused(), Some("reset"));
    assert!(second.press(Key::Enter));
    assert_eq!(second.state(), "");
    assert_eq!(first.clipboard(), "宁好");
    Ok(())
}

#[cfg(feature = "text-area")]
#[test]
fn multiline_editor_pastes_and_copies_with_a_private_clipboard() -> ningora::Result<()> {
    let mut app = TestApp::new(
        String::new(),
        |value| col![View::text_area(value, "Notes", |s| s).key("notes")],
        |value, msg| *value = msg,
    );
    app.set_clipboard("第一行\r\n第二行");
    app.focus("notes")?;
    assert!(app.press(Key::Paste));
    assert_eq!(app.state(), "第一行\n第二行");
    assert!(app.press(Key::SelectAll) && app.press(Key::Copy));
    assert_eq!(app.clipboard(), "第一行\n第二行");
    assert!(app.ime_commit("替换"));
    assert_eq!(app.state(), "替换");
    Ok(())
}

#[test]
fn changing_font_metrics_reflows_the_page_and_preserves_focus() -> ningora::Result<()> {
    struct TallText;
    impl TextMeasure for TallText {
        fn measure(&self, _: &TextRequest<'_>) -> Size2 {
            Size2::new(50.0, 72.0)
        }
    }
    let mut app = TestApp::new(
        (),
        |_| {
            col![
                View::text("Header").key("header"),
                View::button("OK", ()).key("ok")
            ]
        },
        |_, ()| {},
    );
    assert!(!app.press(Key::F2));
    assert!(!app.inspector_visible());
    app.focus("ok")?;
    let y = app.node("ok")?.bounds.y;
    app.set_meter(TallText);
    assert_eq!(app.node("header")?.bounds.h, 72.0);
    assert!(app.node("ok")?.bounds.y > y);
    assert_eq!(app.snapshot().focused_node(), Some(app.node("ok")?));
    Ok(())
}

#[test]
fn pointer_slider_resize_and_inspector_share_the_runtime() -> ningora::Result<()> {
    let mut app = App::new("Test", 0.0)
        .debug(true)
        .view(|level| {
            col![
                View::space(300.0),
                View::slider(*level, |v| v)
                    .accessible_name("Level")
                    .key("level"),
            ]
            .padding(12.0)
        })
        .update(|level, value| *level = value)
        .test();
    app.resize_pixels(600, 300, 144);
    assert_eq!(app.snapshot().viewport, Size2::new(400.0, 200.0));
    assert_eq!(app.snapshot().dpi, 144);
    assert!(app.inspector_visible());
    assert!(app.press(Key::F2));
    assert!(!app.inspector_visible());
    assert!(!app.node("level")?.visible);
    app.hover("level")?;
    assert!(app.scroll_offset() > 0.0);
    assert_eq!(app.snapshot().hovered_node(), Some(app.node("level")?));
    assert!(app.snapshot().active_animations > 0);
    app.drag("level", 1000.0, 0.0)?;
    assert_eq!(*app.state(), 1.0);
    app.action("level", AccessibilityAction::SetNumericValue(0.25))?;
    app.resize(260, 500);
    assert_eq!(app.scroll_offset(), 0.0);
    assert_eq!(*app.state(), 0.25);
    app.settle(Duration::from_secs(2))?;
    assert_eq!(app.snapshot().active_animations, 0);
    Ok(())
}

#[cfg(feature = "dialog")]
#[test]
fn virtual_clock_controls_successive_toasts_and_modal_transitions() -> ningora::Result<()> {
    let mut app = App::new("Dialog", 0)
        .view(|_| View::button("Ask", 0).key("ask"))
        .update_with(|state, msg: i32, ctx| match msg {
            0 => ctx.dialog(Dialog::new("Remove?").confirm("Remove", 1).danger()),
            _ => {
                *state += 1;
                ctx.toast_for("Removed", Duration::from_millis(500));
            }
        })
        .test();
    for count in 1..=2 {
        app.click("ask")?;
        assert!(app.click("ask").is_err());
        assert_eq!(app.nodes()[0].role, AccessibilityRole::Dialog);
        assert_eq!(app.focused(), Some("cancel"));
        app.settle(Duration::from_secs(1))?;
        app.click("confirm")?;
        assert!(app.click("confirm").is_err());
        app.settle(Duration::from_secs(1))?;
        assert_eq!(*app.state(), count);
        assert_eq!(app.node("ningora.toast")?.name, "Removed");
        app.advance(Duration::from_millis(450))?;
        assert!(app.node("ningora.toast").is_ok());
        app.advance(Duration::from_millis(250))?;
        assert!(app.node("ningora.toast").is_err());
        assert_eq!(app.focused(), Some("ask"));
    }
    Ok(())
}

#[test]
fn virtual_time_preserves_new_motion_after_a_long_idle() -> ningora::Result<()> {
    let mut app = App::new("Animation", false)
        .view_with(|on, ctx| {
            let offset = ctx.animate("move", if *on { 80.0 } else { 0.0 }, Motion::ease_out(200));
            col![View::button("Move", ()).translate_y(offset).key("move")]
        })
        .update(|on, ()| *on = !*on)
        .test();
    app.advance(Duration::from_secs(2))?;
    app.send(());
    app.advance(Duration::from_millis(100))?;
    assert!((app.node("move")?.bounds.y - 70.0).abs() < 0.01);
    app.send(());
    app.advance(Duration::from_millis(100))?;
    assert!((app.node("move")?.bounds.y - 8.75).abs() < 0.01);
    app.settle(Duration::from_millis(200))?;
    assert_eq!(app.node("move")?.bounds.y, 0.0);
    Ok(())
}

#[test]
fn real_worker_results_and_bounded_wait_for_continuous_motion() -> ningora::Result<()> {
    let mut app = App::new("Tasks", false)
        .view(|_| col![View::spinner(), View::button("Run", false).key("run")])
        .update_with(|ready, result: bool, ctx| {
            if result {
                *ready = true;
                ctx.set_title("Done");
                ctx.close();
            } else {
                assert!(ctx.spawn_async(async { true }).is_ok());
            }
        })
        .test();
    assert!(app.settle(Duration::from_millis(80)).is_err());
    app.click("run")?;
    app.wait_for(Duration::from_secs(3), |ready| *ready)?;
    assert_eq!(app.title(), "Done");
    assert!(app.close_requested());
    Ok(())
}
