//! A session-only checklist. The window and the tests use the same builder.
use ningora::prelude::*;

#[derive(Clone)]
enum Msg {
    Edit(String),
    Add,
    Toggle(u64),
    Filter,
    AskClear,
    Clear,
}

struct Task {
    id: u64,
    title: String,
    done: bool,
}

#[derive(Default)]
struct Checklist {
    draft: String,
    next_id: u64,
    tasks: Vec<Task>,
    only_open: bool,
}

impl Checklist {
    fn view(&self, ctx: &mut ViewContext<'_>) -> View<Msg> {
        let done = self.tasks.iter().filter(|task| task.done).count();
        let total = self.tasks.len();
        let fraction = done as f32 / total.max(1) as f32;
        let progress = ctx.animate("completion", fraction, Motion::ease_out(200));
        let entry = row![
            View::text_input(&self.draft, "输入新任务", Msg::Edit)
                .accessible_name("新任务")
                .key("draft")
                .grow(1.0),
            View::primary_button("添加", Msg::Add)
                .key("add")
                .disabled(self.draft.trim().is_empty()),
        ]
        .gap(10.0)
        .stack_below(280.0);
        let summary = col![
            View::text(format!("已完成 {done} / {total}")).key("summary"),
            View::progress(progress)
                .key("progress")
                .accessible_name("完成进度"),
            View::switch_row("只看未完成", "", self.only_open, Msg::Filter).key("filter"),
        ]
        .gap(12.0);
        let rows = self
            .tasks
            .iter()
            .filter(|task| !self.only_open || !task.done)
            .map(|task| {
                View::switch_row(&task.title, "", task.done, Msg::Toggle(task.id))
                    .key(format!("task-{}", task.id))
            });
        let list = if total == 0 {
            View::empty_state("暂无任务", "在上方输入内容并点击添加")
        } else if self.only_open && done == total {
            View::empty_state("全部完成", "关闭筛选可查看已完成的任务")
        } else {
            View::card(View::column().gap(16.0).children(rows))
        };
        col![
            View::title("今日清单"),
            entry,
            View::card(summary),
            list,
            View::button("清除已完成", Msg::AskClear)
                .key("clear")
                .disabled(done == 0),
        ]
        .gap(16.0)
        .padding(if ctx.size().width < 420.0 { 16.0 } else { 28.0 })
    }

    fn update(&mut self, msg: Msg, ctx: &mut Context<Msg>) {
        match msg {
            Msg::Edit(text) => self.draft = text,
            Msg::Add => {
                let title = self.draft.trim();
                if title.is_empty() {
                    return;
                }
                self.tasks.push(Task {
                    id: self.next_id,
                    title: title.to_owned(),
                    done: false,
                });
                self.next_id += 1;
                self.draft.clear();
                ctx.focus("draft");
            }
            Msg::Toggle(id) => {
                if let Some(task) = self.tasks.iter_mut().find(|t| t.id == id) {
                    task.done = !task.done;
                }
            }
            Msg::Filter => self.only_open = !self.only_open,
            Msg::AskClear => {
                let count = self.tasks.iter().filter(|task| task.done).count();
                if count > 0 {
                    ctx.dialog(
                        Dialog::new("清除已完成的任务？")
                            .description(format!("将移除 {count} 项任务，清除后无法恢复。"))
                            .confirm("清除", Msg::Clear)
                            .cancel_label("取消")
                            .danger(),
                    );
                }
            }
            Msg::Clear => {
                self.tasks.retain(|task| !task.done);
                ctx.toast("已清除完成项");
                ctx.focus("draft");
            }
        }
    }
}

fn application() -> BoxedApp<Checklist, Msg> {
    App::new("今日清单", Checklist::default())
        .size(580, 620)
        .min_size(300, 280)
        .view_with(Checklist::view)
        .update_with(Checklist::update)
        .boxed()
}

fn main() -> ningora::Result<()> {
    let debug = std::env::args().any(|arg| arg == "--debug-ui");
    application().debug(debug).run()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ningora::testing::Key;
    use std::time::Duration;

    #[test]
    fn add_filter_cancel_and_clear() -> ningora::Result<()> {
        let mut app = application().debug(true).test();
        assert!(app.click("add").is_err());
        for text in ["核对清单", "整理文档"] {
            app.type_text("draft", text)?;
            app.click("add")?;
            assert_eq!(app.focused(), Some("draft"));
        }
        app.click("task-0")?;
        app.settle(Duration::from_secs(1))?;
        assert_eq!(app.node("progress")?.numeric_value, Some(0.5));
        app.click("filter")?;
        assert!(app.node("task-0").is_err());
        assert_eq!(app.node("task-1")?.name, "整理文档");
        app.resize(300, 280);
        app.click("clear")?;
        assert_eq!(app.focused(), Some("cancel"));
        assert!(app.press(Key::Escape));
        app.settle(Duration::from_secs(1))?;
        assert_eq!(app.state().tasks.len(), 2);
        app.click("clear")?;
        app.settle(Duration::from_secs(1))?;
        app.click("confirm")?;
        app.settle(Duration::from_secs(1))?;
        assert_eq!(app.node("ningora.toast")?.name, "已清除完成项");
        assert_eq!(app.state().tasks.len(), 1);
        assert_eq!(app.focused(), Some("draft"));
        assert_eq!(app.node("task-1")?.name, "整理文档");
        assert_eq!(app.node("progress")?.numeric_value, Some(0.0));
        Ok(())
    }

    #[test]
    fn responsive_layout_keeps_identity_and_has_no_warnings() -> ningora::Result<()> {
        let mut app = application().test();
        app.type_text("draft", "读完一章")?;
        app.click("add")?;
        let id = app.node("task-0")?.id;
        for width in [800, 420, 312, 311, 300] {
            app.resize(width, 320);
            let info = app.snapshot();
            assert!(info.issues.is_empty(), "{info}");
            assert_eq!(app.node("task-0")?.id, id);
            let input = app.node("draft")?.bounds;
            let add = app.node("add")?.bounds;
            assert_eq!(add.y >= input.bottom(), width < 312);
        }
        Ok(())
    }
}
