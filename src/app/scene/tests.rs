use super::*;
mod effects;
use crate::prelude::*;
use crate::ui::{compute_layout, TextMeasure, TextRequest};

struct Meter;

#[test]
fn responsive_builder_receives_current_client_size_and_keeps_state() {
    let app = App::new("Responsive", 0)
        .view_with_size(|n, size| {
            let label = if size.width < 480.0 { "small" } else { "wide" };
            col![View::button(format!("{label} {n}"), 1).key("button")]
        })
        .update(|n, delta: i32| *n += delta);
    let mut scene = AppScene::new(app);
    scene.prepare(480.0, 240.0);
    assert_eq!(scene.accessibility()[1].name, "wide 0");
    assert!(scene.key(9, false));
    assert!(scene.key(13, false));
    scene.prepare(320.0, 240.0);
    assert_eq!(scene.accessibility()[1].name, "small 1");
    assert_eq!(scene.ui.focused_key(), Some("button"));
}

impl TextMeasure for Meter {
    fn measure(&self, _: &TextRequest<'_>) -> Size2 {
        Size2::new(24.0, 20.0)
    }
}

impl<S, M, V, U> AppScene<S, M, V, U>
where
    M: Clone + 'static,
    V: Fn(&S, &mut ViewContext<'_>) -> View<M>,
    U: FnMut(&mut S, M, &mut Context<M>),
{
    fn prepare(&mut self, w: f32, h: f32) {
        self.prepare_headless(Size2::new(w, h), &Meter);
    }
}

#[test]
fn mouse_keyboard_and_accessibility_dispatch_once_per_action() -> Result<(), &'static str> {
    let app = App::new("Counter", 0)
        .size(400, 280)
        .min_size(250, 180)
        .view(|_| View::center(View::button("+", 1).key("add")))
        .update(|n, delta: i32| *n += delta);
    let mut scene = AppScene::new(app);
    assert_eq!(scene.title(), "Counter");
    assert_eq!(scene.design_size(), (400.0, 280.0));
    assert_eq!(scene.min_size(), (250.0, 180.0));
    for dpi in [96, 120, 144, 192] {
        scene.set_dpi(dpi);
        scene.prepare(400.0, 280.0);
        let button = scene
            .ui
            .accessibility_node("add")
            .ok_or("missing add button")?;
        assert_eq!(button.bounds.x, 168.0);
        assert_eq!(button.bounds.y, 123.0);
        let id = button.id.raw();
        scene.pointer_move(200.0, 140.0);
        assert!(scene.hand_cursor());
        scene.pointer_down(200.0, 140.0);
        scene.pointer_up(200.0, 140.0);
        assert!(scene.key(0x0d, false));
        assert!(scene.accessibility_action(id, &AccessibilityAction::Click));
        scene.frame(0.016);
    }
    assert_eq!(scene.app.state, 12);
    Ok(())
}

#[test]
fn ime_preedit_is_transient_and_commit_and_edits_arrive_in_order() {
    let app = App::new("Text", Vec::<String>::new())
        .view(|_| col![View::text_input("", "Note", |value| value)])
        .update(|values, value| values.push(value));
    let mut scene = AppScene::new(app);
    scene.prepare(240.0, 200.0);
    scene.pointer_move(10.0, 12.0);
    assert!(scene.text_cursor() && !scene.hand_cursor());
    assert!(scene.key(9, false));
    assert!(scene.inline_ime());
    assert!(scene.ime_preedit("zhong", 5));
    assert!(scene.app.state.is_empty());
    assert!(scene.ime_commit("中"));
    assert!(scene.insert_char('文'));
    assert!(scene.key_with_modifiers(0x41, false, true));
    assert!(scene.insert_char('A'));
    assert_eq!(scene.app.state, ["中", "中文", "A"]);
}

#[test]
fn slider_updates_during_drag_before_release_or_repaint() {
    let app = App::new("Slider", 0.0)
        .view(|level| col![View::slider(*level, |value| value)])
        .update(|level, value| *level = value);
    let mut scene = AppScene::new(app);
    scene.prepare(200.0, 100.0);
    scene.pointer_down(100.0, 12.0);
    assert!((scene.app.state - 0.5).abs() < 0.01);
    scene.pointer_move(190.0, 12.0);
    assert!(scene.app.state > 0.9);
    scene.pointer_up(190.0, 12.0);
}

#[test]
fn overflow_scrolls_and_focus_returns_to_the_top() {
    let app = App::new("Scroll", ())
        .view(|_| {
            col![
                View::button("First", ()),
                View::space(200.0),
                View::card(View::button("Last", ()).key("last")),
            ]
        })
        .update(|_, ()| {});
    let mut scene = AppScene::new(app);
    scene.prepare(200.0, 100.0);
    scene.wheel(-120);
    assert_eq!(scene.ui.scroll_offset(), 48.0);
    assert!(scene.key(9, false));
    assert_eq!(scene.ui.scroll_offset(), 0.0);
    assert!(scene.key(9, false));
    assert_eq!(scene.ui.focused_key(), Some("last"));
    assert!(scene.ui.scroll_offset() > 100.0);
    scene.prepare(200.0, 500.0);
    assert_eq!(scene.ui.scroll_max(), 0.0);
    assert_eq!(scene.ui.scroll_offset(), 0.0);
}

#[test]
fn fixed_and_flexible_gaps_respect_available_space() {
    let view: View<()> = row![
        View::text("A").width(100.0),
        View::space(20.0),
        View::spacer(),
        View::text("B").width(100.0),
    ];
    let wide = compute_layout(&view, Size2::new(300.0, 60.0), &Meter);
    assert_eq!(wide.children[2].rect.w, 80.0);
    let narrow = compute_layout(&view, Size2::new(180.0, 60.0), &Meter);
    assert_eq!(narrow.children[1].rect.w, 20.0);
    assert_eq!(narrow.children[3].rect.x, 100.0);
}

#[test]
fn theme_and_control_animations_advance_together_and_stop() {
    let app = App::new("Theme", false)
        .accent([9, 100, 80])
        .view(|on| col![View::toggle(*on, ())])
        .update(|on, ()| *on = !*on);
    let mut scene = AppScene::new(app);
    scene.set_system_light(true);
    scene.attach(0);
    scene.prepare(240.0, 200.0);
    assert!(!scene.dark_caption());
    assert!(!scene.wants_frames());
    scene.set_system_light(false);
    scene.pointer_down(20.0, 12.0);
    scene.pointer_up(20.0, 12.0);
    scene.prepare(240.0, 200.0);
    assert!(scene.app.state && scene.wants_frames());
    assert!(scene.frame(0.016));
    let start = Instant::now();
    for step in 1..=100 {
        scene.advance(start + std::time::Duration::from_millis(step * 16), 0.016);
    }
    assert!(scene.dark_caption());
    assert!(!scene.wants_frames());
    assert!(!scene.advance(start + std::time::Duration::from_secs(2), 0.016));
    let contrast = crate::theme::light_palette([80, 90, 100]);
    scene.set_system_contrast(Some(contrast));
    assert_eq!(scene.theme.palette(&scene.animation), contrast);
    scene.set_system_contrast(None);
    assert!(scene.dark_caption());
}
