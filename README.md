# Ningora

Windows 上的 Fluent UI 组件库，直接画在 Direct2D/DirectWrite 上，即时模式：没有控件树、没有保留状态，一个场景闭包每帧从设计令牌和动画值里画出来。Rust，仅依赖 `windows` crate。

## 运行展示页

    cargo run --bin ningora-gallery

## 怎么测

- 顶栏切换跟随系统 / 浅色 / 深色，主题色六枚，观察交叉淡化。
- 每个基础组件有默认、悬停、按下、禁用、焦点五列，旁边是可点的实物。
- DPI 芯片：跟随、100%、125%、150%、175%、200%。窗口按 DIP 设计尺寸放大，文字走 DirectWrite。换显示器时若选了跟随，窗口会按系统建议矩形重排。
- Tab 移动焦点，空格或回车确认，左右键调节滑块，Esc 先关对话框再关菜单。
- 页底有一条 96 DIP 的标尺，用来对缩放。

## 动画

全部由 `AnimationManager` 驱动，节拍固定：悬停 0.11s 线性，按下 0.09s，主题 0.24s 指数趋近，开关旋钮 0.11s，导航胶囊 0.14s，焦点环 0.16s smoothstep。提示的悬停延迟本身也是一条轨道，不是组件私有计时器。

## 接到你自己的项目

    [dependencies]
    ningora = { git = "https://github.com/NingJuXOX/ningora", tag = "v0.1.0" }

实现 `ningora::frame::Scene` trait，用 `ningora::frame::run_scene` 驱动窗口；托盘图标可用 `glyph` 模块的光栅形状工具。视觉令牌（`theme`）与动画（`anim`）开箱即用。

本地联调：把依赖临时换成 `path`，或用 `[patch]` 覆盖。
