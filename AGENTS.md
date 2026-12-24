# ningora 维护导航

纯 UI 组件库（Direct2D/DirectWrite 即时模式），**不依赖 BatteryTray**，也不要把业务数据/状态塞进来；需要业务值时由调用方通过参数/回调/场景状态传入。工作区 `../AGENTS.md` 的版本、推送、tag 规则优先。

## 窗口入口与共享宿主

- **高级应用入口** → `src/app/mod.rs` 的 `App::new(...).view(...).update(...).run()`。内部 `src/app/scene.rs` 把输入、IME、主题、动画、滚动和无障碍接到 `Ui`，仍使用共享宿主。常用导入见 `src/prelude.rs`，布局宏与助手见 `src/ui/view.rs`。无窗口测试用 `cargo test --lib app::`，示例见 `examples/{counter,settings}.rs`。
- **产品窗口** → `src/frame.rs`：`Scene` trait 与 `run_scene`，BatteryTray 面板走这里。
- **展示页** → `src/bin/ningora-gallery/{main,gallery}.rs`：**bin 自己的模块，不编入 `ningora` 库**。基于声明式 `App` + `View` + `prelude::*` 重写，覆盖基础控件、输入与表单、布局与虚拟列表、浮层与动效、多窗口与系统能力五个页面（按 feature 自动裁剪），带无窗口 `TestApp` 单元测试。
- 产品面板与展示页共用唯一宿主 `src/frame.rs` 的 DPI/建窗/消息循环/帧节拍；改窗口生命周期、DPI 或输入泵只需改这一处。展示页的 DPI 预览通过 `Scene::preferred_dpi` 请求；旧 `host.rs` 与 `--bench` 已删除，后续性能探针应使用 `BatteryTray --anim-probe` 或新的无窗口计时。

## 按改动类型定位

| 要改什么 | 先看文件 | 入口符号 / 说明 |
| --- | --- | --- |
| 调试工具、无窗口测试与教程 | `src/debug.rs`、`src/app/scene/testing.rs` | `App::debug`、`App::test`、`TestApp::snapshot`。公开接口用 `cargo test --test headless` 验证，完整清单用 `cargo test --example checklist`。`docs/tutorial.md` 编入库文档，`cargo test --doc` 运行无窗口片段，涉及开窗的代码须标 `no_run`。 |
| 应用命令、异步、弹窗和自定义动画 | `src/app/{context,tasks,overlay,motion,scene}.rs` | `update_with` 的 `Context` 收集命令（含 `set_tokens`/`set_preview_dpi`/`set_backdrop`/`sender`），窗口操作由 `Scene::flush` 调用 `frame::window_commands`。`AppSender` 与任务通过通道和 `frame::wake` 返回消息（支持子窗口向主窗口回传）。Modal 独占输入和语义树，Toast 由空闲计时器退场。`view_with` 的 `ViewContext::animate` 用命名轨道，并提供只读 `theme_mode`/`accent`/`is_dark`/`dpi`。示例见 `examples/effects.rs`，无窗口测试见 `src/app/scene/tests/effects.rs`。 |
| 声明式复合控件与响应式布局 | `src/ui/view/composites.rs`、`src/ui/layout.rs` | `View::setting_row/switch_row/section/tabs/navigation/select/dropdown/radio_group/progress/spinner/empty_state`、`View::checkbox/checkbox_mark/radio/badge/color_choice/vertical_divider/image/popover/with_modal/scope`、通用 `.on_click`/`.tooltip`/`.tint`/`.text_align`、`ImageFit::{Contain,Cover,Fill}`；布局容器 `View::wrap_row/grid/auto_grid/scroll_area`（`virtual_list`/`virtual_list_from` 在默认 `virtual-list` feature 下）、`Style::wrap/row_gap/grid`（`GridColumns`）；容器断点 `View::stack_below`、`LayoutElement::direction_at`，窗口尺寸与主题/DPI 查询 `ViewContext::{size,theme_mode,accent,is_dark,dpi}`。键盘见 `src/ui/runtime/choices.rs`，运行态按职责拆在 `src/ui/runtime/{mod,collect,draw,input,text,a11y,choices,reorder,tests}.rs`，语义与 UIA 见 `a11y.rs`、`uia.rs`。 |
| 某个控件的外观/尺寸/状态样式 | `src/widgets/` | 对外仍是 `widgets::` 一个名字空间（mod.rs `pub use`）。`controls`：`frame`、`button`、`action_button`、`color_choice`、`icon_button`、`switch`/`switch_label`、`checkbox`、`radio`、`slider` 系、`toggle`/`setting_switch_row`（`icon_row` 在 `device-widgets` feature 下）；`layout`：`Flex`、`divider`、`nav_slot`/`navigation`、`stepper`、`plate`、`dialog`/`Dialog`、`popover`/`toast_bubble`/`tooltip_bubble`；`media`：`badge`、`card`（`battery_*`、`device_icon`、`device_card`/`DeviceSample`、`status_badge`、`connection_status` 在 `device-widgets` feature 下）；`text`：`text_field`/`text_area`、`caret_*`、`section_title`/`caption`/`body_*`/`muted`/`setting_row`。`Paint`、命中入口 `hit`（`pub(crate)`）、`Scroll` 与单元测试在 `widgets/mod.rs`。 |
| 动态电量卡片（可选） | `src/widgets/power.rs`、`src/paint/fx.rs` | 默认关闭，需开启 `device-widgets` feature（BatteryTray 开启）。`PowerCard` 接收外部状态和图片绘制回调，`GaugeMotion` 由宿主按帧推进，`GaugeStyle` 选择星轨、潮汐或脉冲。渐变和描边资源在 `paint::drop_brushes` 中释放。 |
| 控件状态如何由交互驱动 | `src/interact.rs` | `Visual`（hover/press/focus/disabled）、`Hot`/`HotKind` 命中记录、`hit_at`、`visual_of`/`sync_visual`；`Role`、`Glyph`、`StatusKind`、`LinkState`、`CheckMark` 等组件枚举。静态样本传强制 `Visual` 且不传 id；活控件传 id 并写入 `paint.hits`，由宿主场景查 `hit_at`。控件自己不拥有计时器。 |
| 颜色、圆角、字体等设计令牌 | `src/theme.rs` | `Theme`/`ThemeMode`/`ThemeTokens`/`Palette`/`ACCENTS`、`CARD_RADIUS`/`CONTROL_RADIUS`/`PILL_RADIUS`、`dark_palette`/`light_palette`/`blend`、`level_color`、`system_light`。`App::tokens` 支持自定义字体族、字号阶梯和深浅色板（高对比度仍优先）。 |
| 悬停/按下/主题切换等动画时序 | `src/anim.rs` | `AnimationManager`、`TrackId`、`Motion`、`Indicator`、渠道常量 `CH_HOVER`/`CH_PRESS`/`CH_FOCUS`/`CH_VALUE`/`CH_REVEAL`/`CH_LIGHT`/`CH_ACCENT_*`，时长令牌 `HOVER`/`PRESS`/`FOCUS`/`REVEAL`/`TIP_ARM`/`THEME`/`KNOB`/`RAIL`。组件无私有计时器。 |
| D2D 原语、文字排版、图片/笔刷缓存 | `src/paint.rs` | `Fonts`；`fill`/`stroke`/`ellipse`/`line`/`text`；文字测量/命中 `text_prefix_width`/`text_hit_index`、多行 `draw_area`/`area_*`；`image`/`image_size`、`drop_brushes`；裁剪 `clip_*`、`fade_mask`、`bar_shadow`/`shadow`、`focus_ring`。含性能计量埋点 `meter_*`。 |
| 多行输入框编辑行为 | `src/text_edit.rs`、`src/clipboard.rs`、`src/paint.rs` | `TextEdit` 光标/选区/滚动与键盘、鼠标拖选、粘贴等状态机；对应绘制见该文件与 `paint::draw_area`/`area_*`；剪贴板 `CF_UNICODETEXT` 封装在 `clipboard.rs`。BatteryTray 设置页的文本/协议输入通过 `ningora::text_edit::TextEdit` 接线。 |
| 内置设备剪影/字形 | `src/glyph.rs`、`src/tray_icon.rs` | `glyph.rs`：`Coverage`、`draw_shape`、`device_glyph_rgba`、`glyph_alpha`，托盘图标（BatteryTray `icon.rs`）与面板卡片共用同一套轮廓。`tray_icon.rs`：`draw`/`drop_bitmaps`，只是给 `widgets::device_icon` 缓存的 D2D alpha 位图，**不是** Windows 通知区图标实现。 |
| 展示页内容/状态/自测页 | `src/bin/ningora-gallery/gallery.rs` | 声明式 `App` 组件展示页：顶栏主题/主题色切换、宽窄响应式导航/标签页、5 个分类页与 `TestApp` 无窗口测试；bin 内部模块，不编入库。 |
| 展示页启动入口 | `src/bin/ningora-gallery/main.rs` | 调用 `gallery::run()`，仅在出错时弹出 Win32 `MessageBoxW`。 |
| 产品窗口：场景协议、多窗口宿主、DPI/输入、帧节拍 | `src/frame.rs` | `Scene`（含默认实现的 `mouse_down`/`mouse_up`/`double_click`/`wheel_horizontal`/`key_input`/`theme_tokens`/`backdrop` 以及 `file-drop` 下的 `accepts_file_drop`/`files_dropped`）、`run_scene` 与 `open_scene`；支持同线程多窗口共享消息泵、Direct2D/DirectWrite 工厂与 `FramePacer`。可选 `backdrop` feature 启用 Win11 Mica/Acrylic（支持 `Context::set_backdrop` 动态切换），可选 `file-drop` feature 启用 `WM_DROPFILES` 文件拖放，可选 `file-dialog` feature（`src/file_dialog.rs`）封装 COM 文件/文件夹对话框并接入 `Context::{open_file,save_file,pick_folder}`。 |
| 几何、颜色插值、弹出层定位 | `src/geom.rs` | `Rect`、`smoothstep`、`mix`、`luma`/`ink_on`、`place_popup`、DIP/像素换算 `physical`/`to_dip`。 |
| 帧卡顿诊断 | `src/hitch.rs` | 呈现帧停顿检测器（`Presented`、`report`、`failed`、`segment_name` 等），由 BatteryTray 的 `--anim-probe` 探针通过 `ningora::hitch` 使用；不打开窗口、不承载控件逻辑。 |

## 改前提醒

- **影响面**：`widgets.rs`/`theme.rs`/`paint.rs` 的改动会同时影响 BatteryTray 面板和 `ningora-gallery`；先看 `src/bin/ningora-gallery/gallery.rs` 里对应的五态样本，再回 BatteryTray 验证面板。
- **不要在库里 import BatteryTray**；新数据需求走参数/回调/场景状态（`Scene` 实现由下游持有业务状态）。
- **单线程/线程局部假设**：渲染、命中、动画在同一窗口线程；缓存多为 `thread_local`/`RefCell`（如 `paint.rs` 的笔刷/布局缓存、`tray_icon.rs` 的位图缓存）。新增缓存记得在目标重建时清理（`paint::drop_brushes` 等）。
- **Lint 红线**：`Cargo.toml` 拒绝 `unwrap`/`expect`/`panic`，`unsafe` 必须有安全说明；`cargo clippy --all-targets -- -D warnings`。
- **测试**：widgets 的单元测试集中在 `src/widgets/mod.rs` 底部（跨模块符号都走 re-export，测试放这里最省导入）；其余多数在各自文件底部 `#[cfg(test)] mod tests`。跑 `cargo test`，提交前 `cargo fmt --check` / clippy / 测试。
- **widgets 模块纪律**：子模块间复用用 `use super::...`（`Paint`、`controls::{frame, press_mix}` 等）；新增跨模块私有助手改 `pub(crate)`，不要放开成 `pub`；每模块只导入自己用到的令牌/原语，clippy 红线会抓多余导入。
- **改库后下游联动**：BatteryTray 以 git tag 依赖 ningora；本地联调可临时 `path = "../ningora"`，发布顺序与升版规则看 `../AGENTS.md`。
