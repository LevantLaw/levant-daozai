# 岛仔 PRD：系统性能页功耗视图

- 编号：PRD-005
- 状态：草案 v1，待评审
- 日期：2026-11-30
- 适用版本：岛仔 v2.1.0 之后（基于 `local` 分支 2026-11-30 工作区）
- 变更类型：系统性能展开页新增第 6 个「功耗」页签，展示部件合计功耗曲线与程序处理器功耗分摊
- 硬约束：
  - 不新增 `settings.txt` 键、侧栏页、设置分组、岛上组件或常驻指标。
  - 不安装驱动、不请求管理员权限、不捆绑第三方二进制。
  - 不复制 GPL-3.0 / 无授权项目的代码；只参考数据口径与交互。
  - 不改现有总览、五个详情页、常驻样式、通知与设置布局。
  - 功耗是估算值，界面必须写明口径，不得写成整机墙插功耗或精确逐进程功耗。
  - 传感器缺失时显示 `—` 或不可用提示，不伪造数据。
  - 仅 Windows；非 Windows 构建保持现有行为。

---

## 0. 调研结论

**已确认**：产品参考为 WattSeal + BarTap；范围是 MVP（Total 曲线 + 程序功耗列表；只分摊 CPU；不做桑基图、不做逐进程 GPU）。

| 参考 | 借用 | 不借用 |
|---|---|---|
| WattSeal | Total 图、进程表、CPU/GPU 分摊思路、5 W 内存基准 | GPL 代码、PawnIO/MSR 驱动、磁盘/网络功耗模型、桑基图 |
| BarTap | 「逐进程功耗只能是分摊」的判断、进程列表呈现 | macOS `ri_energy_nj` 内核接口、无许可证代码 |

1. **Windows 没有公开的逐进程瓦特 API。** 进程没有独立的功率域，任何「Chrome 实时功耗」都是把整机/部件功耗按占用率分摊。macOS 的 BarTap 能读 `ri_energy_nj`，是因为 XNU 内核替它做了累计；Windows 没有等价接口。
2. **CPU 封装功耗可以无驱动读取。** Windows ACPI 能量表接口（EMI）通过 `GUID_DEVICE_ENERGY_METER` 暴露 RAPL 通道；本机验证到 `RAPL_Package0_PKG` 等 4 个通道，普通用户权限即可读取，空载约 12 W。WattSeal 在这台机器上用的是 PawnIO/MSR，但 EMI 不需要驱动。
3. **NVIDIA 显卡功耗可以无驱动读取。** NVML 的 `nvmlDeviceGetPowerUsage` 返回毫瓦；本机 RTX 3060 Laptop GPU 空载约 24.4 W。NVML 只覆盖 NVIDIA，AMD/Intel 显卡不在 MVP 内。
4. **PDH 的 GPU Engine 只有占用率，没有功耗。** 它可以做逐进程 GPU 占用，但把占用率变成瓦特还需要功耗模型，属于后续工作。
5. **WattSeal 的 Total 也不是墙插功耗。** 它是 CPU + GPU + 5 W 内存基准 + 磁盘/网络估算之和；本机样本 177.41 W，其中磁盘 0.71 W、网络 0.20 W。真正的墙插功耗只能靠外接功率计。
6. **岛仔已经有大部分管道。** 1 秒采样线程、60 秒历史、按程序名合并的进程表、`program_rows` / `plot` / `trend` / `glass_bar` / `Card` 都可复用；只缺功耗数据源和一个详情页。
7. **不移植 WattSeal / BarTap 代码。** WattSeal、PowerJoular 是 GPL-3.0，BarTap 没有许可证；岛仔是 MIT。只参考行为和数据口径，按 Windows SDK 公开接口自行实现。tasksmack（MIT）的 EMI 解析思路可参考；若直接复用其代码，需保留版权声明。

---

## 1. 目标

1. 在现有系统性能展开页新增第 6 个「功耗」页签，不改总览和五个旧详情页。
2. 显示最近 60 秒的「部件合计」功耗曲线、当前合计值，以及处理器/显卡/内存基准分项。
3. 显示按同名程序合并的处理器功耗分摊列表，支持滚动。
4. 零新增设置项、零新增岛上组件、零驱动、零管理员权限。
5. 传感器缺失或读数失败时明确降级，不崩溃、不伪造。

## 2. 非目标

- 不做桑基图。
- 不做逐进程显卡功耗；MVP 只分摊处理器功耗。
- 不做墙插功耗、PSU 输入/输出、电池放电率。
- 不做 AMD/Intel 显卡功耗；MVP 只支持 NVML/NVIDIA。
- 不做长期历史、数据库、CSV 导出、告警。
- 不新增设置键、侧栏页、设置分组、岛上组件、常驻指标。
- 不安装 PawnIO、WinRing0、MSR 驱动，不提权。
- 不改现有五页、总览、常驻样式、通知、设置信息架构。
- 不复制 GPL/无授权代码。

---

## 3. 数据口径

### 3.1 来源

| 读数 | 来源 | 换算 | 权限 | 缺失时 |
|---|---|---|---|---|
| 处理器封装功耗 | EMI `RAPL_Package<N>_PKG` | `ΔpWh × 3.6e-9 / Δ秒` | 普通用户 | 整页不可用 |
| 显卡功耗 | NVML `nvmlDeviceGetPowerUsage` | `mW / 1000` | 普通用户 | 显卡行 `—`，合计不含显卡 |
| 内存基准 | 固定 5 W | — | — | 不适用 |
| 部件合计 | 处理器 + 显卡 + 5 W | W | — | 处理器缺失则 `—` |

- EMI 只取 `RAPL_Package<N>_PKG` 通道；`PP0`（核心）、`PP1`（核显）、`DRAM`、`PSYS`（平台）都不作为处理器功耗：前三个是封装内的子域，相加会重复计算；`PSYS` 是平台域，不是 CPU。
- 多路 CPU 时把所有 `RAPL_Package<N>_PKG` 相加；本机只有 `Package0`。
- 显卡取 NVML 设备 0。多 N 卡机器上设备 0 不一定等于 DXGI 选中的卡；MVP 接受这个限制，后续按 PCI Bus ID / LUID 匹配。

### 3.2 部件合计

```text
合计 = 处理器封装功耗 + 显卡功耗 + 5.0 W
```

- 5.0 W 是内存基准常数，不是测量值；沿用 WattSeal 的假设，便于和它对比。
- 不含屏幕、硬盘、风扇、VRM、PSU 损耗、主板芯片组等。
- 因此合计会低于墙插功率，也可能比 WattSeal 低约 1 W（WattSeal 另加磁盘/网络估算）。
- 界面用「部件合计」而不是「整机功耗」；图表区标注「CPU + 显卡 + 5 W」。
- 处理器功耗缺失时合计为 `—`，不用显卡单独凑合计；显卡缺失时合计 = 处理器 + 5 W，并明确标注「不含显卡」。

### 3.3 程序处理器功耗分摊

```text
程序功耗 = 处理器封装功耗 × 程序 CPU 占用 / 分母
分母 = max(系统 CPU 占用, 全部程序 CPU 占用之和)
```

- 程序 CPU 占用和系统 CPU 占用都按「全部逻辑处理器」归一化，和现有 CPU 页的百分比同一口径。
- 分母取两者较大值，避免系统采样与进程采样错位时把超过 100% 的功耗分给程序；这也是 tasksmack 的做法。
- 单个程序结果 clamp 到 `[0, 处理器封装功耗]`。
- 分母低于 1% 时不分摊，显示 `—`，避免低负载下除零和噪声放大。
- 同名进程按现有逻辑合并，子进程 CPU 相加；图标取内存最大的那个进程。
- 列表按 CPU 占用排序，取前 10 名，滚动显示 5 行；MVP 下功耗与 CPU 同序，不另建 `by_power`。
- 只分摊处理器功耗，**显卡功耗不分摊**。GPU 重的游戏/渲染程序在列表里会明显低于 WattSeal 的进程数字；界面必须写明「处理器分摊，显卡未计入」。
- 列表之和 ≤ 处理器封装功耗；空闲、已退出进程、未列出的程序和采样误差属于未分摊部分。

### 3.4 为什么不用其他来源

| 方案 | 不采用的原因 |
|---|---|
| PawnIO / WinRing0 / MSR 驱动 | 需要安装驱动和管理员权限，违背硬约束；WattSeal 的 `windows/pawnio` 模式不走。 |
| PDH `GPU Engine` | 只有占用率，没有瓦特；逐进程 GPU 功耗需要额外模型，属于后续工作。 |
| 电池放电率 | 整机直流输入，不是部件功耗；插电时不可用，不能替代合计。 |
| Windows E3 / 任务管理器 | 只有定性等级，没有公开的逐进程瓦特 API。 |
| BarTap `ri_energy_nj` | macOS 内核接口，Windows 不存在；不能移植。 |

---

## 4. 现状

### 4.1 已有实现

- `src/performance.rs`：`Reading`、`Process`、`View`、`Monitor`、1 秒 `Worker`、60 秒历史、`keep_lists`。
- `src/performance/windows.rs`：CPU/内存/GPU/网络/磁盘采样；`NtQuerySystemInformation` 一次取全部进程；按小写程序名合并 CPU/IO/内存；`by_cpu` 取前 10。
- `src/performance/ui.rs`：总览、五个详情页、页签条、`program_rows`、`plot`、`trend`、`glass_bar`、`hero`、`hero_rows`、`section`。
- `View::ALL`：总览 + 5 个硬件视图，设置页默认页下拉用。
- `View::DETAILS`：5 个详情页签。
- `Cargo.toml`：`windows` 0.58 已启用 SetupAPI、`Win32_System_LibraryLoader`、`Win32_System_Performance` 等；**缺 `Win32_System_IO`**（`DeviceIoControl`）。

### 4.2 本机验证

- EMI：1 个设备，version 2，metadata 492 B，通道 `RAPL_Package0_PKG`、`RAPL_Package0_DRAM`、`RAPL_Package0_PP0`、`RAPL_Package0_PP1`；`PKG` 空载约 12.06 W；普通用户可读。
- NVML：`nvmlInit_v2` 成功；RTX 3060 Laptop GPU；`nvmlDeviceGetPowerUsage` 空载约 24.4 W；`nvmlDeviceGetTotalEnergyConsumption` 也可用。
- PDH GPU Engine：两次采样后可用，实例名含 PID 和 LUID；本机 LUID 与 DXGI 一致。MVP 不用它做功耗。
- WattSeal：最新样本 Total 177.41 W = CPU 45.91 + GPU 125.59 + RAM 5.00 + 磁盘 0.71 + 网络 0.20；CS2 135.24 W；Chrome 历史 1–38 W、最多 7 个子进程。

### 4.3 现状缺口

- `Reading` 没有功耗字段；`View` 没有 `Power`；页签固定 5 个。
- 没有 EMI/NVML 采样；没有功耗换算、分摊、缺失降级。
- 设置页没有功耗选项；本 PRD 也不新增。

---

## 5. 目标设计

### 5.1 入口与导航

- 在 `View::DETAILS` 末尾追加 `View::Power`，页签顺序：CPU、显卡、内存、磁盘、网络、功耗。
- `View::ALL` **不加入** `Power`：设置页「展开页」仍只有总览 + 5 个硬件页，默认页不能选功耗。这样不新增设置项；用户在岛内点一次「功耗」即可，收起再展开仍停在功耗页（现有 `performance.view` 行为）。
- `View::key()` 增加 `"power"`，`View::label()` 增加 `"功耗"`。
- `View::parse()` 仍只在 `View::ALL` 中查找；旧配置和未知值继续回落到总览，不会因为新增页签改变默认页。
- 不新增侧栏页、不新增岛上组件、不新增常驻指标；系统性能模块开关继续是唯一功能开关，`show_performance` 只控制岛上常驻指标。

### 5.2 页面布局

沿用详情页的固定版式：顶部页签条，左侧大数字区，右侧曲线与列表。

```text
┌──────────────────────────────────────────────────────────┐
│ ‹ 系统性能      CPU  显卡  内存  磁盘  网络  [功耗]        │
├──────────────────────┬───────────────────────────────────┤
│ 部件合计              │ 最近一分钟            峰值 180 W  │
│ 177 W                │ ╭───────────────────────────────╮ │
│ ████████░░░ 组成条    │ │        ~~~~~~ 60s 面积图       │ │
│ CPU + 显卡 + 5 W      │ ╰───────────────────────────────╯ │
│                      │                                   │
│ 处理器      45.9 W    │ 处理器功耗分摊      显卡未计入     │
│ 显卡       125.6 W    │  ▣ chrome        12.4 W           │
│ 内存基准     5.0 W    │  ▣ cs2            9.8 W           │
│ 一分钟峰值 180.2 W    │  ▣ ...            3.1 W           │
│                      │  同名进程已合并；数值为估算。      │
└──────────────────────┴───────────────────────────────────┘
```

- 左列不用 0–100 大环：功耗没有自然上限，环形刻度会误导。改用大数字 + CPU/显卡/内存三段组成条 + 四行读数。
- 右列上半是 60 秒合计曲线，下半是程序列表；列表 5 行，可滚动，复用 `program_rows`。
- 页签条从 5 个变 6 个：`tab_w` 按 `DETAILS.len()` 和 `DETAILS.len()-1` 个间隔计算，不再写死 5/4；每个页签约 53 px，标签 2 个汉字，数值用 10.5 px（和速度值同档），`c.fit` 兜底。
- 功耗页主色用橙色系（例如 `from_rgb(255, 166, 87)`），与内存金色、温度橙红区分。
- 文案：
  - 页签：`功耗`
  - 左列标题：`部件合计`
  - 左列口径：`CPU + 显卡 + 5 W`
  - 曲线小节：`最近一分钟`，右侧峰值
  - 列表小节：`处理器功耗分摊`，右侧 `显卡未计入`
  - 列表底部：`同名进程已合并；数值为估算。`
- 缺处理器功耗时：页面中央显示 `此设备未提供处理器功耗读数` 和 `功耗页需要 EMI 能耗计数器`；不画曲线和列表。
- 缺显卡功耗时：显卡行显示 `—`，合计仍显示（CPU + 5 W），口径行改为 `CPU + 5 W，显卡不可用`。

### 5.3 采样

- 复用现有 1 秒 `Worker`，不新建线程、定时器或数据库。
- 功耗采样与 CPU/GPU 一样每秒执行，不受 `detail` 开关限制；这样打开功耗页时已有 60 秒历史。
- 系统性能模块关闭时 `Worker` 停止；`show_performance` 只控制岛上常驻指标，不影响采样（现有行为）。
- EMI 需要两次读数才能算功率：第一次只建立基线，本秒显示 `—`；之后用两次采样的主机 `Instant` 差换算。EMI 的 `AbsoluteTime` 不参与换算，避免单位假设。
- NVML 的 `nvmlDeviceGetPowerUsage` 是瞬时值，第一次成功读取即可显示。
- 历史仍为 60 个 `Reading`；新增 3–4 个 `Option<f32>` 字段，开销可忽略。

### 5.4 数据模型

`Reading` 新增：

```rust
pub power_cpu: Option<f32>,        // 处理器封装功耗，W
pub power_gpu: Option<f32>,        // 显卡功耗，W
pub power_total: Option<f32>,      // 部件合计，W
pub process_cpu_sum: Option<f32>,  // 全部程序 CPU 占用之和，只在展开页打开时采样
```

- `power_cpu`/`power_gpu` 每秒采样；`power_total` 每秒按公式计算。
- `process_cpu_sum` 在 `read_detail` 里、截断 `by_cpu` 之前对所有程序求和；`keep_lists` 恢复 `by_cpu` 时一并恢复，保持分母一致。
- `Process` 不加字段：程序功耗在绘制时用 `attributed_power` 纯函数计算，避免维护第二份排序和克隆。
- `performance.rs` 增加常量 `POWER_RAM_W: f32 = 5.0` 和纯函数：

```rust
pub(crate) fn attributed_power(
    cpu_w: Option<f32>,
    process_cpu: f32,
    denominator: Option<f32>,
) -> Option<f32>
```

- `denominator` 由调用方按 `max(Reading.cpu, Reading.process_cpu_sum)` 计算；分母缺失或低于 1% 时返回 `None`。

### 5.5 设置页与兼容

- 设置页零改动：不新增键、分组、行、控件或说明。
- `View::ALL` 仍为 6 项（总览 + 5 个硬件页）；`settings_segmented` 的选项数不变。
- 旧 `settings.txt` 不受影响；`performance_view` 的解析和保存不变。
- 非 Windows 构建：`Power` 页签存在但 `Reading` 全为默认值，页面显示不可用提示；不引入平台专属依赖到非 Windows 路径。
- 新增的 `Win32_System_IO` 只影响 Windows 构建。

---

## 6. 技术方案

### 6.1 EMI（处理器封装功耗）

1. **枚举**：`SetupDiGetClassDevsW(GUID_DEVICE_ENERGY_METER, DIGCF_PRESENT | DIGCF_DEVICEINTERFACE)`，最多 16 个接口；`SetupDiEnumDeviceInterfaces` + `SetupDiGetDeviceInterfaceDetailW` 取设备路径；最后 `SetupDiDestroyDeviceInfoList`。
2. **打开**：`CreateFileW(path, GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL)`。
3. **IOCTL**（`DeviceIoControl`，输入为空）：
   - `IOCTL_EMI_GET_VERSION` = `0x00224000`，2 字节。
   - `IOCTL_EMI_GET_METADATA_SIZE` = `0x00224004`，4 字节。
   - `IOCTL_EMI_GET_METADATA` = `0x00224008`，按 metadata size 分配；上限 64 KiB。
   - `IOCTL_EMI_GET_MEASUREMENT` = `0x0022400C`，每通道 16 字节。
4. **元数据解析**：
   - V1 头 72 字节：`MeasurementUnit` 4 + OEM 32 + Model 32 + Revision 2 + NameSize 2；随后一个 UTF-16LE 名称。
   - V2 头 68 字节：OEM 32 + Model 32 + Revision 2 + ChannelCount 2；随后每个通道 6 字节头（`MeasurementUnit` 4 + `ChannelNameSize` 2）+ 名称字节；通道之间无填充。
   - 名称按 UTF-16LE 读取，截断到第一个 NUL；长度是字节数。
   - 只接受 `MeasurementUnit == 0`（皮瓦时）；其他单位不读。
   - 通道数上限 256；metadata 太短、计数越界、读取字节不足都视为该设备不可用。
5. **通道选择**：名称大小写不敏感，匹配 `RAPL_Package<N>_PKG`（前缀 `rapl_package`、后缀 `_pkg`）；按名称排序，`Package0` 在前；多路 CPU 求和。`PP0`/`PP1`/`DRAM`/`PSYS` 不选。
6. **测量**：每个通道取 `AbsoluteEnergy`（u64，pWh），忽略 `AbsoluteTime`；所有 PKG 通道求和。
7. **换算**：`watts = (energy_now - energy_prev) as f64 * 3.6e-9 / elapsed_secs`；`energy_now < energy_prev` 或 `elapsed <= 0` 时本秒返回 `None`，下一轮重建基线。
8. **失败与重试**：打开失败、IOCTL 失败、读取字节不足时关闭句柄，30 秒后重新枚举；首次采样没有基线不算失败。
9. **权限**：普通用户；不写注册表、不装服务、不提权。

### 6.2 NVML（NVIDIA 显卡功耗）

1. `LoadLibraryW("nvml.dll")`；失败则显卡功耗不可用，30 秒后重试。
2. `GetProcAddress` 取 `nvmlInit_v2`、`nvmlShutdown`、`nvmlDeviceGetCount_v2`、`nvmlDeviceGetHandleByIndex_v2`、`nvmlDeviceGetPowerUsage`；任一缺失视为不可用。
3. `nvmlInit_v2()` 返回 0 后取设备 0 的句柄；`nvmlDeviceGetPowerUsage` 返回毫瓦，除以 1000。
4. 读取失败时本秒返回 `None`，下一 tick 重试；连续失败或初始化失败时关闭并在 30 秒后重试。
5. `Drop` 时调用 `nvmlShutdown` 和 `FreeLibrary`。
6. 限制：只覆盖 NVIDIA；设备 0 可能与 DXGI 选中的卡不一致；核显/AMD 显卡没有读数。

### 6.3 UI 集成

- `tab_w()`：改为按 `View::DETAILS.len()` 计算；`view_tab_center` 同步。
- `view_color`：新增 `View::Power => POWER`。
- `overview_card`：新增 `View::Power => top_card(0)` 仅为穷尽匹配；总览不画功耗卡。
- `performance_detail`：新增 `View::Power => self.performance_power(...)`。
- `performance_tabs`：新增 `View::Power` 分支，显示 `"{:.0} W"` 和 `power_scale` 迷你曲线；数值按速度样式 10.5 px。
- `performance_list_max`：新增 `View::Power => r.by_cpu.len()`，让列表可滚动。
- 新增 `power_scale`：`(peak(60s).max(50.) / 50.).ceil() * 50.`，最低 50 W，50 W 一档。
- 新增 `performance_power`：左列大数字 + 组成条 + `hero_rows`；右列 `trend` + `program_rows`；缺传感器时画提示。
- `program_rows` 的 value 闭包调用 `attributed_power`，分母为 `max(r.cpu, r.process_cpu_sum)`。

---

## 7. 迁移与兼容

- 不新增/修改 `settings.txt` 键；旧配置直接加载。
- 不改变 `performance_view` 的默认值、保存时机和解析规则；`"power"` 不会成为合法默认页。
- 不改变岛体常驻样式、总览卡片、五个旧详情页的布局和交互。
- 不改变现有进程表、图标缓存、`keep_lists` 的语义；只增加 `process_cpu_sum` 的保留。
- 非 Windows 构建可编译；功耗页显示不可用。
- 发布包不新增 DLL/驱动/服务；运行时只动态加载 `nvml.dll`（由显卡驱动提供，找不到就降级）。

---

## 8. 验收标准

1. 系统性能展开页出现第 6 个「功耗」页签；总览、五个旧页签、常驻样式、设置页不变。
2. 功耗页每秒刷新；合计曲线显示最近 60 秒；启动后至少 2 秒即可看到曲线和当前值。
3. 处理器功耗来自 EMI `RAPL_Package<N>_PKG`；不把 `PP0`/`PP1`/`DRAM`/`PSYS` 当作处理器功耗；不安装驱动、不提权。
4. 显卡功耗来自 NVML；NVIDIA 机器显示，非 NVIDIA 显示 `—`；显卡缺失时合计明确标注「不含显卡」。
5. 合计 = 处理器 + 显卡 + 5 W；界面写明「CPU + 显卡 + 5 W」和「部件合计」，不写成整机墙插功耗。
6. 程序列表按同名进程合并，显示处理器功耗分摊；单个值 ≤ 处理器功耗；列表标注「显卡未计入」；GPU 重负载下列表数字明显低于合计是预期行为。
7. 无 EMI 的机器显示不可用提示，不崩溃、不空白页、不弹错误；无 NVML 的机器只降级显卡行。
8. 不新增 `settings.txt` 键；`View::ALL` 仍为 6 项；设置默认页不出现「功耗」。
9. 现有性能页测试通过；新增 EMI 解析、通道选择、功耗换算、分摊、缺失降级、页签布局测试通过。
10. 与 WattSeal 同机对比：CPU/GPU 分项趋势和量级一致；合计差值可由磁盘/网络/内存口径解释（空载和游戏场景通常 < 5 W）。
11. 连续运行 10 分钟：无句柄泄漏、无 NVML 反复初始化、CPU 占用增量可忽略。

---

## 9. 测试计划

### 9.1 自动化

- **EMI 元数据**：V1/V2 合成缓冲区；奇数字节名称、截断缓冲区、通道数越界、metadata 上限；名称 UTF-16LE 截断。
- **通道选择**：`RAPL_Package0_PKG` 选中；`PP0`/`PP1`/`DRAM`/`PSYS` 不选；大小写不敏感；多 Package 求和。
- **能量换算**：正常增量；`cur < prev` 返回 `None`；`elapsed <= 0` 返回 `None`；`1 pWh/s = 3.6e-9 W` 的数量级断言。
- **分摊**：处理器 40 W、程序 50%、分母 100% → 20 W；分母取 `max(系统, 程序和)`；分母 < 1% → `None`；单值 clamp 到 `[0, 40]`；`cpu_w = None` → `None`。
- **合计**：CPU 40 + GPU 60 + 5 = 105；GPU `None` → 45；CPU `None` → `None`。
- **View**：`key`/`label`/`parse`；`DETAILS.len() == 6`；`ALL.len() == 6` 且不含 `Power`。
- **布局**：`tab_w() * 6 + TAB_GAP * 5` 与 `RIGHT - LEFT` 在浮点容差内相等；第 6 个页签中心在边界内；6 个页签不重叠。
- **设置**：`performance_view` 的选项仍为 6 个；保存/加载不变；旧 `"network"` 等取值仍正确。
- **缺失**：`Reading::default()` 下功耗页渲染不 panic；GPU `None` 时合计仍可算；CPU `None` 时显示提示。
- **Windows 实机（默认 ignored，手动运行）**：`windows_power_sensors_read_live` 采样两次，打印 EMI/NVML 瓦特，断言在 0–500 W 合理区间；`power_sampling_cost` 统计 10 秒 CPU 时间，不设硬阈值。

### 9.2 手工

1. 空载、Chrome 多标签、CS2 三种场景，和 WattSeal 同屏对比 CPU/GPU 分项与合计趋势。
2. 确认程序列表的 Chrome 子进程合并、图标、滚动、数值排序。
3. 确认 GPU 重负载时列表数字低于合计，且「显卡未计入」文案可见。
4. 切换六个页签，检查 600×450 最小窗口、浅色/深色下无裁切、无重叠。
5. 收起/展开岛体：功耗页仍停在功耗页；曲线连续；列表不闪空。
6. 关闭系统性能模块：功耗采样停止，岛上常驻指标消失，重新开启后恢复。
7. 在无 EMI 的机器（或 mock）上确认提示文案；在无 NVML 的机器上确认只降级显卡行。
8. 连续运行 10 分钟，观察句柄数、CPU 占用、日志无刷屏。

---

## 10. 风险与待确认

| 风险 | 影响 | 处理 |
|---|---|---|
| EMI 不是所有机器都有 | 部分用户看不到功耗数据 | 明确提示，不崩溃；后续可加 PawnIO/AMD 支持 |
| NVML 只覆盖 NVIDIA | AMD/Intel 用户显卡行 `—` | MVP 接受；后续 ADLX/PDH 模型 |
| 逐进程只分摊 CPU | GPU 重负载程序被低估 | 界面标注；后续逐进程 GPU |
| PKG 含核显/uncore | 按 CPU 时间分摊会把非核心域算进程序 | MVP 近似；核显显著时后续改用 PP0 或单独扣除 PP1 |
| 合计不是墙插功耗 | 用户误以为整机功耗 | 用「部件合计」和口径行，不写「整机」 |
| 5 W 内存基准是假设 | 合计有系统偏差 | 固定常数，PRD 与界面写明；后续可做内存功耗模型 |
| 6 个页签约 53 px | 文字/数值挤压 | `c.fit`、10.5 px 数值、最小窗口测试 |
| 多 N 卡设备 0 不匹配 | 显卡功耗可能来自另一张卡 | MVP 限制；后续按 PCI Bus ID/LUID 匹配 |
| EMI 首次采样无基线 | 打开后第一秒 `—` | 正常现象，文档和测试覆盖 |
| 计数器回绕/驱动异常 | 单秒 `—` | 检测 `cur < prev`，重建基线，不 underflow |

待确认（不阻塞 MVP，但需要在实现前拍板）：

1. 5 W 内存基准是否固定，还是按内存占用做线性模型？建议固定，简单且和 WattSeal 可比。
2. 程序列表在分母过低时显示 `—` 还是 `0.0 W`？建议 `—`，避免把「无法分摊」误读为「不耗电」。
3. 合计峰值是否同时显示在左列第四行和曲线小节右侧？建议两处都显示，左列给数值，小节给上下文。
4. 是否在设置页现有说明末尾补一句「功耗页需要 EMI 能耗计数器」？建议不加，保持设置页零改动；页面内提示已足够。

---

## 11. 工作量

| 工作 | 估算 |
|---|---|
| EMI 枚举、解析、采样、换算 | 1–1.5 人日 |
| NVML 动态加载与采样 | 0.5 人日 |
| `Reading`/合计/分摊/worker 集成 | 0.5 人日 |
| 功耗页 UI（页签、左列、曲线、列表、缺失态） | 1–1.5 人日 |
| 测试、WattSeal 对比、打磨 | 0.5–1 人日 |
| **MVP 合计** | **3.5–5 人日，按 4 人日排期**（首次接触 EMI/SetupAPI 按 5.5 人日预留） |

不含：逐进程 GPU（1–1.5 人日）、桑基图（1–1.5 人日）、AMD/Intel 显卡功耗（1–2 人日）、长期历史/数据库（2–3 人日）、分发与多机兼容验证（2–4 人日）。

---

## 12. 代码位置

- `Cargo.toml`：`windows` features 增加 `Win32_System_IO`。
- `src/performance.rs`：`View::Power`、`Reading.power_*`、`process_cpu_sum`、`POWER_RAM_W`、`attributed_power`、`keep_lists`、测试。
- `src/performance/windows.rs`：`PowerSampler`、EMI 枚举/解析/采样、NVML 加载/采样、`Sampler::read` 集成、实机 ignored 测试。
- `src/performance/ui.rs`：`POWER` 颜色、`tab_w` 6 页签、`view_color`、`overview_card`、`performance_detail`、`performance_tabs`、`performance_power`、`performance_list_max`、`power_scale`、布局测试。
- `src/model.rs`：无改动（`View::key` 在 `performance.rs`，设置键不变）。
- `docs/prd/README.md`：新增 PRD-005 索引行。

---

## 附录 A：现状与目标差异

| 项目 | 现状 | 目标 |
|---|---|---|
| 详情页签 | 5 个 | 6 个，新增「功耗」 |
| 功耗数据 | 无 | EMI CPU + NVML GPU + 5 W 内存基准 |
| 合计曲线 | 无 | 60 秒「部件合计」面积图 |
| 程序功耗 | 无 | 处理器功耗分摊，同名进程合并，可滚动 |
| 设置项 | 系统性能已有样式/指标/默认页 | 零新增 |
| 岛上组件 | 无功耗组件 | 零新增 |
| 权限 | 普通用户 | 普通用户，无驱动 |
| 缺失处理 | — | 明确 `—` / 不可用提示 |
| 显卡支持 | — | MVP 仅 NVIDIA NVML |
| 逐进程 GPU | 无 | 非目标，后续 |
| 桑基图 | 无 | 非目标 |

---

## 参考来源

- WattSeal（GPL-3.0）：<https://github.com/Daminoup88/WattSeal> — Total 图、进程表、CPU/GPU 分摊公式、5 W 内存基准。
- BarTap（无许可证）：<https://github.com/ChenFangfc/BarTap> — macOS `ri_energy_nj` 逐进程能量读数，说明逐进程功耗只能靠系统内核累计。
- tasksmack（MIT）：<https://github.com/mgradwohl/tasksmack> — EMI 枚举/解析、RAPL 通道选择、按 CPU 时间分摊。
- PowerJoular（GPL-3.0）：<https://github.com/joular/powerjoular> — 处理器功耗按 CPU 负载分摊的参考。
- Windows SDK `shared/emi.h` — EMI IOCTL、元数据与测量结构。
