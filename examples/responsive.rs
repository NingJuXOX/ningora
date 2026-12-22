//! Responsive control showcase. All values are local to this example.
use ningora::prelude::*;

#[derive(Clone)]
enum Msg {
    Page(usize),
    ToggleList,
    Sound(usize),
    Volume(f32),
    ToggleBusy,
}

struct Demo {
    page: usize,
    open: bool,
    sound: usize,
    volume: f32,
    busy: bool,
}

impl Demo {
    fn view(&self, viewport: Size2) -> View<Msg> {
        let pages = [("偏好设置", Msg::Page(0)), ("收藏夹", Msg::Page(1))];
        let navigation = if viewport.width < 680.0 {
            View::tabs(self.page, pages)
        } else {
            View::navigation(self.page, pages).width(144.0)
        };
        let content = if self.page == 0 {
            self.settings()
        } else {
            View::empty_state("暂无收藏", "收藏的项目会显示在这里。")
        };
        row![navigation.key("pages"), content.grow(1.0)]
            .align_items(Align::Start)
            .padding(20.0)
            .gap(20.0)
            .stack_below(640.0)
    }

    fn settings(&self) -> View<Msg> {
        let sound = View::select(
            self.sound,
            self.open,
            Msg::ToggleList,
            [
                ("默认", Msg::Sound(0)),
                ("清泉", Msg::Sound(1)),
                ("风铃", Msg::Sound(2)),
            ],
        );
        let audio = col![
            View::setting_row("提示音", "选择提示音样式", sound.key("sound")),
            View::divider(),
            View::setting_row(
                "音量",
                "拖动或使用方向键调整",
                View::slider(self.volume, Msg::Volume).key("volume")
            ),
        ]
        .gap(16.0);
        let indicator = if self.busy {
            row![
                View::spinner().accessible_name("正在加载"),
                View::text("正在加载")
            ]
            .gap(10.0)
            .align_items(Align::Center)
        } else {
            View::progress(self.volume).accessible_name("当前音量")
        };
        col![
            View::section("声音", audio),
            View::section(
                "指示器预览",
                col![
                    View::switch_row("模拟加载", "关闭后显示当前音量", self.busy, Msg::ToggleBusy)
                        .key("busy"),
                    indicator,
                ]
                .gap(16.0)
            ),
        ]
        .gap(24.0)
    }

    fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Page(index) => {
                self.page = index;
                self.open = false;
            }
            Msg::ToggleList => self.open = !self.open,
            Msg::Sound(index) => {
                self.sound = index;
                self.open = false;
            }
            Msg::Volume(value) => self.volume = value,
            Msg::ToggleBusy => self.busy = !self.busy,
        }
    }
}

fn main() -> ningora::Result<()> {
    let state = Demo {
        page: 0,
        open: false,
        sound: 0,
        volume: 0.4,
        busy: false,
    };
    App::new("Ningora · 响应式布局", state)
        .size(840, 540)
        .min_size(320, 280)
        .view_with_size(Demo::view)
        .update(Demo::update)
        .run()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ningora::ui::{AccessibilityRole, TextMeasure, TextRequest, Ui};

    struct Meter;
    impl TextMeasure for Meter {
        fn measure(&self, request: &TextRequest<'_>) -> Size2 {
            let natural = request.text.chars().count() as f32 * 14.0;
            let width = request.max_width.unwrap_or(natural).max(1.0);
            Size2::new(natural.min(width), 22.0 * (natural / width).ceil())
        }
    }

    #[test]
    fn compact_and_wide_pages_fit_and_keep_the_same_input() -> Result<(), &'static str> {
        let mut ui = Ui::new();
        let state = Demo {
            page: 0,
            open: true,
            sound: 1,
            volume: 0.4,
            busy: false,
        };
        for width in [840.0, 680.0, 679.0, 320.0, 840.0] {
            let viewport = Size2::new(width, 380.0);
            ui.prepare_scrolled(&state.view(viewport), viewport, &Meter);
            let tabs: Vec<_> = ui
                .accessibility()
                .iter()
                .filter(|n| n.role == AccessibilityRole::Tab)
                .collect();
            assert_eq!(tabs.len(), 2);
            assert_eq!(tabs[0].bounds.y == tabs[1].bounds.y, width < 680.0);
            for node in ui.accessibility() {
                assert!(
                    node.bounds.x >= 0.0 && node.bounds.right() <= width + 0.01,
                    "{} outside {width}: {:?}",
                    node.name,
                    node.bounds
                );
            }
            let slider = ui.accessibility_node("volume").ok_or("volume")?;
            assert_eq!(slider.numeric_value, Some(0.4));
            assert!(ui.accessibility_node("busy").ok_or("busy")?.bounds.y > slider.bounds.bottom());
        }
        Ok(())
    }
}
