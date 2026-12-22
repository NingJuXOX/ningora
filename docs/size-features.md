# Windows EXE 功能拆分实测

## 如何选

默认同时启用 `text-area` 和 `dialog`。已有项目使用默认配置即可保留全部功能。如果使用了 `default-features = false`，请显式加回需要的功能。Cargo 会合并依赖图中对同一版本的功能请求，可用 `cargo tree --locked --offline -e features -i ningora` 检查。

| 应用需要 | 依赖选项 | 例子 |
| --- | --- | --- |
| 多行编辑和确认弹窗 | 默认 | Effects |
| 只需要确认弹窗 | `default-features = false, features = ["dialog"]` | Checklist |
| 只需要多行编辑 | `default-features = false, features = ["text-area"]` | 使用自绘弹窗的编辑器 |
| 都不用 | `default-features = false` | Empty、Counter、Settings |

`text-area` 控制声明式 `View::text_area` 及其状态、交互和绘制路径。`dialog` 控制 `Dialog` 构造和 `Context::dialog`，同时让编译器在关闭时消除弹窗事件和绘制分支。调用缺失的功能会编译报错。底层 `text_edit`、`widgets` 仍可独立使用。单行编辑、输入法、Windows UIA、动画和 Toast 都保留。未测试移除单行输入，不能把表中数字外推到所有文本功能。

## 实际字节数

本次沿用[上一轮环境](release-size.md)。Ningora 基于 `83cb10737d4f818d3a55039f0c8709e000f0faf7` 和上轮新增的 Empty、compact 配置。BatteryTray 基于 `2ba2d823a4563e74afe183dc0515741fe5d9e15b`，使用本地路径依赖。rustc 1.99.1 (58cf8f9c3)，Cargo 1.99.1，主机目标 `x86_64-pc-windows-gnu`。Ningora 示例用 compact，BatteryTray 用其原有 Release。两者都是 z、fat LTO、1 个代码生成单元、剥离符号，保留 unwind。锁文件未变。

“原版”是拆分前重新编译的基线。“默认”及其右侧各列来自同一份拆分后源码，仅改变功能组合。横线表示示例使用了该功能，未禁用。表中均为 EXE 文件长度。

| 程序 | 原版 | 默认 | 关多行编辑 | 关弹窗 | 两项都关 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Empty | 647,680 | 647,680 | 629,760 | 620,032 | 604,672 |
| Counter | 647,680 | 647,168 | 629,760 | 621,568 | 606,208 |
| Settings | 662,016 | 662,016 | 643,584 | 626,688 | 612,352 |
| Checklist | 671,744 | 671,744 | 653,824 | — | — |
| Effects | 684,544 | 684,032 | — | — | — |
| BatteryTray 原工作区 | 2,739,200 | 2,738,688 | — | — | — |
| BatteryTray 隔离副本 | — | 2,739,200 | — | 2,740,224 | — |

- 对比拆分前，Empty、Counter、Settings 关闭两项各省 43,008（6.640%）、41,472（6.403%）、49,664（7.502%）字节。Checklist 只关闭多行编辑，省 17,920 字节（2.668%）。
- 单看同源码开关，Counter 关闭多行编辑省 17,408 字节（2.690%），关闭弹窗省 25,600 字节（3.956%），同时关闭省 40,960 字节（6.329%）。链接优化和 PE 对齐使分项收益无法直接相加。默认构建中 512 字节的变化不计作开关收益。
- 第一轮只使弹窗命令无法构造，Counter 从 647,168 到 647,168，Empty 从 647,680 到 647,168。加入内部事件分发判断后才有稳定收益。最终 Empty 与 Counter 四组结果在两个独立构建目录逐项复现。
- BatteryTray 通过自定义 Scene 和底层组件绘制弹窗，协议编辑器使用多行输入。只在隔离副本切换依赖，关闭 Ningora 确认弹窗后反而增加 1,024 字节（0.037%）。原工作区默认构建比原版小 512 字节（0.019%）。两个路径的默认构建 `.text` 均为 2,156,032 字节，`.rdata` 分别为 306,688 和 307,200 字节。跨路径的 512 字节差异不计入功能开关收益。保留原依赖配置。
- 按 PE 资源类型、名称和语言逐项比对内容哈希。示例的资源目录为 688 字节，BatteryTray 为 26,664 字节，7 张图标、图标组、版本 1.0.0 和清单均一致。

## 复现

在 Ningora 根目录用 PowerShell 运行。每次记录自己的产物，避免后一次构建覆盖前一次。原版需要上轮工作区和同一份 compact 配置。已有锁文件和离线依赖缓存是下列命令的前提。

```powershell
$common = @('build','--release','--locked','--offline','--config','tools/compact.toml',
            '--example','empty','--example','counter','--example','settings')
cargo @common --target-dir target/full --example checklist --example effects
cargo @common --target-dir target/no-area --no-default-features --features dialog --example checklist
cargo @common --target-dir target/no-dialog --no-default-features --features text-area
cargo @common --target-dir target/neither --no-default-features
'full','no-area','no-dialog','neither' | ForEach-Object {
    Get-ChildItem "target/$_/release/examples/*.exe" | Select-Object FullName,Length
}
```

在 BatteryTray 隔离副本中只改依赖行，原版与默认使用 `ningora = { path = "../ningora" }`，关闭弹窗组使用下列配置。对 BatteryTray 本身传 `--no-default-features` 不能替代依赖设置。

```toml
ningora = { path = "../ningora", default-features = false, features = ["text-area"] }
```

```powershell
cargo build --release --offline --locked --bin battery-tray -v
cargo test --release --offline --locked --lib -- platform::gui::shell:: platform::gui::studio:: platform::gui::task:: --skip live_uia
```

## 无窗口回归

在 Ningora 目录运行以下三条命令。分别用默认、`--no-default-features`、`--no-default-features --features text-area`、`--no-default-features --features dialog`，功能参数放在 Clippy 的 `--` 之前。

```powershell
cargo test --release --locked --offline --config tools/compact.toml --lib --examples --test headless
cargo test --release --locked --offline --config tools/compact.toml --doc
cargo clippy --release --locked --offline --config tools/compact.toml --all-targets -- -D warnings
```

| 功能 | 库 | 外部接口 | 示例 | 无窗口小计 | 文档检查 | 合计 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 默认 | 112 | 9 | 4 | 125 | 6 | 131 |
| 两项都关 | 105 | 7 | 1 | 113 | 6 | 119 |
| 只留多行编辑 | 110 | 8 | 1 | 119 | 6 | 125 |
| 只留弹窗 | 107 | 8 | 3 | 118 | 6 | 124 |

第 2 阶段默认配置的 130 项包括 124 项无窗口测试和 6 项文档检查。逐项核对后，原用例全部保留。第 3 阶段新增 Effects 的 `ime_and_modal_restore_the_editor`，同口径合计 131 项。文档检查中包含一个只编译的示例。

四组各通过 6 项文档检查和 Clippy。涉及关闭功能的测试按条件编译，未启用弹窗时教程跳过弹窗交互。Effects 新增无窗口用例覆盖 IME、取消、确认、恢复编辑焦点与 Toast。Checklist 保留清单增删、取消、筛选和响应式测试。BatteryTray 默认和只留多行编辑两组各通过 56 项。未启动 GUI 或验证真实设备、输入法候选窗及实时 UIA。

## 布局函数的重复生成

Counter 默认构建中，主页面与弹窗各生成了一份 `layout_children`。[第 4 阶段 A/B](size-layout.md) 验证了共享这部分计算的实际收益。默认版节省 4,096 字节，精简版没有变化，保留原布局实现。
