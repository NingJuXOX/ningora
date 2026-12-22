# 第 4 阶段 · 共享子布局计算的 A/B

保留第 3 阶段实现。默认 Counter 和实际使用确认弹窗的 Checklist 分别减少 4 KiB 和 3.5 KiB，精简 Counter 没有减小。为了这点收益，实验需要在布局内循环通过私有 trait 访问子节点。没有测量帧耗时，无法判断间接调用的运行时成本。实验到此结束，未扩大到 BatteryTray。

## 两轮结果

数值为剥离符号后的 EXE 文件长度，单位为字节。两轮各使用一对全新的独立 target 目录，逐项结果相同。

| 样本 | A 原布局 | B 共享计算 | 减少 | 比例 |
| --- | ---: | ---: | ---: | ---: |
| Counter 默认 compact | 647,168 | 643,072 | 4,096 | 0.633% |
| Counter compact，关闭两个可选功能 | 606,208 | 606,208 | 0 | 0.000% |
| Checklist 默认 compact | 671,744 | 668,160 | 3,584 | 0.534% |

A 使用第 3 阶段拆分后的本地源码，基于 `83cb10737d4f818d3a55039f0c8709e000f0faf7` 及未提交的第 3 阶段改动。默认 Counter 的基线与[第 3 阶段“默认”列](size-features.md)一致。更早的 647,680 字节属于拆分前版本。

B 只改 `src/ui/layout.rs`。保留泛型入口，借用已有子节点切片，通过私有 `ChildLayout` 获取样式和递归布局，把空间分配、对齐和定位放入非泛型 `layout_slice`。未转换消息、视图或事件类型，未修改宿主、渲染和输入实现。工作区未应用实验补丁。

使用 rustc 1.99.1 (58cf8f9c3)、Cargo 1.99.1 和原生 `x86_64-pc-windows-gnu`，锁文件和 compact 配置相同，保留 unwind。两轮 12 份 EXE 都与第 3 阶段对应样本核对资源。资源目录均为 688 字节，清单 `24/1/1033` 的 599 字节内容哈希相同。示例原本没有图标或版本资源。另一次交叉复用缓存时 Cargo 报告 `Fresh ningora`，未重新编译，整组排除。

## 如何复核

在 A、B 各自的源码根目录分别运行以下命令。将 `$cache` 设为各自独立的新目录。每个配置完成后单独保留产物，精简版会覆盖同目录下的 Counter。

```powershell
$common = @('--release','--locked','--offline','--config','tools/compact.toml','--target-dir',$cache)
cargo build @common -v --example counter --example checklist
cargo build @common -v --example counter --no-default-features
cargo test @common --lib --examples --test headless
cargo test @common --doc
cargo clippy @common --all-targets -- -D warnings
```

精简版回归在后三条命令的 `@common` 后加 `--no-default-features`。每份 EXE 的同目录保存实际命令、详细编译日志、输入哈希与资源清单。可以在本次本地工作区执行以下命令重新核对 PE。

```powershell
./tools/compare-size.ps1 target/size-phase4/independent/default
./tools/compare-size.ps1 target/size-phase4/independent/lean
```

另用 `--config 'profile.release.strip="none"'` 构建诊断副本，执行 `nm -S --size-sort --demangle=rust`。默认 Counter 的两个 4,697 字节布局符号变为两个 112 字节入口、一个 5,236 字节共享函数以及适配代码。精简版原本只有一份布局函数，其 `.text` 虚拟长度反而从 484,224 变为 484,272，文件长度没变。以上符号只用于判断代码生成方式，表中收益按 EXE 长度相减。

## 无窗口回归

A、B 默认配置各通过 125 项库、公开接口和示例测试，另有 6 项文档检查，合计 131 项。精简配置各通过 113 项无窗口测试和 6 项文档检查。四组均通过 Clippy。覆盖布局伸缩、换行和响应式断点，96、120、144、192 DPI 下的点击和键盘操作，UIA 物理像素边界与焦点，中文预编辑和提交，以及弹窗的确认、取消和焦点恢复。未打开窗口，未验证真实系统候选窗或实时 UIA。

核对旧日志时按测试目标和名称匹配，并校正教程代码块从第 166 行移到第 169 行的行号变化。第 2 阶段 124 项无窗口测试和 6 项文档检查全部保留，第 3 阶段新增 1 项 Effects 测试。
