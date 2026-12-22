//! A small, in-memory text tool. No files or network access.
use ningora::prelude::*;

#[derive(Clone)]
enum Msg {
    Edit(String),
    Count,
    Counted(usize),
    AskClear,
    Clear,
    Cancel,
}

#[derive(Default)]
struct Editor {
    text: String,
    count: Option<usize>,
    busy: bool,
}

impl Editor {
    fn view(&self, ctx: &mut ViewContext<'_>) -> View<Msg> {
        let target = if self.count.is_some() { 1.0 } else { 0.0 };
        let reveal = ctx.animate("count", target, Motion::ease_out(200));
        let result = self
            .count
            .map_or_else(String::new, |count| format!("非空白字符数  {count}"));
        let actions = row![
            View::primary_button("统计", Msg::Count).disabled(self.busy || self.text.is_empty()),
            View::button("清空", Msg::AskClear).disabled(self.busy || self.text.is_empty()),
        ]
        .gap(12.0);
        col![
            View::title("文本统计"),
            View::text_area(&self.text, "输入文本", Msg::Edit)
                .key("editor")
                .disabled(self.busy)
                .grow(1.0),
            actions,
            View::text(result)
                .opacity(reveal)
                .translate_y((1.0 - reveal) * 8.0),
        ]
        .padding(24.0)
        .gap(16.0)
    }

    fn update(&mut self, msg: Msg, ctx: &mut Context<Msg>) {
        match msg {
            Msg::Edit(value) => {
                self.text = value;
                self.count = None;
            }
            Msg::Count if !self.busy => {
                let text = self.text.clone();
                self.busy = true;
                if ctx
                    .spawn(move || {
                        Msg::Counted(text.chars().filter(|ch| !ch.is_whitespace()).count())
                    })
                    .is_err()
                {
                    self.busy = false;
                    ctx.toast("无法启动统计任务");
                }
            }
            Msg::Count => {}
            Msg::Counted(count) => {
                self.busy = false;
                self.count = Some(count);
                ctx.toast("统计完成");
                ctx.focus("editor");
            }
            Msg::AskClear => ctx.dialog(
                Dialog::new("清空文本？")
                    .description("清空后无法恢复。")
                    .confirm("清空", Msg::Clear)
                    .cancel("保留", Msg::Cancel)
                    .danger(),
            ),
            Msg::Clear => {
                self.text.clear();
                self.count = None;
                ctx.toast("文本已清空");
                ctx.focus("editor");
            }
            Msg::Cancel => ctx.focus("editor"),
        }
    }
}

fn main() -> ningora::Result<()> {
    App::new("Ningora · 文本统计", Editor::default())
        .size(520, 460)
        .min_size(320, 320)
        .view_with(Editor::view)
        .update_with(Editor::update)
        .run()
}

#[test]
fn ime_and_modal_restore_the_editor() -> ningora::Result<()> {
    use std::time::Duration;

    let mut app = App::new("Effects", Editor::default())
        .view_with(Editor::view)
        .update_with(Editor::update)
        .test();
    app.focus("editor")?;
    assert!(app.ime_preedit("wen", 3));
    assert!(app.state().text.is_empty());
    assert!(app.ime_commit("文本"));
    app.send(Msg::AskClear);
    assert_eq!(app.focused(), Some("cancel"));
    app.click("cancel")?;
    app.settle(Duration::from_secs(1))?;
    assert_eq!(app.state().text, "文本");
    app.send(Msg::AskClear);
    app.click("confirm")?;
    app.settle(Duration::from_secs(1))?;
    assert!(app.state().text.is_empty());
    assert_eq!(app.focused(), Some("editor"));
    assert_eq!(app.node("ningora.toast")?.name, "文本已清空");
    Ok(())
}
