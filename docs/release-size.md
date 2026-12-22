# Windows Release 体积实测（第 1、2 阶段）

本文记录功能拆分前的实验数据。当前配置、完整对照及检查命令见[发布配置与本地体积上限](size-guide.md)。

## 如何使用

在 ningora 根目录执行以下命令。配置只作用于这一次 Cargo 调用，保留原有 panic 策略和全部功能。命令只编译，不启动示例。

```powershell
cargo build --release --locked --offline --example counter --config tools/compact.toml
```

其他应用可以在自己的工作区根目录使用 `--config ../ningora/tools/compact.toml`，或将以下设置合并到根清单。Cargo 从构建入口所在的工作区读取 profile。改依赖库的 Cargo.toml 无法替下游应用选择 Release 参数。

```toml
[profile.release]
opt-level = "z"
lto = true
codegen-units = 1
strip = "symbols"
```

使用前保留一份带符号的构建用于问题定位。fat LTO 和减少代码生成单元可能增加构建等待时间。这里仅比较 EXE 文件长度，未评估帧耗时、启动速度、内存、安装包或压缩包。

## 测量条件

- 目标为 `x86_64-pc-windows-gnu`，使用本地默认主机目标。rustc 1.99.1 (58cf8f9c3)，Cargo 1.99.1 (5f94df478)，LLVM 23.1.1。
- Ningora 0.3.0 基于 `83cb10737d4f818d3a55039f0c8709e000f0faf7`。测量前只新增 [empty](../examples/empty.rs) 作为空窗口样本，使用现有 App 和空列。其 SHA-256 为 `8F9853DD9E04EE097B40713F817D85F10217D51CF5091911BFFB595992AD7678`。其余示例和库源码未改。
- BatteryTray 1.0.0 使用本地 `2ba2d823a4563e74afe183dc0515741fe5d9e15b`，通过 `path = "../ningora"` 引用同一份库。两个项目均以各自工作区原有 Release 作为基线。
- 两边各自锁定相同的 Cargo.lock，全部比较均使用默认功能，保留 AccessKit 和 Windows UI Automation。每个程序与自身基线比较，节省比例为 `(基线字节数 - 实测字节数) / 基线字节数`。负值表示文件增大。
- 使用 PE 资源目录逐项核对类型、ID、语言、长度及负载 SHA-256，跳过链接时会变化的资源地址。示例各有一份清单，无应用图标或版本资源。BatteryTray 有 7 份图标图像、1 个图标组、1 份版本信息和 1 份清单，版本为 1.0.0。

## Ningora 示例

原始清单没有自定义 Release。详细编译日志里 rustc 使用 `-C opt-level=3` 和 `-C strip=debuginfo`，没有显式指定 `-C lto` 或 `-C codegen-units`。保留默认 panic 展开。表内均为字节，前五行逐步叠加。

| 组别 | 参数变化 | empty | counter | settings | checklist |
|---|---|---:|---:|---:|---:|
| baseline | 原始 Release | 3,191,438 | 3,190,209 | 3,207,737 | 3,228,662 |
| strip | 剥离符号 | 2,122,240 | 2,118,656 | 2,131,968 | 2,140,672 |
| z | 再切换到 z | 1,853,440 | 1,854,976 | 1,865,216 | 1,871,872 |
| fat | 再启用 fat LTO | 658,432 | 658,944 | 675,328 | 686,080 |
| compact | 再设单代码生成单元 | 647,680 | 647,680 | 662,016 | 671,744 |
| s | 仅把 compact 的 z 换成 s | 725,504 | 722,432 | 742,912 | 754,688 |
| abort | 仅把 compact 的 panic 换成 abort | 599,552 | 599,040 | 610,816 | 620,032 |

compact 相对各自基线节省 **79.71%、79.70%、79.36%、79.19%**。以 counter 为例，按上述顺序四步各减 1,071,553、263,680、1,196,032 和 11,264 字节。边际收益随组合和顺序变化。默认版与 strip 版的 `.text` 虚拟长度均为 1,689,808 字节，第一步主要移除了符号信息。

## BatteryTray 的对照实验

原始清单已经设置 `opt-level="z"`、`lto=true`、`codegen-units=1`、`strip=true`。实际主程序编译命令含 `-C opt-level=z -C lto -C codegen-units=1 -C strip=symbols`。未覆盖默认的 `panic="unwind"`。每行独立对比这组参数。

| 组别 | 唯一变化 | EXE 字节 | 相对基线节省 |
|---|---|---:|---:|
| baseline | 无 | 2,739,200 | 0.00% |
| compact | 显式指定等价参数，Cargo 复用基线 | 2,739,200 | 0.00% |
| config-file | 独立空缓存，加载 compact.toml | 2,739,200 | 0.00% |
| s | opt-level 改为 s | 3,232,768 | −18.02% |
| thin | LTO 改为 thin | 3,041,280 | −11.03% |
| units16 | 代码生成单元改为 16 | 2,836,480 | −3.55% |
| nostrip | strip 改为 none | 6,015,242 | −119.60% |
| abort | panic 改为 abort | 2,446,848 | 10.67% |

独立构建和基线的 PE 原始哈希不同。在内存中把 COFF 时间戳和 PE 校验和置零后，两份文件的 SHA-256 均为 `A52D3493286B5C04CDBEB2C900A0CA0F3BAF3FC2FAD6F5EEDEADD93EBBD5D90B`。所有 BatteryTray 版本的 10 个资源负载一致。**保留现有异常处理行为时，本轮对 BatteryTray 的实际收益为 0 字节。**

`nostrip` 版本的文本符号中，业务代码和图形处理相关的名称分别匹配约 641,194 和 564,965 字节，未匹配到独立的检查器或 TestApp 符号。BatteryTray 使用 Scene。仅拆分 App 测试功能对它的收益缺少证据。

## 如何解读 panic 与模块占用

`abort` 只用于估算空间上限。它会在 panic 时终止整个进程，无法通过 `catch_unwind` 恢复，栈上的析构清理也不再可靠。BatteryTray 的 `src/platform/gui/studio.rs` 会把后台 panic 转成读取错误，`src/platform/gui/task.rs` 用忙碌标志守卫和通知恢复交互。这两条路径都要保留展开策略。Ningora 的应用后台线程 panic 也会由线程退出变成进程退出。这里实际编译并量取了 abort 文件，核对了编译器 cfg 和源码，未做崩溃注入。常规 Rust 测试使用展开策略，不能证明 abort 行为等价。

对 counter 另用 compact 参数保留符号，使用 `nm -S --size-sort --demangle=rust` 汇总文本符号。该诊断版的 `.text` 虚拟长度为 520,080 字节，发布用的 compact 为 520,208 字节。两者存在少量代码布局差异。诊断版中，含 AccessKit 或 UIA 名称的符号约 124,691 字节，含弹层类型的符号约 13,832 字节，匹配检查器的符号 318 字节，未发现单独的 TestApp 符号。泛型和内联会改变归属，以上只是定位线索。

后续保留了[两个可选功能](size-features.md)，撤回了[共享布局实验](size-layout.md)。原始 panic 实验只作历史记录，当前测量脚本不再生成该配置。

## 历史参数对照

在 Windows 的 PowerShell 7.3 或更新版本中，从 ningora 根目录运行。需要同级 BatteryTray 和已缓存的依赖，使用干净的输出路径。不要设置覆盖 profile、target 或 Rust 编译选项的环境变量。脚本只编译和读取 PE 结构。

```powershell
$out = Join-Path $PWD 'target/size-report'
$cache = Join-Path $PWD 'target/size-cache'
./tools/measure-size.ps1 -Project ningora -Cases baseline,strip,z,fat,compact,s,thin,units16 -OutputDirectory $out -CacheDirectory $cache
./tools/measure-size.ps1 -Project BatteryTray -Cases baseline,compact,s,thin,units16,nostrip -OutputDirectory $out -CacheDirectory $cache
./tools/measure-size.ps1 -Project ningora -Cases symbols -OutputDirectory $out -CacheDirectory $cache
./tools/compare-size.ps1 -OutputDirectory $out
```

每个项目目录包含提交、工具链、依赖树、原始清单及锁文件哈希。每组目录保存 `command.txt`、`build.log`、EXE 和资源清单。汇总见 `results.csv`。脚本中的 `--target-dir` 仅隔离构建缓存。若同工作区其他代码、资源或工具链变化，请重跑全组。不要直接与这里的绝对字节数比较。

额外的 config-file 复核在 BatteryTray 根目录通过独立缓存完成，无需修改清单。

```powershell
cargo build --release --offline --locked -v --bin battery-tray --config ../ningora/tools/compact.toml --target-dir target/size-verify
```

### 无窗口回归

在 ningora 目录分别按原始 Release 和指定配置运行。两组各通过 112 个库测试、9 个公开接口测试、3 个示例测试和 6 个文档测试（其中一个仅编译）。

```powershell
cargo test --release --locked --offline --lib --examples --test headless
cargo test --release --locked --offline --doc
cargo test --release --locked --offline --config tools/compact.toml --lib --examples --test headless
cargo test --release --locked --offline --config tools/compact.toml --doc
```

在 BatteryTray 目录用现有 Release 和显式加载配置各跑一轮面板、会话和后台任务测试，每轮 56 项通过。两次的有效参数相同。未运行实窗 UIA 用例、真实设备测试或安装程序，未更换桌面文件。

```powershell
cargo test --release --locked --offline --lib -- platform::gui::shell:: platform::gui::studio:: platform::gui::task:: --skip live_uia
cargo test --release --locked --offline --lib --config ../ningora/tools/compact.toml -- platform::gui::shell:: platform::gui::studio:: platform::gui::task:: --skip live_uia
```
