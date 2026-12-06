# 岛仔 PRD：独立功耗页

- 状态：已实现，功耗页已在测试构建中核对，设置页布局测试通过；产品定稿待确认
- 页面：岛上第 13 页「功耗」
- 设置页：「功能 → 功耗」
- 参考：WattSeal 的 CPU/GPU 分摊思路，BarTap 的系统功率与进程功率呈现方式

## 1. 目标

1. 在「系统性能」之外提供独立「功耗」功能页，不把功耗塞进系统性能页。
2. 页内效仿「健康」页：标题旁用明确的「系统功耗 / 进程功耗」分段按钮切换，当前项有实色底和图标。
3. 系统功耗展示可获得的整机/平台/部件功率，并明确区分实测与估算。
4. 进程功耗按系统 CPU/GPU 占用分摊，按同名程序合并，不能伪造逐进程瓦特读数。
5. 功耗页有独立设置页，可设置打开时先显示的视图，并跟随功能页模块开关。
6. 按本次运行累计整机电量，并按可自定义的币种和电价显示电费。

## 2. 非目标

- 不声称读取墙插功率；Windows 没有通用的整机墙插功率接口。
- 不声称逐进程功率是硬件实测；Windows 没有公开的逐进程瓦特 API。
- 不照搬 BarTap 的 macOS `IOReport`/SMC 接口。
- 不做桑基图、跨重启长期电量数据库、非 NVIDIA 显卡的厂商专属功耗接口。
- 不复制 WattSeal 的 GPL 代码；只采用相同的分摊行为与公式。

## 3. 页面与设置

### 3.1 岛上页面

- 页面索引：`POWER_PAGE = 13`。
- 页面标题：`功耗`。
- 标题右侧两个分段按钮：
  - `系统功耗`：闪电图标，当前项琥珀色底。
  - `进程功耗`：列表图标，当前项绿色底。
- 点击按钮切换 `Settings.power_view` 并立即保存；内容原地交叉淡化，不滑动。
- 系统性能页保持纯硬件总览与五类详情，不再提供功耗入口。

### 3.2 设置页

- 侧栏「功能」组中新增「功耗」，设置 tab 为 `SETTINGS_TAB_POWER = 20`。
- 顶部模块开关与岛上页面显示状态同步。
- 设置分组「展开页」使用分段按钮选择 `系统功耗` / `进程功耗`。
- 打开功耗页时先显示该视图，之后在岛上切换也会回写设置。
- 设置分组「电费」提供币种下拉框和可编辑电价；默认 `0.51 CNY/kWh`，输入框直接显示当前值，键入即覆盖。

### 3.3 默认与迁移

- 页面数组长度由 13 增至 14。
- 默认页序把功耗放在系统性能之后：`… 12, 13, 9, 10`。
- 旧 13 项页序升级时，把 13 插到 12 之后；找不到 12 时才追加。
- 旧页面可见性升级时，功耗默认跟随旧配置是否还有可见页面；全关时保持关闭。
- 设置页隐藏状态与 `power_view` 均可持久化。
- 电费币种和电价分别保存为 `power_currency`、`power_price_per_kwh`；价格只接受有限数且限制在 `0..=10000`。

## 4. 系统功耗数据

### 4.1 来源优先级

| 指标 | 来源 | 说明 |
|---|---|---|
| CPU 封装 | Windows EMI `RAPL_Package*_PKG` | 多封装求和 |
| GPU | NVIDIA NVML `nvmlDeviceGetPowerUsage` | 读不到时尝试 EMI `RAPL_Package*_PP1` |
| 内存 | EMI `RAPL_Package*_DRAM` | 只显示实测；读不到显示 `—`，不使用固定 5 W 假值 |
| 磁盘 | 吞吐估算 | `0.3 W + MB/s × 0.02`，界面标「估」 |
| 网络 | 吞吐估算 | `0.2 W + MB/s × 0.01`，上限 3 W，界面标「估」 |
| 整机/平台 | EMI `PSYS`，否则电池放电功率 | 只有这两个来源可标为实测总功率 |
| 其他（估） | 实测总功率 − 已知部件 | 仅在来源为 PSYS/电池且大于 0.05 W 时显示 |

已知部件合计 = CPU + GPU + 内存 + 磁盘 + 网络。没有 PSYS、电池时，总计只标为「已知部件合计 / 部件（估）」，不标成整机实测。

DRAM、PSYS 通道返回 0 W 时按无有效读数处理：界面显示 `—`，不显示成 0.0 W，也不把它当成真实零功耗。

### 4.2 本机实测样例

开发机实测：

```text
CPU 封装：15.1 W
GPU：25.3 W
内存：无有效读数
磁盘：0.3 W（估）
网络：0.2 W（估）
已知部件合计：40.9 W
PSYS：无
电池：无
```

因此本机系统页显示「已知部件合计」，内存卡显示 `—`；这不是页面故障，而是硬件/驱动没有提供对应传感器。

### 4.3 本次运行电量与电费

- 电量按相邻采样时间差积分：`Wh += W × dt / 3600`。
- 相邻采样间隔超过 5 秒时跳过该段，避免休眠或卡顿后把整段空档按旧功率计入。
- 只累计模块开启且岛仔运行期间的电量，界面写「整机本次运行」，不冒充全天或跨重启累计。
- 累计过程中只要混入过 `PowerSource::Components`，整段标 `（估）`；全程来自 PSYS/电池时视为实测。
- 电费公式：`kWh × 电价`，保留两位小数。
- 默认币种 `CNY`，默认电价 `0.51 /kWh`；切换币种时，如果用户还没改过默认值，自动换成该币种的 WattSeal 预设初始价。
- 用户直接输入的价格会覆盖默认值；切换币种时保留该自定义价格，不做汇率换算。

## 5. 进程功耗数据

### 5.1 进程统计

- 复用 `NtQuerySystemInformation` 进程表，按程序名小写合并同名进程。
- CPU 使用两次进程时间差除以经过时间和逻辑处理器数。
- GPU 使用 PDH `\GPU Engine(*)\Utilization Percentage`，从实例名解析 PID，按 PID 汇总。
- GPU 计数器不可用时，进程 GPU 列显示 `—`，不把缺失当成 0%。
- 图标取同名进程中内存最大的 PID。

### 5.2 分摊公式

```text
compute = cpu_w + gpu_w
cpu_share = clamp(process_cpu / system_cpu, 0, 1)
gpu_share = clamp(process_gpu / system_gpu, 0, 1)
energy = min(cpu_share * cpu_w + gpu_share * gpu_w, compute)
process_power = energy / compute * total_w
```

结果限制在 `0..total_w`。同名程序功耗之和超过整机总计时会按比例缩放；总计缺失时不生成进程功耗列表。

进程功率仍是估算，界面列名为「功耗（估）」，摘要来源标「按占用分摊（估）」。

## 6. 界面

### 6.1 系统功耗

- 顶部摘要卡：来源标题、瓦数、来源标签、最近 60 秒曲线。
- 摘要下方一行：`整机本次运行 0.1 Wh · ¥0.00`；来源含部件（估）时写 `整机本次运行（估）`。
- 六张部件卡：`CPU 封装`、`GPU`、`内存`、`磁盘（估）`、`网络（估）`、`其他（估）`。
- 每张卡只显示瓦数、一条比例条和一行有效细节：
  - CPU/GPU 显示负载百分比；
  - 内存显示占用百分比；
  - 磁盘/网络显示 MB/s；
  - 其他显示占比。
- 缺失项显示 `—`，不画假进度。

### 6.2 进程功耗

- 顶部摘要卡：进程合计、来源「按占用分摊」、60 秒曲线。
- 一行覆盖状态：`CPU 覆盖 xx% · GPU yy%`。
- 表格列：程序、CPU、GPU、内存、功耗（估）。
- 显示功耗最高的前 7 个程序；GPU 不可用时该列显示 `—`。

### 6.3 文案约束

- 不写操作教程、原理长文和重复说明。
- 估算项只在标签或来源胶囊里标出，不额外堆段落。
- 缺失态只写最短状态，例如 `等待整机功耗数据`。

## 7. 测试与验证

已覆盖：

- `PowerView` 两个模式与持久化键；
- `process_power` 的 CPU/GPU 分摊、上限和缺失边界；
- 电量按短采样间隔累计、断档跳过、估算标记；
- 币种与电价持久化；
- DRAM / PSYS 的零值按缺失处理；
- EMI 元数据解析与 pWh → W 换算；
- 独立功耗页存在、两个切换按钮可点击；
- 系统性能页不再包含功耗入口；
- 页面导航、滚轮翻页、设置侧栏、旧配置升级；
- 设置页在模块开启/关闭时均可绘制；
- 设置窗口最小高度下侧栏仍显示「关于」。

建议命令：

```powershell
cargo test --lib --target x86_64-pc-windows-msvc ui_tests::pages -- --nocapture
cargo test --lib --target x86_64-pc-windows-msvc ui_tests::settings -- --nocapture
cargo test --lib --target x86_64-pc-windows-msvc ui_tests::settings_redesign -- --nocapture
cargo test --lib --target x86_64-pc-windows-msvc performance -- --nocapture
cargo test --lib --target x86_64-pc-windows-msvc windows_power_sensors_read_live -- --ignored --nocapture
```

## 8. 风险与限制

| 风险 | 影响 | 处理 |
|---|---|---|
| 没有 PSYS/电池 | 无法得到平台总功率 | 只显示已知部件合计，明确标「部件（估）」 |
| 没有 DRAM 传感器 | 内存功率缺失 | 显示 `—`，不再填固定 5 W |
| 逐进程 GPU 依赖 PDH | 部分驱动/系统没有计数器 | GPU 列显示 `—` |
| 进程功耗是分摊 | 不能当作硬件实测 | 列名和来源均标「估算」 |
| 仅 NVML 支持 NVIDIA 独显 | AMD/Intel 独显可能没有 GPU 总功耗 | 保留 EMI 核显回退，不伪造 |
| 电池 `Rate` 语义依赖设备 | 笔记本数值可能不准 | 实机验证后再扩展充电功率 |
| 电量只在模块开启时累计 | 关闭期间的空档不计入，重启后归零 | 界面写「本次运行」，不冒充全天或长期数据 |
| 电费按平台/部件功率计算 | 不是墙插 AC 输入，未计 PSU 损耗 | 不声称是电表读数 |

## 9. 代码位置

- `src/power.rs`：功耗页模块入口。
- `src/power/ui.rs`：两个视图、曲线、部件卡、进程表、设置控件。
- `src/performance.rs`：`PowerView`、`PowerSource`、`Reading.power_*`、`process_power`。
- `src/performance/windows.rs`：EMI、NVML、电池、PDH 逐进程 GPU、采样。
- `src/island.rs`：`POWER_PAGE`、页面名与设置 tab 映射。
- `src/island/app.rs`、`layout.rs`、`frame.rs`：页面绘制、高度与采样驱动。
- `src/island/settings.rs`：侧栏入口、模块开关、功耗设置页。
- `src/model.rs`：14 项页面数组、`power_view` 持久化与旧配置迁移。
- `assets/settings-icons/system/power.svg`：设置侧栏图标。

## 10. 参考资料

- WattSeal（GPL-3.0）：<https://github.com/Daminoup88/WattSeal>
  参考 CPU/GPU 功耗拆分与进程按占用分摊的行为，不复制代码。
- BarTap（无许可证）：<https://github.com/ChenFangfc/BarTap>
  参考系统功率、进程功率和趋势的呈现方式，不复制代码。
- Microsoft Windows EMI / PDH / `SYSTEM_BATTERY_STATE` 文档。
