//! Small runnable tour of the declarative `ningora::ui` layer.
//! Run with: `cargo run --example declarative`

use std::time::Instant;

use ningora::frame::{self, Scene};
use ningora::paint::{self, Fonts};
use ningora::theme::{dark_palette, light_palette, ACCENTS};
use ningora::ui::{AccessibilityAction, AccessibilityNode, Size2, Ui, View};
use windows::Win32::Graphics::Direct2D::ID2D1HwndRenderTarget;

#[derive(Clone, Debug)]
enum Msg {
    Save,
    Toggle,
    SetSlider(f32),
    Text(String),
}

struct DeclarativeDemo {
    ui: Ui<Msg>,
    light: bool,
    saved: bool,
    enabled: bool,
    level: f32,
    note: String,
}

impl DeclarativeDemo {
    fn new(light: bool) -> Self {
        Self {
            ui: Ui::new(),
            light,
            saved: false,
            enabled: false,
            level: 0.35,
            note: String::new(),
        }
    }

    fn view(&self) -> View<Msg> {
        let status = if self.saved {
            "已保存"
        } else {
            "尚未保存"
        };
        let percent = (self.level * 100.0).round() as u32;
        View::column()
            .padding(28.0)
            .gap(14.0)
            .child(View::title("声明式界面 · Declarative UI"))
            .child(View::text(
                "只描述这一帧的样子；布局、焦点、悬停动画由 Ui 负责。",
            ))
            .child(
                View::row()
                    .gap(10.0)
                    .child(
                        View::primary_button("保存", Msg::Save)
                            .key("save")
                            .width(92.0),
                    )
                    .child(
                        View::toggle(self.enabled, Msg::Toggle)
                            .key("enabled")
                            .accessible_name("启用"),
                    )
                    .child(View::text(if self.enabled {
                        "已启用"
                    } else {
                        "已关闭"
                    })),
            )
            .child(
                View::text_input(self.note.clone(), "输入备注（支持中文与剪贴板）", Msg::Text)
                    .key("note")
                    .accessible_name("备注")
                    .accessible_description("单行备注")
                    .width(360.0),
            )
            .child(
                View::slider(self.level, Msg::SetSlider)
                    .key("level")
                    .accessible_name("亮度")
                    .width(280.0),
            )
            .child(View::caption(format!("亮度 {percent}% · {status}")))
            .child(View::caption(
                "Tab 切换焦点 · Enter/空格激活 · 方向键调整滑块",
            ))
    }

    fn accept(&mut self) {
        for event in self.ui.take_events() {
            match event.message {
                Msg::Save => self.saved = true,
                Msg::Toggle => self.enabled = !self.enabled,
                Msg::SetSlider(value) => {
                    self.level = value;
                    self.saved = false;
                }
                Msg::Text(value) => {
                    self.note = value;
                    self.saved = false;
                }
            }
        }
    }

    fn pointer(&mut self, x: f32, y: f32) -> bool {
        self.ui.pointer_move(x, y);
        true
    }
}

impl Scene for DeclarativeDemo {
    fn title(&self) -> &str {
        "Ningora 声明式界面"
    }
    fn class_name(&self) -> &str {
        "NingoraDeclarativeDemo"
    }
    fn design_size(&self) -> (f32, f32) {
        (760.0, 520.0)
    }
    fn min_size(&self) -> (f32, f32) {
        (520.0, 420.0)
    }
    fn attach(&mut self, _hwnd: isize) {}
    fn set_dpi(&mut self, _dpi: u32) {}
    fn set_system_light(&mut self, light: bool) {
        self.light = light;
    }
    fn hand_cursor(&self) -> bool {
        self.ui.hovered().is_some()
    }
    fn dark_caption(&self) -> bool {
        !self.light
    }

    fn accessibility(&self) -> &[AccessibilityNode] {
        self.ui.accessibility()
    }

    fn accessibility_action(&mut self, node: u64, action: &AccessibilityAction) -> bool {
        let handled = self.ui.accessibility_action(node, action.clone());
        self.accept();
        handled
    }

    fn frame(&mut self, dt: f32) -> bool {
        self.accept();
        self.ui.tick(Instant::now(), dt)
    }

    fn wants_frames(&self) -> bool {
        self.ui.wants_frames()
    }

    fn pointer_move(&mut self, x: f32, y: f32) -> bool {
        self.pointer(x, y)
    }
    fn pointer_leave(&mut self) {
        self.ui.pointer_leave();
    }

    fn pointer_down(&mut self, x: f32, y: f32) -> bool {
        self.ui.pointer_down(x, y);
        true
    }

    fn pointer_up(&mut self, x: f32, y: f32) -> bool {
        self.ui.pointer_up(x, y);
        self.accept();
        true
    }

    fn wheel(&mut self, delta: i32) {
        let _ = self.ui.wheel(delta, 48.0);
    }

    fn key(&mut self, vk: u16, shift: bool) -> bool {
        self.key_with_modifiers(vk, shift, false)
    }

    fn key_with_modifiers(&mut self, vk: u16, shift: bool, ctrl: bool) -> bool {
        let handled = self.ui.key_with_modifiers(vk, shift, ctrl);
        self.accept();
        handled
    }

    fn insert_char(&mut self, ch: char) -> bool {
        let handled = self.ui.insert_char(ch);
        self.accept();
        handled
    }

    fn paint(&mut self, target: &ID2D1HwndRenderTarget, fonts: &Fonts, w: f32, h: f32) {
        let accent = ACCENTS
            .first()
            .map(|entry| entry.0)
            .unwrap_or([27, 107, 74]);
        let palette = if self.light {
            light_palette(accent)
        } else {
            dark_palette(accent)
        };
        paint::clear(target, palette.bg);
        let view = self.view();
        self.ui
            .paint(&view, target, fonts, palette, Size2::new(w, h));
    }
}

fn main() {
    let light = std::env::args().any(|arg| arg == "--light");
    if let Err(error) = frame::run_scene(Box::new(DeclarativeDemo::new(light))) {
        eprintln!("无法启动声明式界面示例：{error}");
        std::process::exit(1);
    }
}
