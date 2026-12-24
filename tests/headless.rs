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

#[test]
fn tooltip_arms_reveals_and_hides_on_leave_or_click() -> ningora::Result<()> {
    let mut app = TestApp::new(
        0,
        |_| View::button("Save", 1).key("save").tooltip("Write changes"),
        |n, step| *n += step,
    );
    assert_eq!(app.tooltip(), None);
    app.hover("save")?;
    assert_eq!(app.tooltip(), None);
    app.advance(Duration::from_millis(550))?;
    assert_eq!(app.tooltip(), Some("Write changes"));
    app.click("save")?;
    assert_eq!(*app.state(), 1);
    app.advance(Duration::from_millis(250))?;
    assert_eq!(app.tooltip(), None);
    Ok(())
}

#[cfg(feature = "dialog")]
#[test]
fn reactive_modal_edits_state_blocks_background_and_restores_focus() -> ningora::Result<()> {
    #[derive(Clone)]
    enum Msg {
        Open,
        Close,
        Edit(String),
        Bg,
    }
    #[derive(Default)]
    struct State {
        open: bool,
        name: String,
        bg_clicks: usize,
    }
    let mut app = TestApp::new(
        State::default(),
        |s| {
            col![
                View::button("Open modal", Msg::Open).key("open"),
                View::button("Background", Msg::Bg).key("bg"),
                View::space(400.0),
            ]
            .padding(16.0)
            .with_modal(
                s.open,
                Msg::Close,
                col![
                    View::title("Rename"),
                    View::text_input(&s.name, "Name", Msg::Edit).key("modal-input"),
                    View::primary_button("Done", Msg::Close).key("done"),
                ]
                .padding(20.0)
                .gap(12.0),
            )
        },
        |s, msg| match msg {
            Msg::Open => s.open = true,
            Msg::Close => s.open = false,
            Msg::Edit(text) => s.name = text,
            Msg::Bg => s.bg_clicks += 1,
        },
    );
    app.focus("open")?;
    app.click("open")?;
    assert_eq!(app.nodes()[0].role, AccessibilityRole::Dialog);
    assert!(app.node("bg").is_err());
    assert!(app.click("bg").is_err());
    // Wheel input is trapped while modal is open.
    app.wheel(-120);
    assert_eq!(app.scroll_offset(), 0.0);
    // Live input updates state inside the modal.
    app.type_text("modal-input", "Ningora")?;
    assert_eq!(app.state().name, "Ningora");
    // Backdrop click emits dismiss.
    app.click_at(4.0, 4.0);
    assert!(!app.state().open);
    assert_eq!(app.state().bg_clicks, 0);
    assert_eq!(app.focused(), Some("open"));
    // Re-open and close with Escape.
    app.click("open")?;
    assert!(app.press(Key::Escape));
    assert!(!app.state().open);
    assert_eq!(app.focused(), Some("open"));
    Ok(())
}

#[test]
fn scroll_area_scrolls_locally_bubbles_at_edge_and_reveals_focus() -> ningora::Result<()> {
    let mut app = App::new("ScrollArea", 0usize)
        .size(300, 180)
        .view(|_| {
            col![
                View::scroll_area(
                    col![
                        View::button("Item 0", 0).key("item-0"),
                        View::space(160.0),
                        View::button("Item 1", 1).key("item-1"),
                    ]
                    .gap(8.0),
                )
                .height(100.0)
                .key("list"),
                View::space(200.0),
                View::button("Outer", 2).key("outer"),
            ]
            .padding(10.0)
            .gap(10.0)
        })
        .update(|last, v| *last = v)
        .test();

    // Offscreen item inside scroll area is clipped initially.
    assert!(!app.node("item-1")?.visible);
    // Scrolling inside the scroll area moves only the scroll area.
    app.wheel_at(50.0, 50.0, -120);
    let inner = app.scroll_area_offset("list").unwrap_or(0.0);
    assert!(inner > 0.0, "inner was {inner}");
    assert_eq!(app.scroll_offset(), 0.0);
    // Keep scrolling until boundary, then wheel bubbles to outer page.
    for _ in 0..8 {
        app.wheel_at(50.0, 50.0, -120);
    }
    assert!(app.scroll_offset() > 0.0);
    // Focus reveal brings item-0 back to the top inside the scroll area.
    app.focus("item-0")?;
    assert_eq!(app.scroll_area_offset("list"), Some(0.0));
    Ok(())
}

#[cfg(feature = "virtual-list")]
#[test]
fn virtual_list_only_builds_visible_rows_and_handles_scrolling_clicks() -> ningora::Result<()> {
    use std::cell::Cell;
    use std::rc::Rc;

    let built = Rc::new(Cell::new(0usize));
    let counter = built.clone();
    let mut app = App::new("Virtual", None::<usize>)
        .size(320, 200)
        .view(move |_| {
            let counter = counter.clone();
            col![View::virtual_list(10_000, 32.0, move |i| {
                counter.set(counter.get() + 1);
                View::button(format!("Row {i}"), Some(i))
                    .key(format!("row-{i}"))
                    .height(32.0)
            })
            .height(160.0)
            .key("vlist")]
            .padding(10.0)
        })
        .update(|picked, msg| {
            if let Some(i) = msg {
                *picked = Some(i);
            }
        })
        .test();

    // 10,000 items, viewport 160 / 32 = 5 rows + overscan -> far fewer than 100 built.
    assert!(built.get() < 40, "built {} rows", built.get());
    assert!(app.node("row-500").is_err());
    app.click("row-1")?;
    assert_eq!(*app.state(), Some(1));

    // Scroll down 20 notches (960 DIP) to materialize row 30+.
    for _ in 0..20 {
        app.wheel_at(80.0, 80.0, -120);
    }
    let offset = app.scroll_area_offset("vlist").unwrap_or(0.0);
    assert!(offset > 700.0, "offset was {offset}");
    app.click("row-30")?;
    assert_eq!(*app.state(), Some(30));
    Ok(())
}

#[test]
fn wrap_row_and_auto_grid_reflow_on_resize() -> ningora::Result<()> {
    let mut app = App::new("Layout", ())
        .size(500, 300)
        .view(|_| {
            col![
                View::wrap_row()
                    .gap(8.0)
                    .row_gap(6.0)
                    .child(
                        View::badge("Tag A", BadgeTone::Accent)
                            .width(100.0)
                            .key("t0")
                    )
                    .child(
                        View::badge("Tag B", BadgeTone::Success)
                            .width(100.0)
                            .key("t1")
                    )
                    .child(View::badge("Tag C", BadgeTone::Warn).width(100.0).key("t2")),
                View::auto_grid(140.0)
                    .gap(10.0)
                    .row_gap(10.0)
                    .child(View::card(View::text("One")).key("g0"))
                    .child(View::card(View::text("Two")).key("g1"))
                    .child(View::card(View::text("Three")).key("g2")),
            ]
            .padding(16.0)
            .gap(16.0)
        })
        .update(|_, ()| {})
        .test();

    // Wide: all 3 wrap items on one row, all 3 grid cards on one row.
    assert_eq!(app.node("t0")?.bounds.y, app.node("t2")?.bounds.y);
    assert_eq!(app.node("g0")?.bounds.y, app.node("g2")?.bounds.y);

    // Narrow: both wrap_row and auto_grid reflow onto multiple rows.
    app.resize(240, 400);
    assert!(app.node("t2")?.bounds.y > app.node("t0")?.bounds.y);
    assert!(app.node("g2")?.bounds.y > app.node("g0")?.bounds.y);
    Ok(())
}

#[test]
fn context_menu_double_click_shortcuts_and_open_window() -> ningora::Result<()> {
    #[derive(Clone, Debug, PartialEq, Eq)]
    enum Msg {
        Context,
        Double,
        Shortcut,
        OpenChild,
    }
    #[derive(Default)]
    struct State {
        events: Vec<String>,
    }

    let mut app = App::new("Main", State::default())
        .size(360, 240)
        .on_key(|vk, mods| {
            (vk == 0x4B && mods.ctrl && mods.alt && !mods.shift).then_some(Msg::Shortcut)
        })
        .view(|_| {
            col![View::button("Target", Msg::OpenChild)
                .key("target")
                .on_context_menu(Msg::Context)
                .on_double_click(Msg::Double),]
            .padding(16.0)
        })
        .update_with(|state, msg, ctx| match msg {
            Msg::Context => state.events.push("context".into()),
            Msg::Double => state.events.push("double".into()),
            Msg::Shortcut => state.events.push("shortcut".into()),
            Msg::OpenChild => {
                let child = App::new("Inspector", ())
                    .size(280, 200)
                    .view(|_| View::text("Child"))
                    .update(|_, ()| {})
                    .into_scene();
                ctx.open_window(child);
            }
        })
        .test();

    app.right_click("target")?;
    app.double_click("target")?;
    assert!(app.press_key(
        0x4B,
        Modifiers {
            ctrl: true,
            alt: true,
            ..Modifiers::default()
        }
    ));
    app.click("target")?;
    assert_eq!(app.state().events, ["context", "double", "shortcut"]);
    assert_eq!(app.opened_windows(), ["Inspector"]);
    Ok(())
}

#[cfg(feature = "file-drop")]
#[test]
fn file_drop_emits_dropped_paths() {
    use std::path::PathBuf;

    let mut app = App::new("Drop", Vec::<PathBuf>::new())
        .size(360, 240)
        .on_drop_files(Some)
        .view(|_| View::text("Drop here"))
        .update(|state, paths| *state = paths)
        .test();

    app.drop_files([PathBuf::from("a.txt"), PathBuf::from("b.txt")]);
    assert_eq!(
        *app.state(),
        [PathBuf::from("a.txt"), PathBuf::from("b.txt")]
    );
}

#[test]
fn universal_on_click_view_context_and_declarative_polish() -> ningora::Result<()> {
    #[derive(Clone, Debug, PartialEq, Eq)]
    enum Msg {
        CardClicked,
        BadgeClicked,
        PickAccent([u8; 3]),
        SetDark,
        #[cfg(feature = "backdrop")]
        SetAcrylic,
    }
    #[derive(Default)]
    struct State {
        clicks: Vec<&'static str>,
        observed_mode: Option<ThemeMode>,
        observed_dark: bool,
        observed_accent: [u8; 3],
    }

    let img = ImageData::from_rgba(2, 2, vec![255; 16]).ok_or("failed to create image")?;
    let mut app = App::new("Polish", State::default())
        .size(480, 360)
        .view_with(move |_state, ctx| {
            let mode = ctx.theme_mode();
            let accent = ctx.accent();
            let dpi = ctx.dpi();
            let dark = ctx.is_dark();
            col![
                row![
                    View::text(format!("{mode:?} dark={dark} {dpi}"))
                        .tint(BadgeTone::Accent)
                        .text_align(TextAlign::Center)
                        .key("status-text"),
                    View::vertical_divider(),
                    View::color_choice(
                        ACCENTS[2].0,
                        accent == ACCENTS[2].0,
                        Msg::PickAccent(ACCENTS[2].0)
                    )
                    .key("swatch-2"),
                    View::badge("Click me", BadgeTone::Success)
                        .on_click(Msg::BadgeClicked)
                        .key("badge-click"),
                ]
                .gap(8.0),
                View::card(View::text("Clickable card").text_align(TextAlign::End))
                    .on_click(Msg::CardClicked)
                    .key("card-click"),
                View::image(img.clone())
                    .image_fit(ImageFit::Cover)
                    .width(64.0)
                    .height(32.0),
                View::button("Dark", Msg::SetDark).key("set-dark"),
            ]
            .padding(16.0)
            .gap(10.0)
        })
        .update_with(|state, msg, ctx| match msg {
            Msg::CardClicked => state.clicks.push("card"),
            Msg::BadgeClicked => state.clicks.push("badge"),
            Msg::PickAccent(rgb) => {
                state.observed_accent = rgb;
                ctx.set_accent(rgb);
            }
            Msg::SetDark => {
                state.observed_mode = Some(ThemeMode::Dark);
                state.observed_dark = true;
                ctx.set_theme(ThemeMode::Dark);
            }
            #[cfg(feature = "backdrop")]
            Msg::SetAcrylic => ctx.set_backdrop(Backdrop::Acrylic),
        })
        .test();

    app.click("card-click")?;
    app.click("badge-click")?;
    app.click("swatch-2")?;
    app.click("set-dark")?;
    assert_eq!(app.state().clicks, ["card", "badge"]);
    assert_eq!(app.state().observed_accent, ACCENTS[2].0);
    assert_eq!(app.state().observed_mode, Some(ThemeMode::Dark));
    assert!(app.state().observed_dark);
    let status = &app.node("status-text")?.name;
    assert!(status.contains("Dark"), "status={status}");
    assert!(status.contains("dark=true"), "status={status}");
    assert!(status.contains("96"), "status={status}");
    #[cfg(feature = "backdrop")]
    app.send(Msg::SetAcrylic);
    Ok(())
}

#[test]
fn tooltips_scope_sender_tokens_and_virtual_list_from() -> ningora::Result<()> {
    #[cfg(feature = "virtual-list")]
    use std::rc::Rc;
    use std::time::Duration;

    #[derive(Clone)]
    enum Msg {
        ScopedClick,
        GrabSender,
        Ping(usize),
        ApplyTokens,
        PreviewDpi(Option<u32>),
        #[cfg(feature = "virtual-list")]
        PickItem(String),
    }
    #[derive(Default)]
    struct State {
        sender: Option<AppSender<Msg>>,
        pings: Vec<usize>,
        scoped_clicks: usize,
        #[cfg(feature = "virtual-list")]
        picked: String,
    }

    #[cfg(feature = "virtual-list")]
    let items: Rc<[&'static str]> = Rc::from(["Alpha", "Beta", "Gamma"]);
    let mut app = App::new("Ergonomics", State::default())
        .size(480, 420)
        .view(move |_state| {
            let scoped = View::scope(
                "hdr",
                row![View::button("Go", Msg::ScopedClick).key("btn")].gap(6.0),
            );
            let col = col![
                View::badge("Hover tip", BadgeTone::Neutral)
                    .tooltip("Badge tooltip")
                    .key("tip-badge"),
                scoped,
                View::button("Grab", Msg::GrabSender).key("grab"),
                View::button("Tokens", Msg::ApplyTokens).key("tokens"),
                View::button("DPI150", Msg::PreviewDpi(Some(144))).key("dpi"),
            ]
            .padding(16.0)
            .gap(10.0);
            #[cfg(feature = "virtual-list")]
            let col = col.child(
                View::virtual_list_from(items.clone(), 34.0, |i, label| {
                    View::button(*label, Msg::PickItem((*label).to_owned()))
                        .key(format!("item-{i}"))
                        .height(34.0)
                })
                .height(120.0)
                .key("vlist-from"),
            );
            col
        })
        .update_with(|state, msg, ctx| match msg {
            Msg::ScopedClick => state.scoped_clicks += 1,
            Msg::GrabSender => state.sender = Some(ctx.sender()),
            Msg::Ping(n) => state.pings.push(n),
            Msg::ApplyTokens => ctx.set_tokens(ThemeTokens::new().body_size(16.0)),
            Msg::PreviewDpi(dpi) => ctx.set_preview_dpi(dpi),
            #[cfg(feature = "virtual-list")]
            Msg::PickItem(label) => state.picked = label,
        })
        .test();

    // Non-control tooltip arms and reveals after TIP_ARM delay.
    let (x, y) = app.node("tip-badge")?.bounds.center();
    app.hover_at(x, y);
    app.advance(Duration::from_millis(600))?;
    assert_eq!(app.tooltip(), Some("Badge tooltip"));

    // View::scope prefixes child keys.
    app.click("hdr.btn")?;
    assert_eq!(app.state().scoped_clicks, 1);

    // AppSender delivers cross-window / background messages.
    app.click("grab")?;
    let sender = app
        .state()
        .sender
        .clone()
        .ok_or("sender was not captured")?;
    assert!(sender.send(Msg::Ping(42)));
    app.wait_for(Duration::from_secs(1), |s| s.pings == [42])?;

    // Dynamic tokens and preview DPI commands succeed cleanly.
    app.click("tokens")?;
    app.click("dpi")?;

    #[cfg(feature = "virtual-list")]
    {
        app.click("item-1")?;
        assert_eq!(app.state().picked, "Beta");
    }
    Ok(())
}
