<h1 align="center">Ningora</h1>

Windows 上的 Fluent 风格 UI 组件库：直接画在 Direct2D/DirectWrite 上，即时模式——没有控件树、没有保留状态，一个场景每帧从设计令牌和动画值里画出来。仅依赖 `windows` crate，Rust 2021。

<p align="center"><img src="assets/gallery.png" alt="ningora 展示页"></p>

上图为 `ningora-gallery` 展示页：顶栏主题切换与主题色、DPI 芯片、组件的五态并排（默认/悬停/按下/禁用/焦点）。

## 设计取向

- 即时模式：无控件树、无 id 栈；命中测试由场景自己做，组件只暴露几何与状态函数。
- 一切视觉来自令牌：颜色、圆角、边框宽度、字重都在 `theme` 里；组件不写死颜色。
- 动画集中管理：所有过渡由 `AnimationManager` 的轨道驱动，组件不持有私有计时器。
- 单线程假设：渲染与命中都在窗口线程；内部用线程局部缓存（`thread_local`/`RefCell`）。

## 每帧的三件套

每帧先准备三样东西，之后所有组件函数都围绕它们：

```rust
use ningora::{anim, interact, paint, theme, widgets};
use ningora::geom::Rect;

let palette = app.theme.palette(&app.anim);            // theme.rs：令牌调色板
let mut hits: Vec<interact::Hot> = Vec::new();         // 命中区域，帧末交给 hit_at
let mut paint = widgets::Paint {
    target: &app.d2d,                                  // &ID2D1HwndRenderTarget
    fonts: &app.fonts,                                 // &paint::Fonts
    palette,
    hits: &mut hits,
};
```

- `interact::Visual { hover, press, focus, disabled }`：组件的四态输入，从动画轨道取——`interact::visual_of(&anim, id, disabled)`，交互事件用 `interact::sync_visual` 写目标值（通道常量 `anim::CH_HOVER/CH_PRESS/CH_FOCUS`…）。
- `interact::Hot { id, rect, disabled, kind }`：组件带 `id` 时自己往 `paint.hits` 里推；帧末 `interact::hit_at(&hits, x, y)` 还原点击。传 `None` 的 id 表示只画不响应。
- `interact::Role { Subtle, Primary, Danger }`：按钮/确认钮的语义色。

## 组件速查（widgets.rs）

所有组件统一签名骨架：`(paint, rect, …内容, visual, id: Option<u32>)`。

| 组件 | 说明 |
|---|---|
| `button(paint, rect, label, role, visual, id)` | 三角色按钮，悬停/按下/禁用/焦点四态自动混色 |
| `icon_button(paint, rect, glyph, visual, id)` | 图标钮，`Glyph` 见 interact.rs |
| `switch(paint, rect, knob, visual, id)` | 开关轨道；`knob` 0..1 由动画通道 `anim::KNOB` 驱动 |
| `switch_label(paint, rect, label, knob, visual, id)` | 开关+文字一行 |
| `checkbox(paint, rect, label, checked, visual, id)` | 勾选框 |
| `slider(paint, rect, value, visual, id)` + `slider_value_at` / `slider_span` | 滑块与取值换算 |
| `toggle(paint, rect, label, knob, visual, id)` | 设置行里的开关组合件 |
| `setting_switch_row(paint, rect, title, hint, knob, visual, id)` | 标题+说明+右侧开关的整行 |
| `setting_row(paint, rect, title, hint)` | 只读设置行 |
| `text_field(paint, rect, value, placeholder, caret, visual, id)` | 单行输入；`caret` 为 `Some(i)` 表示聚焦 |
| `text_area(paint, rect, value, hint, edit, focused, visual, id)` | 多行编辑，状态在 `text_edit::TextEdit`（见下） |
| `heading / body_text / body_muted / muted / caption / section_title` | 文字层级，字体与颜色全来自调色板 |
| `frame(paint, rect, radius, border, alpha, width, inner, inner_alpha)` | 等宽边框：先填边框色再内缩填内色 |
| `plate(paint, rect, id)` | 整块点击热区（列表行等） |
| `divider(paint, rect, label)` | 分隔线/分组标题 |
| `stepper(paint, rect, labels, step)` | 步骤条；配套 `nav_slot` / `nav_marker_span` / `navigation` + `Nav` |
| `dialog(paint, client, reveal, dialog)` | 模态对话框；`Dialog { title, body, confirm, ids, danger, extra, confirm_label }`，`reveal` 0..1 由 `anim::REVEAL` 驱动 |
| `toast_bubble(paint, rect, label, reveal)` / `popover(...)` / `tooltip_bubble(...)` | 浮层三件套，各自一条 reveal 轨道 |
| `battery_indicator / battery_vertical / battery_progress(paint, rect, percent, charging)` | 电量三形态；颜色走 `theme::level_color` |
| `device_icon(paint, rect, kind, selected)` / `status_badge` / `connection_status(paint, rect, state, pulse)` | 设备与状态符号 |
| `card(paint, rect, title, body)` / `device_card(...)` + `DeviceSample` | 卡片与设备卡 |
| `icon_row(paint, rect, title, kinds, selected, visual_of, base_id, pick_id)` | 一排图标选择钮+说明+选中钮 |
| `Flex::column(rect, gap)` / `Flex::row(...)` | 布局容器：`push` 每个子项主轴尺寸（或 `push_measure` 只读测量），`rects()` 取各子矩形 |
| `Scroll { offset, max }` + `wheel(delta, step)` / `set_max(max)` | 列表页滚动状态：wheel 移动 offset 并 clamp，`set_max` 在内容高度变化时重钳；页面读 `offset` 平移绘制 |

## 模块划分

`widgets` 对外是一个整体（`widgets::button` 等名字不变），内部按职责分四个模块：`controls`（按钮/开关/勾选/滑块及行组合件）、`layout`（Flex/分隔/导航/步骤条/对话框/浮层）、`media`（电量/设备符号/卡片）、`text`（输入框/文字层级/光标助手）。新增控件时先选对模块；跨模块复用走 `super::` 导入，`Paint` 与命中入口 `hit` 在 `widgets/mod.rs`（`hit` 为 `pub(crate)`）。单元测试集中在 `widgets/mod.rs` 底部。

## 文本编辑（text_edit.rs）

多行/单行输入的状态机与库解耦：值在调用方手里（`String`），`TextEdit` 只管光标、选区、滚动、剪贴。

```rust
struct App { edit: ningora::text_edit::TextEdit, protocol: String, caret: usize /* 单行用 */ }
// 每帧绘制：
widgets::text_area(&mut paint, rect, &app.protocol, hint, &mut app.edit, focused, visual, Some(ID_PROTOCOL));
// 输入事件：
app.edit.insert(&mut app.protocol, ch);   // 逐字
app.edit.backspace(&mut app.protocol);
app.edit.paste(&mut app.protocol);        // 走 ningora::clipboard
app.edit.key(&mut app.protocol, vk, shift, ctrl);  // 方向键/全选等
// 鼠标：click / drag / wheel(text, x, y, delta)；reveal 每帧跟随光标
```

单行输入不用 `TextEdit`：用 `widgets::caret_index/caret_insert/caret_backspace` 配合 `paint::text_prefix_width/text_hit_index` 自己维护一个 `caret`。

## 动画与主题（anim.rs / theme.rs）

- `AnimationManager`：每条轨道一个 `TrackId`（通道常量 `CH_HOVER/CH_PRESS/CH_FOCUS/CH_VALUE/CH_REVEAL/CH_LIGHT/CH_ACCENT_*`）；`set_goal(id, goal, motion)` 设目标，`tick(now, dt)` 推进，`get(id)` 读值，`moving()` 判断是否还有帧。
- 令牌时长：悬停 0.11s 线性、按下 0.09s、主题 0.24s、旋钮/滑轨指数趋近、焦点/浮层 0.16s smoothstep；主题切换只换轨道目标，不要自己插值颜色。
- `Theme { mode, accent }` + `ThemeMode { System, Light, Dark }`：`sync(&mut anim)` 把模式/主题色写进轨道，`palette(&anim)` 取当前调色板；`ACCENTS` 六枚主题色；`dark_palette/light_palette/blend` 为底层接口。

## 绘制原语（paint.rs）

`fill / stroke / ellipse / line / text`、`draw_area / area_height / area_caret / area_hit`（多行排版）、`clip_push / clip_pop`、`shadow / focus_ring / bar_shadow`、`glyph`、`image`（位图缓存）与 `text_prefix_width / text_hit_index`（字宽测量）。笔刷与位图按参数缓存，容量满淘汰一半。

## 接到你自己的项目

```toml
[dependencies]
ningora = { git = "https://github.com/NingJuXOX/ningora", tag = "v0.1.8" }
```

本地联调可临时换 `path = "../ningora"`，或用 `[patch]` 覆盖；验证完还原 tag。

实现 `Scene` 并交给 `run_scene`：

```rust
use ningora::frame::{run_scene, Scene};

impl Scene for MyApp {
    fn frame(&mut self, dt: f32) -> bool { true }        // 推进动画/读输入/画；true 要下一帧
    fn wants_frames(&self) -> bool { false }             // 全静态时 false 停帧省电
    fn on_presented(&mut self, at: Instant) -> bool { false }
    fn attach(&mut self, hwnd: isize) { /* 建 D2D 目标、绑输入 */ }
}
```

要点：`wants_frames()` 为 false 时窗口不跑帧节拍，需要重绘时自行 invalidate；DPI 由 host 按 DIP 缩放；键盘事件（Tab/方向键/Esc）在 host 转成 vk 交给场景。

## 展示页与门禁

- `cargo run --bin ningora-gallery`：主题/主题色、DPI 芯片、组件五态并排与可点实物、对话框/浮层演示。
- 提交前跑齐 `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`；改动推 main 后打 tag，下游以 tag 依赖，先推库再推下游。