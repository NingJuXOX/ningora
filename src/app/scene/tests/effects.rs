use super::*;
#[cfg(feature = "dialog")]
use crate::ui::AccessibilityRole;
use std::time::Duration;

#[test]
fn workers_and_woken_futures_deliver_on_the_ui_thread() {
    use std::thread;
    let owner = thread::current().id();
    let app = App::new("Worker", Vec::new())
        .view(|_| View::button("Start", (0, owner)))
        .update_with(move |state, (n, worker), ctx| {
            assert_eq!(thread::current().id(), owner);
            if n == 0 {
                assert!(ctx.spawn(|| (1, thread::current().id())).is_ok());
                assert!(ctx
                    .spawn_async(async {
                        let mut first = true;
                        std::future::poll_fn(|cx| {
                            if std::mem::take(&mut first) {
                                cx.waker().wake_by_ref();
                                std::task::Poll::Pending
                            } else {
                                std::task::Poll::Ready((2, thread::current().id()))
                            }
                        })
                        .await
                    })
                    .is_ok());
            } else {
                assert_ne!(worker, owner);
                state.push(n);
            }
        });
    let mut scene = AppScene::new(app);
    scene.update((0, owner));
    let until = Instant::now() + Duration::from_secs(3);
    while scene.app.state.len() < 2 && Instant::now() < until {
        scene.idle();
        thread::yield_now();
    }
    scene.app.state.sort();
    assert_eq!(scene.app.state, [1, 2]);
    assert!(!scene.frame(0.016));
    assert!(!scene.wants_frames());
}

#[test]
fn closing_releases_parked_futures_and_does_not_wait_for_blocking_work(
) -> Result<(), Box<dyn std::error::Error>> {
    use std::sync::mpsc;
    let timeout = Duration::from_secs(3);
    let ctx = Context::<()>::new();
    let (started, ready) = mpsc::channel();
    let (dropped, done) = mpsc::channel::<()>();
    let (release, wait) = mpsc::channel::<()>();
    let (signal, received) = mpsc::channel();
    ctx.spawn_async(async move {
        let _guard = dropped;
        let _notified = started.send(());
        std::future::pending::<()>().await;
    })?;
    ctx.spawn(move || {
        let _begun = signal.send(1);
        let _released = wait.recv_timeout(timeout);
        let _finished = signal.send(2);
    })?;
    ready.recv_timeout(timeout)?;
    assert_eq!(received.recv_timeout(timeout)?, 1);
    drop(ctx);
    assert_eq!(
        done.recv_timeout(timeout),
        Err(mpsc::RecvTimeoutError::Disconnected)
    );
    release.send(())?;
    assert_eq!(received.recv_timeout(timeout)?, 2);
    Ok(())
}

#[test]
fn context_commands_are_deferred_and_target_the_next_view() {
    let app = App::new("Before", false)
        .view(|show| {
            let top = col![View::title("Top").key("top"), View::space(200.0)];
            if *show {
                top.child(View::text_input("", "Edit", |_| false).key("new"))
            } else {
                top
            }
        })
        .update_with(|show, open, ctx| {
            if open {
                *show = true;
                ctx.set_title("After");
                ctx.set_theme(ThemeMode::Light);
                ctx.set_accent([2, 3, 4]);
                ctx.request_redraw();
                ctx.focus("new");
            } else {
                ctx.scroll_to("top");
                ctx.minimize();
                ctx.close();
            }
        });
    let mut scene = AppScene::new(app);
    scene.prepare(300.0, 100.0);
    scene.update(true);
    assert_eq!(scene.title(), "After");
    assert_eq!(scene.theme.mode, ThemeMode::Light);
    assert_eq!(scene.theme.accent, [2, 3, 4]);
    assert!(scene.needs_flush() && scene.window.redraw && scene.window.title);
    scene.flush(); // No HWND is attached.
    assert!(!scene.needs_flush());
    scene.prepare(300.0, 100.0);
    assert_eq!(scene.ui.focused_key(), Some("new"));
    assert!(scene.ui.scroll_offset() > 0.0);
    scene.update(false);
    scene.prepare(300.0, 100.0);
    assert_eq!(scene.ui.scroll_offset(), 0.0);
    assert_eq!(scene.ui.focused_key(), Some("new"));
    assert!(scene.window.close && scene.window.minimize);
}

#[cfg(feature = "dialog")]
#[test]
fn modal_blocks_background_and_restores_the_edit_after_escape() -> Result<(), &'static str> {
    let app = App::new("Modal", Vec::new())
        .view(|_| {
            col![
                View::text_input("", "Edit", |_| "change").key("edit"),
                View::button("Action", "background").key("button"),
                View::space(400.0),
            ]
        })
        .update_with(|messages, msg, ctx| {
            if msg == "open" {
                ctx.dialog(
                    Dialog::new("Delete?")
                        .description("Permanent")
                        .confirm("Delete", "yes")
                        .cancel("Keep", "no")
                        .danger(),
                );
            } else {
                messages.push(msg);
            }
        });
    let mut scene = AppScene::new(app);
    scene.prepare(360.0, 280.0);
    assert!(scene.key(9, false));
    assert!(scene.inline_ime());
    let background = scene
        .ui
        .accessibility_node("button")
        .ok_or("button")?
        .id
        .raw();
    scene.update("open");
    let time = Instant::now();
    scene.advance(time + Duration::from_millis(300), 0.016);
    scene.prepare(360.0, 280.0);
    assert_eq!(scene.accessibility()[0].role, AccessibilityRole::Dialog);
    assert!(scene
        .accessibility()
        .iter()
        .any(|node| node.focused && node.name == "Keep"));
    assert!(!scene
        .accessibility()
        .iter()
        .any(|node| node.id.raw() == background));
    assert!(!scene.accessibility_action(background, &AccessibilityAction::Click));
    assert!(!scene.inline_ime());
    assert!(!scene.ime_commit("hidden"));
    scene.insert_char('a');
    scene.wheel(-120);
    scene.pointer_down(5.0, 48.0);
    scene.pointer_up(5.0, 48.0);
    assert!(scene.app.state.is_empty());
    assert_eq!(scene.ui.scroll_offset(), 0.0);
    scene.key(9, true);
    scene.prepare(360.0, 280.0);
    assert!(scene
        .accessibility()
        .iter()
        .any(|node| node.focused && node.name == "Delete"));
    scene.key(27, false);
    scene.key(13, false);
    assert_eq!(scene.app.state, ["no"]);
    assert!(scene.modal.is_some());
    scene.advance(time + Duration::from_secs(1), 0.016);
    scene.prepare(360.0, 280.0);
    assert!(scene.modal.is_none());
    assert_eq!(scene.ui.focused_key(), Some("edit"));
    assert!(scene.inline_ime());
    Ok(())
}

#[cfg(feature = "dialog")]
#[test]
fn modal_actions_are_single_shot_and_toast_waits_for_dismissal() -> Result<(), &'static str> {
    let app = App::new("Confirm", 0)
        .view(|_| View::button("Open", 0))
        .update_with(|count, msg: i32, ctx| {
            if msg == 0 {
                ctx.dialog(Dialog::new("Continue?").confirm("OK", 1));
            } else {
                *count += msg;
                ctx.toast("Done");
            }
        });
    let mut scene = AppScene::new(app);
    for action in 0..3 {
        scene.update(0);
        let now = Instant::now();
        scene.advance(now + Duration::from_millis(260), 0.016);
        scene.prepare(280.0, 190.0);
        let button = scene
            .accessibility()
            .iter()
            .find(|node| node.name == "OK")
            .ok_or("OK")?;
        let id = button.id.raw();
        let (x, y) = button.bounds.center();
        assert!(button.focused && x < 280.0 && y < 190.0);
        match action {
            0 => {
                scene.key(13, false);
            }
            1 => {
                scene.pointer_down(x, y);
                scene.pointer_up(x, y);
            }
            _ => assert!(scene.accessibility_action(id, &AccessibilityAction::Click)),
        }
        assert!(!scene.accessibility_action(id, &AccessibilityAction::Click));
        assert_eq!(scene.app.state, action + 1);
        assert!(scene
            .accessibility()
            .iter()
            .all(|n| n.role != AccessibilityRole::Status));
        scene.advance(now + Duration::from_secs(1), 0.016);
        scene.prepare(280.0, 190.0);
        assert!(scene
            .accessibility()
            .iter()
            .any(|n| n.role == AccessibilityRole::Status && n.name == "Done"));
    }
    Ok(())
}

#[test]
fn toast_replaces_previous_status_sleeps_then_expires() {
    let app = App::new("Toast", ())
        .view(|_| View::button("Show", "one"))
        .update_with(|_, text: &'static str, ctx| ctx.toast_for(text, Duration::from_secs(2)));
    let mut scene = AppScene::new(app);
    scene.update("one");
    scene.update("two");
    assert!(scene.wants_frames());
    let now = Instant::now();
    scene.advance(now + Duration::from_secs(1), 0.016);
    scene.prepare(380.0, 220.0);
    assert!(!scene.wants_frames());
    assert_eq!(scene.accessibility().len(), 2);
    assert_eq!(scene.accessibility()[1].name, "two");
    assert!(!scene.advance(now + Duration::from_secs(2), 0.016));
    assert!(scene.advance(now + Duration::from_secs(4), 0.016));
    scene.prepare(380.0, 220.0);
    assert!(scene.toast.is_none() && !scene.wants_frames());
    assert_eq!(scene.accessibility().len(), 1);
}

#[test]
fn named_tracks_reverse_without_jumping_and_retire_when_absent() {
    let app = App::new("Motion", Some(0.0))
        .view_with(|goal, ctx| {
            assert_eq!(ctx.size().width, 300.0);
            let Some(goal) = goal else {
                return View::column();
            };
            let t = ctx.animate(
                "offset",
                *goal,
                Motion::Linear {
                    duration: 1.0,
                    min_step: 0.0,
                },
            );
            col![View::button("Go", ()).translate_y(100.0 * t).key("button")]
        })
        .update(|_, ()| {});
    let mut scene = AppScene::new(app);
    scene.prepare(300.0, 180.0);
    assert!(!scene.wants_frames());
    scene.app.state = Some(1.0);
    scene.prepare(300.0, 180.0);
    assert!(scene.wants_frames());
    scene.frame(0.5);
    scene.prepare(300.0, 180.0);
    assert_eq!(scene.accessibility()[1].bounds.y, 50.0);
    scene.app.state = Some(0.0);
    scene.prepare(300.0, 180.0);
    assert_eq!(scene.accessibility()[1].bounds.y, 50.0);
    scene.frame(0.25);
    scene.prepare(300.0, 180.0);
    assert_eq!(scene.accessibility()[1].bounds.y, 25.0);
    scene.app.state = None;
    scene.prepare(300.0, 180.0);
    assert!(!scene.wants_frames());
    scene.app.state = Some(1.0);
    scene.prepare(300.0, 180.0);
    assert_eq!(scene.accessibility()[1].bounds.y, 100.0);
    assert!(!scene.wants_frames());
}

#[test]
fn opacity_and_translation_affect_entire_subtree_including_hit_targets() {
    let app = App::new("Transform", (1.0, 0))
        .view(|state| {
            col![View::card(View::button("Go", ()))
                .translate_y(70.0)
                .opacity(state.0)]
        })
        .update(|state, ()| state.1 += 1);
    let mut scene = AppScene::new(app);
    scene.prepare(300.0, 180.0);
    for y in [20.0, 90.0] {
        scene.pointer_down(30.0, y);
        scene.pointer_up(30.0, y);
    }
    assert_eq!(scene.app.state.1, 1);
    scene.app.state.0 = 0.0;
    scene.prepare(300.0, 180.0);
    assert_eq!(scene.accessibility().len(), 1);
    assert!(!scene.key(9, false));
    scene.pointer_down(30.0, 90.0);
    scene.pointer_up(30.0, 90.0);
    assert_eq!(scene.app.state.1, 1);
}
