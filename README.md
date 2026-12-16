<h1 align="center">Ningora</h1>

Windows 上的 Fluent 风格 UI 组件库：直接画在 Direct2D/DirectWrite 上，即时模式——没有控件树、没有保留状态，一个场景每帧从设计令牌和动画值里画出来。仅依赖 `windows` crate，Rust 2021。

<p align="center"><img src="assets/gallery.png" alt="ningora 展示页"></p>

上图为 `ningora-gallery` 展示页：顶栏主题切换与主题色、DPI 芯片、组件的五态并排（默认/悬停/按下/禁用/焦点）。

## 设计取向

- 即时模式：无控件树、无 id 栈；命中测试由场景自己做，组件只暴露几何与状态函数。
- 一切视觉来自令牌：颜色、圆角、边框宽度、字重都在 `theme` 里；组件不写死颜色。
- 动画集中管理：所有过渡由 `AnimationManager` 的轨道驱动，组件不持有私有计时器。
- 单线程假设：渲染与命中都在窗口线程；内部用线程局部缓存（`thread_local`/`RefCell`）。

## 模块地图

| 模块 | 职责 |
|---|---|
| `paint.rs` | D2D 笔刷/画刷缓存与绘制原语；笔刷按 (brush, 参数) 缓存，容量满时淘汰一半而非全清 |
| `widgets.rs` | 控件几何与状态：按钮、开关、滑块、输入框、菜单、对话框、卡片、边框帧（`frame()`） |
| `text_edit.rs` | 多行输入框 `TextEdit` 的编辑状态（光标、锚点、选区、滚动）与绘制 `text_area()`：输入、退格、粘贴、拖选、Ctrl+A/C/V、Shift+方向键 |
| `anim.rs` | `AnimationManager` 与轨道（线性/指数趋近/smoothstep），悬停、按下、主题交叉淡化等令牌时长 |
| `host.rs` | 窗口创建、消息循环、D2D/DWrite 目标、帧节拍（pacer）、DPI 处理 |
| `geom.rs` | 矩形/圆角/命中几何工具 |
| `glyph.rs` | 光栅字形与托盘形状工具 |
| `theme.rs` | 设计令牌：浅色/深色/跟随系统，六枚主题色 |
| `frame.rs` | `Scene` trait 与 `run_scene` 驱动入口 |
| `gallery.rs` | 展示页 bin `ningora-gallery`（lib 内 `pub mod`，仅展示用） |

## 接到你自己的项目

```toml
[dependencies]
ningora = { git = "https://github.com/NingJuXOX/ningora", tag = "v0.1.8" }
```

本地联调可临时换 `path = "../ningora"`，或用 `[patch]` 覆盖；验证完还原 tag。

实现 `Scene` 并交给 `run_scene`：

```rust
use ningora::frame::{run_scene, Scene};

struct MyApp { /* 你的状态 */ }

impl Scene for MyApp {
    fn frame(&mut self, dt: f32) -> bool {
        // 推进动画、读输入、更新状态；返回 true 表示还需要下一帧
        true
    }
    fn wants_frames(&self) -> bool {
        // 有动画在跑或交互进行中时返回 true；全静态时返回 false 让窗口停帧省电
        false
    }
    fn on_presented(&mut self, at: std::time::Instant) -> bool {
        // 每帧呈现后回调；返回 true 关窗
        false
    }
    fn attach(&mut self, hwnd: isize) {
        // 拿到窗口句柄：设图标、绑定输入、初始化 D2D 目标
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    run_scene(Box::new(MyApp { /* ... */ }))
}
```

要点：

- `wants_frames()` 为 false 时窗口不跑帧节拍：静态界面零 CPU，但也不会主动重绘——需要重绘时自行 `invalidate` 或保持至少一帧动画在跑。
- 帧节拍固定：`frame(dt)` 每拍调用一次；动画时长以令牌为准（悬停 0.11s 线性、按下 0.09s、主题 0.24s 指数趋近、开关旋钮 0.11s、导航胶囊 0.14s、焦点环 0.16s smoothstep）。
- 主题切换走交叉淡化轨道，不要自己插值颜色。
- DPI 由 host 处理：窗口按 DIP 设计尺寸缩放，文字走 DirectWrite；换显示器时跟随模式会按系统建议矩形重排。

## 展示页

```sh
cargo run --bin ningora-gallery
```

展示页覆盖：主题跟随/浅色/深色与六枚主题色、DPI 芯片（跟随/100/125/150/175/200%）、每个基础组件的五态并排与可点实物、页底 96 DIP 标尺。键盘：Tab 移焦点、空格/回车确认、左右键调滑块、Esc 先关对话框再关菜单。

## 测试与门禁

- `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`（40 项）在 CI 全跑；提交前本地跑齐再推。
- 版本约定：改动推 main 后打 tag（如 `v0.1.8`）；下游项目以 git tag 依赖，先推库再推下游。
