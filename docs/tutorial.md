# 从一个输入框到可测试的清单应用

本教程使用 Windows 上的 Rust 1.85 或更新版本。所有 Rust 片段都用 `.test()` 驱动界面，可以通过 `cargo test --doc` 检查。完整应用位于 `examples/checklist.rs`，在内存中保存任务，关闭后清空。

## 1. 先跑通无窗口测试

如果在相邻目录新建项目，在它的 `Cargo.toml` 中添加本地依赖。

```toml
[dependencies]
ningora = { path = "../ningora" }
```

在 ningora 仓库内可分别运行以下命令。这些命令不会执行示例的窗口入口。

```sh
cargo test --doc
cargo test --test headless
cargo test --example checklist
```

下面的测试让按钮同时接收鼠标和键盘输入。点击时，框架会定位控件、检查命中、模拟按下和释放，再把消息交给更新函数。按钮保留了焦点，因此按 Enter 会再次触发同一动作。

```rust
use ningora::prelude::*;
use ningora::testing::Key;

fn main() -> ningora::Result<()> {
    let mut app = App::new("计数", 0)
        .view(|n| col![
            View::text(format!("已添加 {n} 项")).key("label"),
            View::button("添加", 1).key("add"),
        ])
        .update(|n, delta: i32| *n += delta)
        .test();

    app.click("add")?;
    assert_eq!(app.focused(), Some("add"));
    assert!(app.press(Key::Enter));
    assert_eq!(*app.state(), 2);
    assert_eq!(app.node("label")?.name, "已添加 2 项");
    Ok(())
}
```

## 2. 保存输入并给动态列表分配稳定身份

`view` 从状态构造界面。输入框的回调收到完整的新字符串，`update` 负责保存它。给每一项分配独立的 ID，删除、筛选或排序时继续使用这个 ID。示例中新增的任务只追加到列表，完整版还使用递增的 `next_id` 来避免删除后复用 ID。

```rust
use ningora::prelude::*;

#[derive(Default)]
struct List {
    draft: String,
    tasks: Vec<String>,
}
#[derive(Clone)]
enum Msg { Edit(String), Add }

fn application() -> BoxedApp<List, Msg> {
    App::new("清单", List::default())
        .view(|state| {
            let entry = row![
                View::text_input(&state.draft, "新任务", Msg::Edit)
                    .grow(1.0).key("draft"),
                View::primary_button("添加", Msg::Add)
                    .disabled(state.draft.trim().is_empty()).key("add"),
            ].gap(10.0).stack_below(280.0);
            col![entry].gap(12.0).padding(16.0)
                .children(state.tasks.iter().enumerate().map(|(id, title)| {
                    View::text(title).key(format!("task-{id}"))
                }))
        })
        .update_with(|state, msg, ctx| match msg {
            Msg::Edit(text) => state.draft = text,
            Msg::Add => {
                let text = state.draft.trim();
                if !text.is_empty() {
                    state.tasks.push(text.to_owned());
                    state.draft.clear();
                    ctx.focus("draft");
                }
            }
        })
        .boxed()
}

fn main() -> ningora::Result<()> {
    let mut app = application().test();
    assert!(app.click("add").is_err());
    app.type_text("draft", "  整理文档  ")?;
    app.click("add")?;
    assert_eq!(app.state().tasks, ["整理文档"]);
    assert_eq!(app.node("task-0")?.name, "整理文档");
    assert_eq!(app.focused(), Some("draft"));
    app.resize(300, 240);
    let input = app.node("draft")?.bounds;
    assert!(app.node("add")?.bounds.y >= input.bottom());
    let info = app.snapshot();
    assert!(info.issues.is_empty(), "{info}");
    Ok(())
}
```

这里的 `.boxed()` 把两个回调收进可命名的 `BoxedApp<List, Msg>`。同一个 `application()` 函数既可供测试使用，也可以在程序的 `main` 中调用 `application().run()`。只有后者会创建窗口。

断点按扣除内边距后的内容宽度计算。300 DIP 宽的窗口扣除两侧各 16 DIP 后只剩 268 DIP，因此按钮会移到输入框下方。要检查缩放时的行为，可用 `app.resize_pixels(450, 360, 144)` 模拟同样大小的客户区。

## 3. 用弹窗确认操作，用虚拟时间检查提示

本节使用默认启用的 `dialog` feature。弹窗打开后，测试只能定位弹窗内的节点。确认和取消按钮的 key 分别是 `confirm` 和 `cancel`。危险操作默认聚焦取消按钮。按 Esc 或点击取消后，原页面重新接收输入。

```rust
use ningora::prelude::*;
use ningora::testing::Key;
use std::time::Duration;

#[derive(Clone)]
enum Msg { Ask, Clear }

# #[cfg(not(feature = "dialog"))]
# fn main() {}
# #[cfg(feature = "dialog")]
fn main() -> ningora::Result<()> {
    let mut app = App::new("清单", 3)
        .view(|_| View::button("清除", Msg::Ask).key("clear"))
        .update_with(|count, msg, ctx| match msg {
            Msg::Ask => ctx.dialog(Dialog::new("确认清除？")
                .confirm("清除", Msg::Clear).danger()),
            Msg::Clear => {
                *count = 0;
                ctx.toast_for("已清除", Duration::from_secs(1));
            }
        })
        .test();

    app.click("clear")?;
    assert_eq!(app.focused(), Some("cancel"));
    assert!(app.press(Key::Escape));
    app.settle(Duration::from_secs(1))?;
    assert_eq!(*app.state(), 3);
    app.click("clear")?;
    app.click("confirm")?;
    app.settle(Duration::from_secs(1))?;
    assert_eq!(*app.state(), 0);
    assert_eq!(app.node("ningora.toast")?.name, "已清除");
    app.advance(Duration::from_secs(2))?;
    assert!(app.node("ningora.toast").is_err());
    Ok(())
}
```

`settle` 在动画停止请求帧时返回，停留中的提示仍可见。可见的 `spinner` 会持续请求帧，超时会返回带节点清单的错误。`advance` 按指定时长推进动画和提示计时，适合检查中间状态。两者都使用模拟时钟，独立于真实时间。

## 4. 区分后台工作与动画时钟

后台任务在真实线程上执行。用 `wait_for` 等待特定业务状态并设置实际超时，避免固定休眠。如果回调会访问文件、网络或其他外部资源，请在测试中注入内存数据源。框架会隔离界面线程的剪贴板和窗口命令，应用自定义的外部操作仍由调用方控制。

```rust
use ningora::prelude::*;
use std::time::Duration;

#[derive(Clone)]
enum Msg { Start, Done(usize), Failed }
fn main() -> ningora::Result<()> {
    let mut app = App::new("统计", None)
        .view(|_| View::button("统计", Msg::Start).key("start"))
        .update_with(|result, msg, ctx| match msg {
            Msg::Start => {
                if ctx.spawn(|| Msg::Done("第一项\n第二项".lines().count())).is_err() {
                    *result = Some(Msg::Failed);
                }
            }
            other => *result = Some(other),
        })
        .test();
    app.click("start")?;
    app.wait_for(Duration::from_secs(2), Option::is_some)?;
    assert!(matches!(app.state(), Some(Msg::Done(2))));
    Ok(())
}
```

## 5. 诊断失败

测试失败时打印 `app.snapshot()`。各行包含节点序号、角色、key、DIP 边界、焦点和可见性。格式化输出省略输入值，原始 `nodes()` 仍包含完整语义数据。避免把私密内容放进 key。

| 现象 | 检查方法 |
|---|---|
| `duplicate key` | 同一父节点下有重复 key。给列表项使用数据 ID。 |
| `ambiguous key` | 活动树里有多个同名节点。不同分组允许相同 key，但按 key 操作时需要唯一匹配。 |
| `overflow` | 检查节点尺寸、父容器内边距和断点。允许整页纵向滚动。临时位移动画越过容器也可能触发提示。 |
| `missing accessible name` | 检查语义名称是否为空。为无文字按钮、开关和滑块设置 `.accessible_name(...)`。 |
| 点击失败 | 检查控件是否被禁用、被覆盖，或当前已有弹窗。框架会尝试滚动到屏幕外的目标。 |
| 边界和实窗有差异 | 默认测量器估算文字宽度和行高。用 `set_meter` 注入实现 `TextMeasure` 的测量器。 |

在需要实窗调试时，构建器上的 `.debug(true)` 会启用检查层，F2 可切换显示。叠层显示布局边界、悬停或焦点节点的 key 和尺寸、DPI、活动动画数量以及绘制提交前的 CPU 用时。未启用时不绘制叠层。

## 6. 阅读完整示例

建议从 `examples/checklist.rs` 的 `application()` 开始，再读 `Checklist::view`、`Checklist::update` 和文件末尾的测试。练习时可先添加“标记全部完成”的消息，再验证筛选后是否出现空状态，以及清除后新增任务的 ID 是否保持唯一。

- `examples/counter.rs` 展示最小应用。
- `examples/settings.rs` 展示表单和两种输入控件。
- `examples/responsive.rs` 展示自适应导航、选择器和进度指示器。
- `examples/effects.rs` 展示后台统计、Toast、确认框和自定义动画。
- `tests/headless.rs` 展示剪贴板隔离、输入法、命中、模拟 DPI、虚拟时钟和异步等待。

无窗口测试不会调用自绘回调，也不创建 Direct2D 目标或 Windows UI Automation 提供器。它能检查布局数据、输入路径、模型和语义树。字体实际渲染、系统窗口行为和读屏器效果需要另行验证。
