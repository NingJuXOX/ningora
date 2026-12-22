//! A single scrollable settings page. State lives only for this session.
use ningora::{column, prelude::*};

#[derive(Clone)]
enum Msg {
    Enabled,
    Level(f32),
    Note(String),
    Reset,
}

struct Settings {
    enabled: bool,
    level: f32,
    note: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: true,
            level: 0.4,
            note: String::new(),
        }
    }
}

impl Settings {
    fn view(&self) -> View<Msg> {
        let notifications = row![
            View::text("接收通知"),
            View::spacer(),
            View::toggle(self.enabled, Msg::Enabled)
                .key("enabled")
                .accessible_name("接收通知"),
        ]
        .align_items(Align::Center);
        let volume = column![
            View::text(format!("提示音量  {:.0}%", self.level * 100.0)),
            View::slider(self.level, Msg::Level)
                .key("volume")
                .accessible_name("提示音量")
                .disabled(!self.enabled),
        ]
        .gap(8.0);

        column![
            View::title("通知设置"),
            View::card(column![notifications, View::divider(), volume].gap(16.0)),
            View::card(
                column![
                    View::text("备注"),
                    View::text_input(&self.note, "输入备注", Msg::Note)
                        .key("note")
                        .accessible_name("备注"),
                ]
                .gap(10.0)
            ),
            row![
                View::caption("仅在本次运行中生效"),
                View::spacer(),
                View::primary_button("恢复默认", Msg::Reset).key("reset"),
            ]
            .align_items(Align::Center),
        ]
        .padding(24.0)
        .gap(16.0)
    }

    fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Enabled => self.enabled = !self.enabled,
            Msg::Level(value) => self.level = value,
            Msg::Note(note) => self.note = note,
            Msg::Reset => *self = Self::default(),
        }
    }
}

fn main() -> ningora::Result<()> {
    App::new("Ningora 设置", Settings::default())
        .size(520, 440)
        .min_size(360, 240)
        .theme(ThemeMode::System)
        .accent([27, 107, 74])
        .view(Settings::view)
        .update(Settings::update)
        .run()
}
