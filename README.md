<h1 align="center">Ningora</h1>

Windows 上的 Fluent 风格 UI 组件库，使用 Rust 2021、Direct2D、DirectWrite 和 AccessKit。单窗口应用用 `App` 管理窗口、输入、DPI 和动画调度，用 `View` 描述界面。也可以直接使用底层的 `Scene` 和即时绘制 API。

[入门教程](docs/tutorial.md) · [完整清单应用](examples/checklist.rs) · [无窗口测试用例](tests/headless.rs)

<p align="center"><img src="assets/gallery.png" alt="ningora 展示页"></p>

上图为 `ningora-gallery` 展示页：顶栏主题切换与主题色、DPI 芯片、组件的五态并排（默认/悬停/按下/禁用/焦点）。

## 快速开始

单窗口应用可以直接使用 `App`。当前开发版可通过本地依赖 `ningora = { path = "../ningora" }` 接入。应用只需提供初始状态、视图和消息处理函数。

```rust
use ningora::prelude::*;

fn main() -> ningora::Result<()> {
    App::new("计数器", 0)
        .size(400, 280)
        .view(|count| {
            col![
                View::title(format!("计数：{count}")),
                row![View::button("减一", -1), View::primary_button("加一", 1)].gap(10.0),
            ]
            .padding(24.0)
            .gap(16.0)
        })
        .update(|count, delta: i32| *count += delta)
        .run()
}
```

- `view(&State) -> View<Msg>` 在绘制时调用。动画期间也会重建视图，耗时工作请放到界面线程之外。动态列表的控件应设置稳定的 `.key(...)`。
- `update(&mut State, Msg)` 按输入顺序接收消息，`Msg` 需实现 `Clone`。开关、滑块和输入框由应用保存值。输入法预编辑期间只更新显示，提交后再发送新值。
- `.size(w, h)` 指初始客户区，默认 800 × 600 DIP。`.min_size(w, h)` 指含标题栏和边框的窗口下限，默认 240 × 160 DIP。坐标和尺寸由宿主按当前 DPI 换算。
- `.theme(ThemeMode::System)` 默认跟随系统，也可选 `Light` 或 `Dark`。`.accent([27, 107, 74])` 设置 RGB 主题色。Windows 高对比度配色优先。
- `prelude::*` 提供 `row!` 和 `col!`。Rust 自带 `column!`，需要完整名称时可写 `ningora::column![...]` 或显式 `use ningora::column;`。
- `View::spacer()` 填充剩余空间，`View::space(16.0)` 留出固定间距，`View::center(content)` 双轴居中，`View::card(content)` 添加主题卡片。根容器保持自动高度时至少填满窗口，内容超出时整页纵向滚动，Tab 焦点自动滚入视口。

完整示例见 [计数器](examples/counter.rs) 和 [设置页](examples/settings.rs)。`App` 通过共享的 `frame::run_scene` 管理窗口、输入、无障碍和动画节拍，`.run()` 在当前线程运行至窗口关闭。需要直接处理原生窗口消息或自行组织多个绘制区域时可实现 `Scene`。

## 减小 Release 体积

在 ningora 目录运行 `cargo build --release --example counter --config tools/compact.toml` 可试用体积优化配置。其他项目可从自己的工作区根目录传入该配置文件的路径，已有 Release 设置不必重复添加。此配置保留无障碍支持和应用的 panic 策略。详见[三种发布配置、迁移方法与体积检查](docs/size-guide.md)。

默认启用 `text-area`（`View::text_area` 多行编辑）和 `dialog`（`Context::dialog` 确认弹窗）。只用单行输入的应用可以按需选择。比如需要弹窗的清单应用可以这样依赖本地库。

```toml
ningora = { path = "../ningora", default-features = false, features = ["dialog"] }
```

两项都不用时省略 `features`，保留 `default-features = false`。单行输入、IME、Windows UIA、动画和 Toast 不受这两个开关影响。已有依赖若写了 `default-features = false`，升级时要显式加回用到的功能。详见[功能组合与 EXE 实测](docs/size-features.md)。

## 调试与无窗口测试

将构建器末尾的 `.run()` 换成 `.test()`，即可得到 `TestApp`。它复用应用的视图、消息处理、布局和输入逻辑。要让示例和测试共用同一个构建函数，可用 `.boxed()` 返回 `BoxedApp<State, Msg>`。参见[清单应用及其测试](examples/checklist.rs)。

- 用 `click("add")`、`type_text("draft", "新任务")` 和 `press(Key::Enter)` 模拟输入。按 key 定位时只查询当前活动的语义树，打开 Dialog 后背景控件不可操作。
- 用 `resize_pixels(600, 300, 144)` 模拟 400 × 200 DIP 的客户区。用 `node(key)` 检查控件，用 `snapshot()` 查看布局、焦点、动画和重复 key、溢出、缺失无障碍名称等问题。
- 用 `advance` 推进虚拟时间，或用 `settle` 等到动画停止。后台线程仍按真实时间运行，用 `wait_for` 限时等待结果。
- 测试驱动使用独立的内存剪贴板和估算字体尺寸，不创建窗口。可用 `set_meter` 替换文字测量器。自定义绘制、系统输入和真实像素效果不在测试范围内。
- 在窗口应用中，`.debug(true)` 开启布局检查层，按 F2 切换。检查层显示节点边界、悬停或焦点控件、DPI、活动动画数和提交前耗时。清单示例通过 `--debug-ui` 参数开启。

在库目录运行以下无窗口检查。

```sh
cargo test --test headless
cargo test --examples
cargo test --doc
```

## 应用命令、后台任务与动画

普通页面可以继续用 `view` 和 `update`。需要应用命令时换用 `update_with`，需要动画值时换用 `view_with`。两者可以独立使用。参见 [文本统计示例](examples/effects.rs)。

```rust
use ningora::prelude::*;

#[derive(Clone)]
enum Msg { Toggle, Ask, Clear }

fn main() -> ningora::Result<()> {
    App::new("详情", false)
        .view_with(|shown, ctx| {
            let goal = if *shown { 1.0 } else { 0.0 };
            let t = ctx.animate("details", goal, Motion::ease_out(200));
            col![
                View::button("显示或隐藏", Msg::Toggle),
                View::button("清空", Msg::Ask),
                View::text("详情内容").opacity(t).translate_y(8.0 * (1.0 - t)),
            ].gap(12.0).padding(24.0)
        })
        .update_with(|shown, msg, ctx| match msg {
            Msg::Toggle => *shown = !*shown,
            Msg::Ask => ctx.dialog(Dialog::new("清空详情？")
                .description("清空后将隐藏详情。")
                .confirm("清空", Msg::Clear).danger()),
            Msg::Clear => {
                *shown = false;
                ctx.toast("已清空");
            }
        })
        .run()
}
```

### Context 与消息

- `ctx.set_title(title)`、`ctx.minimize()`、`ctx.close()` 在宿主释放场景借用后执行。每条消息都会触发界面更新，也可显式调用 `ctx.request_redraw()`。
- `ctx.set_theme(mode)`、`ctx.set_accent(rgb)` 更新主题目标。高对比度仍然优先。
- `ctx.focus("editor")` 在下一次布局后聚焦并滚动到对应控件。`ctx.scroll_to("section")` 可定位到任意带 key 的节点，保留当前焦点。同一轮布局采用最后一次定位请求。
- `ctx.toast(text)` 默认停留三秒。可用 `ctx.toast_for(text, duration)` 指定 `std::time::Duration`。新提示替换旧提示，停留期间由宿主空闲计时器检查到期时间，提示自身只在淡入淡出时请求动画帧。读屏器通过 Status 节点获取文字。
- `ctx.dialog(Dialog::new(title).confirm(label, msg).cancel(label, msg))` 打开确认框。省略按钮配置时对应按钮只关闭弹窗。`.danger()` 将初始焦点置于取消按钮。Tab、Shift+Tab 和方向键在弹窗内切换，Enter 或空格激活，Esc 取消。弹窗退出期间继续拦截背景输入。弹窗关闭后恢复页面焦点，弹窗期间收到的新 Toast 会在关闭后显示。

### 后台工作

`ctx.spawn(move || Msg::Loaded(load_data()))` 用于阻塞任务，`ctx.spawn_async(async move { Msg::Loaded(load_data_async().await) })` 用于可独立运行的 Future。两者都返回 `std::io::Result<()>`，表示线程是否启动成功。业务失败可通过自定义消息里的 `Result` 交给更新函数处理。

每个任务使用一个后台线程，适合少量独立工作。任务和消息需要满足 `Send + 'static`。没有内置 Tokio 或网络 I/O 运行时。完成结果按到达顺序在 UI 线程派发，工作线程通过 `frame::wake` 唤醒窗口。窗口关闭会唤醒并释放等待中的 Future，已经执行的阻塞调用自行结束，迟到的消息丢弃。

### 自定义动画

`ViewContext::size()` 返回当前客户区 DIP 尺寸。`ctx.animate(key, goal, motion)` 首次直接取目标值，目标变化时从当前值过渡，支持中途反向。每次构建视图时都要调用仍需保留的动画，未使用的轨道会被回收。一个窗口内用不同名称区分独立动画。

`View::opacity(t)` 对整棵子树合成透明度。透明度为零时保留布局占位，同时从命中、焦点和无障碍树移除。`translate_y(dip)` 同步移动绘制位置、鼠标命中和无障碍边界，兄弟节点保持原位。

## 响应式页面

窗口级的变化用 `App::view_with_size(|state, size| ...)`。每次绘制都会传入当前客户区的 `Size2`，单位是 DIP。比如 [响应式示例](examples/responsive.rs) 在宽度小于 680 DIP 时把左侧导航换成顶部标签页。

容器内的变化用 `.stack_below(width)`。布局引擎先分配父级空间，扣除内边距，再比较容器的内容宽度。小于阈值时纵向排列，等于阈值时仍然横排。纵排时默认拉伸子项宽度，显式宽度和 `align_self` 仍然生效。该方法沿用原来的节点，输入框和焦点可以跨过断点保留。切换整棵视图时，请让需要保留状态的控件及其父级保持稳定的 key。

```rust
use ningora::prelude::*;

fn actions() -> View<i32> {
    row![View::button("上一步", -1), View::primary_button("下一步", 1)]
        .gap(12.0)
        .padding(16.0)
        .stack_below(280.0)
}
```

### 常用复合控件

| 构造方式 | 行为 |
|---|---|
| `View::setting_row(title, hint, control)` | 标题、说明和任意控件，内容宽度低于 360 DIP 默认堆叠，可用 `.stack_below(...)` 覆盖。缺失的无障碍名称和描述取自标题和说明。 |
| `View::switch_row(title, hint, enabled, msg)` | 整行可点击，只有一个键盘焦点和开关语义节点。 |
| `View::section(title, content)` | 标题和带内边距的卡片分组。 |
| `View::tabs(index, items)`、`View::navigation(index, items)` | 横向标签和纵向导航。传入从零开始的选中索引与 `[(标签, 消息), ...]`。方向键在同组内循环并发出对应消息。 |
| `View::select(index, expanded, toggle, items)` | 受控选择器在页面内展开，会推开下方内容。收到 `toggle` 后切换展开状态，收到选项消息后更新索引并收起。方向键移动焦点，Enter 或空格确认，Esc 请求收起。 |
| `View::progress(fraction)`、`View::spinner()` | 只读进度条接受 0 到 1 的比例值。加载指示器仅在视口内请求动画帧。可用 `.accessible_name(...)` 指明进度含义。 |
| `View::empty_state(title, hint)` | 居中显示空状态。选填说明传空字符串即可省略。 |

给容器调用 `.disabled(true)` 会同时禁用内部控件。使用 `cargo test --lib` 和 `cargo test --example responsive` 可无窗口验证控件、布局和示例的断点行为。

## 设计取向

- 单窗口应用从 `App` 开始。自定义场景可组合 `Scene` 与 `ui::Ui`，需要手工命中与绘制时可直接使用 `widgets` 和 `paint`。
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

## 声明式界面（`ningora::ui`，实验性）

把界面写成一棵每帧重建的值树，语法接近 HTML + 一小套 Flexbox；像 `id="…"` 一样用 `.key("…")` 给需要跨帧保留动画/焦点的元素稳定身份。事件是强类型 `M`，不用给每个控件手写数字 ID 和命中表。

```rust
use ningora::ui::{Size2, Ui, View};
use ningora::theme::{dark_palette, ACCENTS};

#[derive(Clone, Copy)] enum Msg { Save, Toggle, SetLevel(f32) }

struct Page { ui: Ui<Msg>, saved: bool, enabled: bool, level: f32 }

fn view(page: &Page) -> View<Msg> {
    View::column().padding(28.0).gap(14.0)
        .child(View::title("设置"))
        .child(View::row().gap(10.0)
            .child(View::primary_button("保存", Msg::Save).key("save"))
            .child(View::toggle(page.enabled, Msg::Toggle).key("enabled"))
            .child(View::text(if page.enabled { "已启用" } else { "已关闭" })))
        .child(View::slider(page.level, Msg::SetLevel).key("level").width(280.0))
        .child(View::caption(format!("亮度 {:.0}%", page.level * 100.0)))
}

fn paint(page: &mut Page, target: &ID2D1HwndRenderTarget, fonts: &Fonts, w: f32, h: f32) {
    let view = view(page);
    page.ui.paint(&view, target, fonts, dark_palette(ACCENTS[0].0), Size2::new(w, h));
}

fn accept(page: &mut Page) {
    for event in page.ui.take_events() {
        match event.message {
            Msg::Save => page.saved = true,
            Msg::Toggle => page.enabled = !page.enabled,
            Msg::SetLevel(level) => { page.level = level; page.saved = false; }
        }
    }
}
```

宿主转发 `pointer_move/pointer_leave/pointer_down/pointer_up/wheel/insert_char` 与 `key_with_modifiers(vk, shift, ctrl)`（旧场景只实现 `key` 时默认回退，`ctrl` 为 false）；按键修饰状态由 `GetKeyState(VK_SHIFT/VK_CONTROL)` 读取，**不能**从 `WM_KEYDOWN.wParam`（那是虚拟键码）取位掩码。宿主场景在帧里 `tick(Instant::now(), dt)` 并在处理后 `take_events()`，`wants_frames()` 决定是否继续出帧。焦点文本框的 IME 位置从 `text_caret()` 取；`paint_scrolled_at` 用视口高度计算自然内容高度、裁剪绘制与命中，并返回当前滚动偏移。滚动页的 Tab 顺序包含完整内容而不只当前可见行；当焦点移到折叠线以下，运行时把控件滚入视口（保留 8 DIP 边距，过高控件优先对齐顶部），Shift+Tab 与循环回绕同样适用。完整可编译版本见 [examples/declarative.rs](examples/declarative.rs)：`cargo run --example declarative`（加 `-- --light` 用浅色调色板）。

布局对照表（属性都挂在 `View` 上；默认 `column`，`.row()` 改成水平）：

| CSS / HTML | `ningora::ui::View` | 说明 |
|---|---|---|
| `display: flex; flex-direction` | `.column()` / `.row()` | 主/交叉轴方向 |
| `gap` | `.gap(12.0)` | 子项间距，DIP 像素 |
| `padding` / `margin` | `.padding(24.0)` / `.margin(8.0)` / `.padding_xy(h, v)` | 像素，后续会扩展百分比等 |
| `width` / `height` | `.width(280.0)` / `.width_percent(50.0)` / `.max_width(600.0)` | 固定 DIP 或相对父容器百分比，可设 min/max |
| `flex-grow` / `flex-shrink` / `flex-basis` | `.grow(1.0)` / `.shrink(0.0)` / `.basis(120.0)` | 分配剩余/不足空间；basis 也可百分比 |
| `align-items` / `align-self` | `.align_items(Align::Center)` / `.align_self(Align::Stretch)` | 交叉轴对齐 |
| `justify-content` | `.justify_content(Justify::SpaceBetween)` | 主轴对齐 |
| `id` | `.key("save")` | 稳定节点身份，保留焦点/动画轨道 |
| `disabled` 属性 | `.disabled(true)` | 不命中、不可聚焦、视觉禁用 |

当前覆盖：`row/column`、嵌套、固定/百分比宽高、min/max、grow/shrink/basis、padding/margin/gap、交叉/主轴对齐、按可用宽度测量文本高度；控件 `text/title/caption/mono`、`button/primary_button/danger_button`、`toggle`、`slider`、`divider`、`text_input`、`text_area`、`swatch`、`custom`。`text_input` 的值受控并在每次编辑后经 `on_change` 发出新字符串，`TextFilter::{Any, Digits, HexColor}` 可限制输入；`text_area` 使用完整 `TextEdit` 状态机（光标/选区、拖选、粘贴）；`custom(width, height, render)` 把一块矩形交给调用方绘制，`.on_click` 可让它可聚焦/点击；带子节点的 `custom(width, height, render)` 是带自绘底板的装饰容器。运行时管理悬停/按下/焦点动画、点击、开关、滑块拖动、Tab/Shift+Tab、Enter/Space、Esc、方向键调节滑块（Shift 步长更大），以及 Backspace/Delete/Home/End/Ctrl+A/C/V 文本编辑。

**可访问性语义（无窗口数据层）**：在声明式节点上可链式标 `.accessible_name("刷新间隔")`、`.accessible_description("30 到 1800 秒")`、`.accessible_selected(true)`；按钮默认取可见标签，文本取内容，输入默认取占位文字，显式 key 是最后回退。每次布局/重绘后 `Ui::accessibility()` 给出按视图顺序的快照 `AccessibilityNode`：`role`（Group/Text/Button/Dialog/Status/Tab/Switch/Slider/TextInput/TextArea/Swatch/Divider/Custom；Status 表示非交互的短暂状态提示，不暴露 Click/Focus，Windows 映射为 UIA StatusBar，适配时设置 AccessKit live=Polite；Tab 供宿主自绘导航项表达可选中标签，带 `selected` 时映射为 UIA TabItem/SelectionItem；Dialog 供宿主自绘模态容器表达模态角色，适配时设置 AccessKit 的 modal 标志、不暴露 Click/Focus，宿主负责只发布弹窗子树并给其真实按钮建节点。Windows 自带 UIA 实际把该角色呈现为 `ControlType.Window`，应通过标准 `WindowPattern.Current.IsModal` 验证模态）、`name`、`description`、`value`、`numeric_value`（滑块 0..1）、`checked`、`selected`、`enabled`、`focused`、`bounds`（窗口 DIP）、`visible`、`parent` 和稳定 `key`/`id`；`accessibility_node(key)` 按键查询。屏幕外的键盘可达节点保留在树里且 `visible=false`，获得焦点滚动到视口后恢复可见。`Ui::prepare_scrolled(view, viewport, meter)` 是不建渲染目标的布局/命中/语义刷新入口，适合无窗口测试。带子节点的 `custom` 是装饰容器，会参与子节点布局、命中、绘制和语义树；没有子节点的 `custom(width, height, render)` 仍是固定尺寸自绘叶子。

**Windows UI Automation 接入**：`frame::run_scene` 在 Windows 上为产品窗口挂接 AccessKit `Adapter`，响应 `WM_GETOBJECT`，在每次绘制发布语义树并在焦点切换时更新窗口焦点状态。AccessKit 的激活结果**在释放应用状态 `RefCell` 借用后**才转换为 `LRESULT`；树更新产生的队列事件也在 `EndDraw` 与借用释放后才 `raise()`。两者都可能同步重入 `WM_GETOBJECT`/绘制，不能在持锁期间调用，否则实窗会触发 `RefCell already borrowed`。系统通过此树可读取角色、名称、说明、值、范围、开关/选中/禁用/焦点状态与窗口物理像素边界。按钮暴露 Click/Focus；开关暴露 Click/Focus（Click 仍走原回调，不会在库内改业务状态）；滑块暴露 Focus、SetValue 与 Increment/Decrement，范围 0..1、步长 0.05，增减复用键盘同一回调与范围钳制；单行和多行输入暴露 Focus 与 SetValue。SetValue 与鼠标/键盘共用同一 `on_change` 回调：单行先检查过滤规则，不合法的整串值返回拒绝，空串及合法替换均发出完整新值；多行重置选区与滚动并把插入点放到末尾，受控场景须采纳完整消息后重建视图才会发布新值。Focus 走同一 `Tab` 焦点顺序并滚动到可见区域。界面线程之外到达的请求经窗口消息投递到界面线程，不在适配器线程修改状态。**覆盖边界**：库自动覆盖声明式页面内容区；非声明式区域须由宿主自行构造 `AccessibilityNode`（包括稳定的 `NodeId`、DIP bounds、`selected`）并返回合并后的快照。`AccessibilityRole::Tab`、`Dialog` 与 UIA 映射支持宿主自绘导航和模态容器；BatteryTray 已由宿主把导航栏和两种模态弹窗纳入语义树，并完成外部 UIA 的 TabItem SelectionItem/Focus、WindowPattern IsModal、模态按钮 Focus/Invoke 及取消后页面恢复验收。库不自动接管旧式 `widgets::dialog` 的宿主输入循环：模态时必须只发布 Dialog 子树、把真实按钮的 Focus/Click 接到宿主动作并拦截背景输入。系统标题栏、文本选区、滚动 pattern、富文本 UIA pattern 与忙碌/更广泛的主动通知尚未完整接入。Status 提供 polite live 基础语义；BatteryTray 宿主已把常规 toast 按真实可见性接入并实窗验证 `LiveRegionChanged`，库不会自动把旧式自绘 toast 或忙碌状态塞入树，也尚未自动覆盖所有命名/文案变化通知。实窗事件需 UI 客户端在新增/更新的 live 节点之前已激活提供器；首次激活只发布已有子树。该测试环境的 `.NET` 客户端读取 `LiveSetting` 返回 Unsupported Property，实窗已确认 StatusBar 角色、替换提示前后两次实时事件的缓存名称及输入框 ValueProperty 事件，未观测到独立的 NameProperty 回调，polite 元数据由单元测试确认。**已完成的实窗验收范围**：用 Windows 自带 `UIAutomationClient` 对 `examples/declarative` 的真实顶层窗口查询并操作——系统读到 9 个语义节点（文本、按钮、开关、Edit、Slider）；Invoke 保存后界面文本从“尚未保存”变为“已保存”；Toggle 后开关 On 且文本变为“已启用”；RangeValue.SetValue(0.6) 后滑块为 60%；Focus 后唯一焦点正确转移；ValuePattern.SetValue("AB") 更新受控状态；实际发送 Ctrl+V 把剪贴板文本插入备注并通过 UIA 读回，随后真实 Tab 从备注移到亮度、Shift+Tab 再移回备注。全程进程存活且无 RefCell panic。**尚待人工验收**：NVDA/Narrator 等真实读屏器的人工听读、真实桌面启用高对比度后的截图/听读、真实跨显示器 DPI 与多种缩放的目视验收，以及更严格的 10ms 呈现目标。外部 Windows UIA 已覆盖示例和 BatteryTray 三页、宿主导航及模态弹窗；合成 DPI 消息只验证宿主缩放与状态保持，不能外推为物理屏幕切换或人工听读已通过。

**边界**：没有 CSS 选择器、级联、Grid、绝对定位、嵌套滚动容器或自动换行布局；滚动是 `paint_scrolled_at` 的整页滚动，自定义叶子须给定宽高并自行绘制。单行输入支持插入/删除、光标定位、Home/End、Ctrl+V 与过滤，但不建立选区（Ctrl+A/C 被消费但不选中文本；Ctrl+X 未接入）；多行输入不提供密码掩码或富文本。`ui` 是可与旧 API 并存的实验层：BatteryTray 面板三页已迁移，`ningora-gallery` 仍保留底层控件样本。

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
- **高对比度**：`ningora::theme::system_contrast()` 用 `SPI_GETHIGHCONTRAST` 检测 Windows 高对比度，并从当前用户 `Control Panel\Colors` 读取 Window、WindowText、Highlight、HighlightText；`Theme::new` 自动读取，`Theme::set_system_contrast(Option<Palette>)` 供宿主刷新。`frame::run_scene` 启动与 `WM_SETTINGCHANGE` 时通知 `Scene::set_system_contrast`，BatteryTray 面板与 gallery 已接线。高对比度期间 `Theme::palette` 直接返回系统配色、不混合动画轨道：表面统一用 Window/WindowText，选中与主操作用 Highlight/HighlightText，告警/充电/电量文字改用前景墨色而不靠色相区分，边框用前景色。自绘调用方必须使用传入的 `palette` 而不是写死品牌色。当前只取上述四组系统颜色；悬停/卡片表面颜色可能与默认态相同，状态仍由边框、焦点环与文本表达。尚未在启用高对比度的真实桌面做截图/读屏验收。

## 绘制原语（paint.rs）

`fill / stroke / ellipse / line / text`、`draw_area / area_height / area_caret / area_hit`（多行排版）、`clip_push / clip_pop`、`shadow / focus_ring / bar_shadow`、`glyph`、`image`（位图缓存）与 `text_prefix_width / text_hit_index`（字宽测量）。笔刷与位图按参数缓存，容量满淘汰一半。

## 接到你自己的项目

```toml
[dependencies]
ningora = { git = "https://github.com/NingJuXOX/ningora", tag = "v0.3.0" }
```

以上旧版 tag 适用于已有接口。使用本文的 `App` 示例时请先按「快速开始」接入本地开发版，发布后再切换到包含该接口的 tag。

自定义场景可实现 `Scene` 并交给 `run_scene`。下列片段只列出部分回调，完整实现见 [声明式场景](examples/declarative.rs)。

```rust
use ningora::frame::{run_scene, Scene};

impl Scene for MyApp {
    fn frame(&mut self, dt: f32) -> bool { true }        // 推进动画/读输入/画；true 要下一帧
    fn wants_frames(&self) -> bool { false }             // 全静态时 false 停帧省电
    fn on_presented(&mut self, at: Instant) -> bool { false }
    fn attach(&mut self, hwnd: isize) { /* 建 D2D 目标、绑输入 */ }
}
```

宿主按系统报告的刷新率安排动画帧，范围为 30–144 Hz。高刷屏上使用实际经过时间推进动画，输入事件不会重置既有定时器的截止时间。静止时 `wants_frames()` 返回 false，后台任务可调用 `frame::wake(hwnd)` 唤醒窗口。宿主按 DIP 处理缩放，并把键盘事件及修饰键交给场景。

## 展示页与门禁

- `cargo test --lib app::` 运行应用入口的无窗口测试。`cargo build --examples` 只编译示例。
- `cargo run --example counter` 和 `cargo run --example settings` 分别打开计数器和设置页窗口。
- `cargo run --bin ningora-gallery`：主题/主题色、DPI 芯片、组件五态并排与可点实物、对话框/浮层演示（`gallery` 与产品面板共用 `frame::run_scene` 宿主）。
- `cargo run --example declarative`：最小声明式设置页；接入 `Scene::accessibility/accessibility_action/key_with_modifiers/insert_char`，含可编辑备注、开关与滑块，可作为真实 UIA/键盘客户端的手工探针。
- 提交前跑齐 `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`；改动推 main 后打 tag，下游以 tag 依赖，先推库再推下游。
