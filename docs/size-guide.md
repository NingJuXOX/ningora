# Windows 应用体积与发布配置

## 三种构建方式

普通 Release 保留使用方的工作区设置。compact 是一次性选择的配置，使用 `opt-level="z"`、fat LTO、一个代码生成单元和符号剥离。两者都保留默认功能。精简版在 compact 基础上显式选择应用需要的功能。三个组合均保留 Windows UIA、单行输入、IME、动画、Toast 和 panic 展开。

在 Ningora 根目录用 PowerShell 执行。下面的命令只编译，不打开窗口。离线复现需要已缓存的锁定依赖。

```powershell
cargo build --release --locked --offline --example counter --target-dir target/ordinary
cargo build --release --locked --offline --example counter --target-dir target/compact --config tools/compact.toml
cargo build --release --locked --offline --example counter --target-dir target/lean --config tools/compact.toml --no-default-features
cargo build --release --locked --offline --example checklist --target-dir target/lean --config tools/compact.toml --no-default-features --features dialog
```

下游工具从自己的工作区根目录运行 `cargo build --release --locked --config ../ningora/tools/compact.toml`。也可以复制 [compact.toml](../tools/compact.toml) 到工具仓库并传入对应路径。依赖库自身的 profile 无法替应用选择 Release 设置。保留带符号的诊断构建，方便排查问题。

### 已写过 default-features = false 的项目

升级前核对使用的 API。要保持全部旧功能，可移除 `default-features = false`，或在原有依赖声明上显式加回 `features = ["text-area", "dialog"]`。保留原先的 git、tag 或 path 来源。以下本地依赖写法适用于只用确认弹窗的应用。

```toml
[dependencies]
ningora = { path = "../ningora", default-features = false, features = ["dialog"] }
```

- `View::text_area` 需要 `text-area`。单行 `View::text_input` 不需要。
- `Dialog::new` 和 `Context::dialog` 需要 `dialog`。底层自绘弹窗不依赖它。
- 两项都不用时保留 `default-features = false`，省略 `features`。禁用后调用对应 API 会编译失败。
- Cargo 会合并依赖图中的功能请求。用 `cargo tree --locked -e features -i ningora` 核对。给下游应用传 `--no-default-features` 只影响应用自身声明的默认功能。

## 最终独立构建

目标为本机 `x86_64-pc-windows-gnu`，rustc 1.99.1 (58cf8f9c3)，Cargo 1.99.1。Ningora 基于 `83cb10737d4f818d3a55039f0c8709e000f0faf7` 加本地改动。BatteryTray 基于 `2ba2d823a4563e74afe183dc0515741fe5d9e15b`，使用同级本地 Ningora。各项目使用各自的 Cargo.lock。文件长度单位为字节，降幅按各列与[第 1 阶段原始 Release](release-size.md)的差值除以原始值计算。

| 示例 | 原始 Release | 最终普通 Release | compact 默认 | compact 精简 |
| --- | ---: | ---: | ---: | ---: |
| Empty | 3,191,438 | 3,190,558（0.028%） | 647,680（79.706%） | 604,672（81.053%） |
| Counter | 3,190,209 | 3,189,132（0.034%） | 647,168（79.714%） | 606,208（80.998%） |
| Settings | 3,207,737 | 3,206,931（0.025%） | 662,016（79.362%） | 612,352（80.910%） |
| Checklist | 3,228,662 | 3,227,614（0.032%） | 671,744（79.194%） | 653,824（79.749%） |

前三个精简示例关闭两项，Checklist 保留确认弹窗。相对同一源码的 compact 默认版，精简版依次再省 6.640%、6.329%、7.502%、2.668%。未剥离全部符号的普通 Release 对构建路径敏感。另在固定副本目录重新编译拆分前后两版，Counter 普通 Release 从 3,190,125 到 3,189,020 字节。报告脚本每次使用本次普通 Release 作为对应配置的比较基准。

| BatteryTray | 原始 Release | 最终普通 Release | 显式 compact |
| --- | ---: | ---: | ---: |
| 原工作区 | 2,739,200 | 2,738,688（0.019%） | 2,738,688（0.019%） |
| 固定路径隔离复核 | 2,740,224 | 2,740,224（0%） | 未重复 |

BatteryTray 已采用等价参数，显式加载 compact 的额外收益为 0 字节。工作区的 512 字节变化没有在固定副本中复现。协议编辑器需要多行输入，[第 3 阶段](size-features.md)单关确认弹窗反而增加 1,024 字节。本次保留原依赖配置，没有生成缺少编辑功能的版本。

保留 compact 和两个默认启用的功能开关。[共享布局实验](size-layout.md)收益小且增加间接调用，已撤回。没有改用 panic 终止策略，保留后台任务捕获错误和清理资源的行为。

## 本地报告和体积上限

在 Windows 上通过 PowerShell 7.3 或更新版运行。使用本机 Windows GNU 工具链和已缓存依赖，避免 profile、目标与 Rust 编译选项的环境覆盖。每次用新目录。只测 Ningora 时省略 BatteryTray 命令即可。后者需要同级 BatteryTray 仓库且依赖指向本地库。

```powershell
$run = Get-Date -Format yyyyMMdd-HHmmss
$out = Join-Path $PWD "target/size-$run"
$cache = Join-Path $PWD "target/cache-$run"
./tools/measure-size.ps1 -OutputDirectory $out -CacheDirectory $cache
./tools/measure-size.ps1 -Project BatteryTray -OutputDirectory $out -CacheDirectory $cache
./tools/check-size.ps1 -OutputDirectory $out
```

`measure-size.ps1` 按项目和配置隔离缓存，保留实际命令、编译日志、工具链、清单、锁文件哈希和 EXE。`check-size.ps1` 调用 `compare-size.ps1` 重读 PE，检查入口、架构、子系统、资源及版本，写出 `results.csv` 和 `check.csv`。仅需报告或使用历史诊断参数时单独运行 `./tools/compare-size.ps1 -OutputDirectory $out`。

[本地基线](../tools/size-limits.csv)按目标、rustc、程序、编译参数和实际生效的功能区分。每项上限采用本次最终实测值加 2% 后向上取整。此余量是回归报警策略。更换编译器、平台或配置时重新测量并审查后再更新，脚本不自动抬高上限。当前未接入远端工作流。匹配成功返回 0，超限、样本不全或条件不匹配返回非零。

验证拒绝路径时复制规则。以下命令以本次完整报告为例，单独把精简 Counter 上限设为实测值减一。执行后用默认规则重跑恢复正常报告。

```powershell
$rules = Import-Csv ./tools/size-limits.csv
$row = $rules | Where-Object { $_.Program -eq 'counter' -and $_.Case -eq 'lean' }
$row.MaxBytes = [long](Get-Item "$out/ningora/lean/counter.exe").Length - 1
$rules | Export-Csv "$out/low.csv"
pwsh -NoProfile -File ./tools/check-size.ps1 -OutputDirectory $out -LimitsFile "$out/low.csv"
if ($LASTEXITCODE -eq 0) { throw 'Expected a size failure' }
./tools/check-size.ps1 -OutputDirectory $out
```

本次 14 项正常样本通过。低上限仅拒绝精简 Counter（606,208 > 606,207），目标、功能和 profile 不匹配的三份规则也均返回 1。各示例的清单与历史基线一致，BatteryTray 的 7 张图标、图标组、1.0.0 版本资源与清单共 10 项逐项哈希一致。

## 回归范围

普通和 compact 默认各通过 125 项无窗口测试及 6 项文档检查。compact 关闭两项、仅留弹窗、仅留多行编辑分别通过 119、124、125 项（含文档检查）。五组 Clippy 均通过。BatteryTray 普通 Release 通过 57 项面板、会话、后台任务和版本查询测试。

Windows 无窗口检查在测试副本调用实际 `create_draw`，创建 Direct2D 与 DirectWrite 工厂、测量中文并验证 144 DPI 点击。BatteryTray 两个最终 EXE 的 `--version`、`--help` 均检查退出码与输出。未启动示例主窗口、托盘或面板，未验证实窗 UIA、IME 候选窗、硬件与安装流程。
