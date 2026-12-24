# Ningora

用 Rust 写 Windows 桌面界面。用 `View` 描述页面，按钮、键盘和后台任务通过消息更新应用状态。同一份界面可以在原生窗口里运行，也可以在测试中直接点击、输入和检查焦点。

[入门教程](docs/tutorial.md) · [示例目录](examples) · [公开 API 测试](tests/headless.rs) · [构建体积指南](docs/size-guide.md)

![Ningora 组件展示页，可对照主题色、DPI 和控件的不同交互状态](assets/gallery.png)

## 先运行一个示例

在 Windows 上准备 Rust 1.85 或更高版本，以及对应工具链的链接器。进入仓库根目录，任选一条命令运行。关闭示例窗口后，终端会返回提示符。

```powershell
cargo run --locked --example counter
cargo run --locked --example responsive
cargo run --locked --bin ningora-gallery
```

计数器展示最小的消息循环。缩窄 `responsive` 窗口，可以看到侧栏变成标签页。想比较深浅主题、DPI、悬停和键盘焦点效果，打开 [Gallery](src/bin/ningora-gallery/gallery.rs)。

## 在自己的项目中使用

`v0.4.0` 标签已包含 `App` 和下面的无窗口测试接口；也可直接从 [Releases](https://github.com/NingJuXOX/ningora/releases/latest) 下载 `ningora-gallery-0.4.0-x64.exe` 体验展示页。

在应用的 `Cargo.toml` 的 `[dependencies]` 中加入这一行：

```toml
ningora = { git = "https://github.com/NingJuXOX/ningora", tag = "v0.4.0" }
```

如果正在本地联调，也可临时改用 `ningora = { path = "../ningora" }`。

将下面的代码保存到 `demo/src/main.rs`。在 `demo` 目录执行 `cargo run` 打开窗口，执行 `cargo test` 验证同一套交互。

```rust
use ningora::prelude::*;

fn counter() -> BoxedApp<i32, i32> {
    App::new("计数器", 0)
        .size(360, 240)
        .view(|count| {
            View::center(
                col![
                    View::title(format!("计数 {count}")).key("value"),
                    View::primary_button("加一", 1).key("add"),
                ]
                .gap(16.0),
            )
        })
        .update(|count, delta| *count += delta)
        .boxed()
}

fn main() -> ningora::Result<()> {
    counter().run()
}

#[test]
fn click_then_enter() -> ningora::Result<()> {
    use ningora::testing::Key;

    let mut app = counter().test();
    app.click("add")?;
    assert_eq!(app.focused(), Some("add"));
    assert!(app.press(Key::Enter));
    assert_eq!(*app.state(), 2);
    assert_eq!(app.node("value")?.name, "计数 2");
    Ok(())
}
```

这里的消息是一个整数。按钮每次激活都发出 `1`，`update` 把它加到计数上，`view` 根据新值生成标题。测试还检查了鼠标点击后按 Enter 能否再次触发按钮，以及辅助功能树里的标题是否同步更新。

当操作多起来时，可以像 [设置页](examples/settings.rs) 那样把消息换成枚举。`.boxed()` 让工厂函数有一个明确的返回类型，直接在 `main` 中构造并运行时可以省略。

## 按任务找示例

| 想实现的功能 | 从这里开始 | 关注点 |
| --- | --- | --- |
| 单页表单 | [settings.rs](examples/settings.rs) | 开关、滑块、单行输入和恢复默认值 |
| 动态列表 | [checklist.rs](examples/checklist.rs) | 输入、筛选、删除确认和稳定的控件标识 |
| 宽窄窗口共用页面 | [responsive.rs](examples/responsive.rs) | `view_with_size` 选择导航方式，`stack_below` 根据容器宽度改为纵向排列 |
| 文本编辑和后台任务 | [effects.rs](examples/effects.rs) | 多行输入、命令、任务完成消息和动画 |
| 自定义窗口场景 | [declarative.rs](examples/declarative.rs) | 将输入、绘制和 Windows UI Automation 接入 `Scene` |

### 状态、焦点与异步任务

- **让状态有明确的归属。** 输入框把编辑后的字符串交给消息处理函数。把新值存回应用状态，下一次构建视图时再传给输入框。
- **给会移动的控件稳定的 `key`。** 例如用任务 ID 生成 `task-42`。列表重排后，焦点、编辑状态和测试仍能找到原来的任务。用行号作为标识，删掉第一行后就可能指向另一项。
- **把耗时工作移出窗口线程。** 用 `update_with` 取得 [Context](src/app/context.rs)，通过 `spawn` 或 `spawn_async` 返回一条完成消息，再更新状态。聚焦、滚动、Toast 和对话框也由 `Context` 发起。
- **按需请求动画。** `view_with` 提供 `ViewContext`，可用命名轨道驱动过渡。需要自己处理帧调度时，查看 [窗口宿主](src/frame.rs) 的 `frame` 和 `wants_frames`。

### 什么时候用底层接口

普通单窗口应用从 [App](src/app/mod.rs) 开始。它负责把 DPI、键盘、鼠标、输入法、滚动和动画接到页面。需要自行安排绘制顺序、命中测试或原生消息时，实现 `frame::Scene`，交给 `frame::run_scene` 启动。两种入口共用一个窗口宿主。

| 层次 | 主要接口 |
| --- | --- |
| 页面与布局 | [View](src/ui/view.rs)、[复合控件](src/ui/view/composites.rs)、[布局计算](src/ui/layout.rs) |
| 即时绘制 | [widgets](src/widgets/mod.rs)、[交互状态](src/interact.rs)、[Direct2D 与 DirectWrite](src/paint.rs) |
| 视觉与动效 | [主题和调色板](src/theme.rs)、[动画轨道](src/anim.rs)、[几何与 DIP 换算](src/geom.rs) |
| 输入与调试 | [文本编辑](src/text_edit.rs)、[布局检查器](src/debug.rs)、[无窗口测试](src/app/scene/testing.rs) |

Ningora 只处理界面。即使使用 [PowerCard](src/widgets/power.rs) 这样的设备卡片，读数、连接状态和图片也由调用方提供。库可以独立构建，使用它不需要安装 BatteryTray。

## 调试与测试

在应用构造链中加入 `.debug(true)`，运行窗口后按 **F2** 切换布局检查器。自动化测试可以用 `.test()` 创建 `TestApp`，通过 `snapshot()` 检查页面结构。无窗口测试适合覆盖消息和交互逻辑，系统输入法、真实显示缩放和读屏软件仍需在 Windows 窗口中核对。

在 Ningora 仓库根目录运行以下检查。

```powershell
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo test --locked --examples
```

只检查教程可运行 `cargo test --locked --doc`。只检查下游可用的测试接口可运行 `cargo test --locked --test headless`。

## 按需选择功能

默认启用 `text-area`、`dialog` 和 `virtual-list`。如果应用只需要确认弹窗，可以把依赖行改成下面这样。

```toml
ningora = { git = "https://github.com/NingJuXOX/ningora", tag = "v0.4.0", default-features = false, features = ["dialog"] }
```

`text-area` 提供声明式多行编辑，`dialog` 提供应用层弹窗，`virtual-list` 提供虚拟列表。关闭这三项后仍可使用单行输入、IME、Windows UI Automation、动画和 Toast。另有四个按需开启的可选特性：`device-widgets`（设备电量卡片等组件）、`file-dialog`（系统文件对话框）、`file-drop`（文件拖放）和 `backdrop`（背景材质）。[功能对照表](docs/size-features.md) 列出了不同示例的依赖与实测体积。

要比较编译选项对同一个程序的影响，可在库根目录将计数器编译到两个不同目录。

```powershell
cargo build --locked --release --example counter --target-dir target/ordinary
cargo build --locked --release --example counter --target-dir target/compact --config tools/compact.toml
```

紧凑配置只对指定的构建生效。下游应用的发布配置由其工作区决定，详见[构建指南](docs/size-guide.md)。

## 许可证

[MIT](LICENSE)
