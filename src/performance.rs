//! 模块开启时独立保留最近一分钟的采样，界面可见时才请求重绘。
use chrono::{Datelike, Local, NaiveDate};
use eframe::egui;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::time::{Duration, Instant};

#[cfg(windows)]
mod windows;
pub(crate) mod ui;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Metric {
    Cpu, Gpu, Ram, Vram, GpuTemp, CpuTemp, Download, Upload, Read, Write,
}

impl Metric {
    pub(crate) const ALL: [Self; 10] = [
        Self::Cpu, Self::Gpu, Self::Ram, Self::Vram, Self::GpuTemp, Self::CpuTemp,
        Self::Download, Self::Upload, Self::Read, Self::Write,
    ];
    pub(crate) const RATE_PAIRS: [[Self; 2]; 2] = [
        [Self::Download, Self::Upload],
        [Self::Read, Self::Write],
    ];
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Cpu => "CPU", Self::Gpu => "GPU", Self::Ram => "内存", Self::Vram => "显存",
            Self::GpuTemp => "显卡温度", Self::CpuTemp => "CPU 温度", Self::Download => "下载", Self::Upload => "上传",
            Self::Read => "磁盘读", Self::Write => "磁盘写",
        }
    }
    pub(crate) fn bit(self) -> u16 { 1 << self as u16 }
    pub(crate) fn rate_label(self) -> Option<&'static str> {
        match self {
            Self::Download => Some("↓"),
            Self::Upload => Some("↑"),
            Self::Read => Some("读"),
            Self::Write => Some("写"),
            _ => None,
        }
    }
    fn width(self) -> f32 {
        match self {
            Self::Cpu | Self::Gpu | Self::Ram => 52.,
            Self::Vram | Self::GpuTemp | Self::CpuTemp => 68.,
            _ => BarStyle::RATE_WIDTH,
        }
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarStyle {
    #[default]
    Gauges,
    Pulse,
    Network,
    Dashboard,
    Custom,
    Cores,
}
impl BarStyle {
    pub(crate) const RATE_WIDTH: f32 = 66.;
    pub(crate) fn value_columns(mask: u16) -> impl Iterator<Item = (Metric, Option<Metric>, f32)> {
        let mut metrics = Metric::ALL.into_iter().filter(move |m| mask & m.bit() != 0 && m.rate_label().is_none());
        let stacked = mask.count_ones() > 3;
        std::iter::from_fn(move || {
            let first = metrics.next()?;
            let second = if stacked { metrics.next() } else { None };
            let width = second.map_or(first.width(), |m| first.width().max(m.width()));
            Some((first, second, width))
        })
    }
    pub(crate) fn rate_columns(mask: u16) -> impl Iterator<Item = [Option<Metric>; 2]> {
        Metric::RATE_PAIRS.into_iter()
            .map(move |pair| pair.map(|m| (mask & m.bit() != 0).then_some(m)))
            .filter(|pair| pair.iter().any(Option::is_some))
    }
    /// 侧边停靠时占的高度：和横条同样的内容竖着排。
    pub(crate) fn side_height(self, mask: u16) -> f32 {
        match self {
            Self::Custom => {
                let values = Metric::ALL.into_iter().filter(|m| mask & m.bit() != 0 && m.rate_label().is_none()).count();
                (values + Self::rate_columns(mask).count()) as f32 * 23.
            }
            Self::Gauges => 90.,
            Self::Dashboard => 158.,
            Self::Cores | Self::Pulse => 46.,
            Self::Network => 34.,
        }
    }
    pub(crate) const ALL: [Self; 6] = [Self::Custom, Self::Gauges, Self::Cores, Self::Pulse, Self::Network, Self::Dashboard];
    pub(crate) fn width(self, mask: u16) -> f32 {
        match self {
            Self::Custom => Self::value_columns(mask).map(|(_, _, w)| w).sum::<f32>()
                + Self::rate_columns(mask).count() as f32 * Self::RATE_WIDTH,
            Self::Gauges => 146.,
            Self::Pulse => 78.,
            Self::Cores => 104.,
            Self::Network => 88.,
            Self::Dashboard => 308.,
        }
    }
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Gauges => "gauges",
            Self::Pulse => "pulse",
            Self::Network => "network",
            Self::Dashboard => "dashboard",
            Self::Custom => "custom",
            Self::Cores => "cores",
        }
    }
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Gauges => "三联环",
            Self::Pulse => "CPU 脉冲",
            Self::Network => "上下行",
            Self::Dashboard => "综合监测",
            Self::Custom => "自由搭配",
            Self::Cores => "核心点阵",
        }
    }
    /// 设置里样式卡片上的一句话概括。
    pub(crate) fn summary(self) -> &'static str {
        match self {
            Self::Gauges => "CPU、显卡、内存",
            Self::Pulse => "占用率与负载曲线",
            Self::Network => "下载与上传速度",
            Self::Dashboard => "负载、网速与磁盘",
            Self::Custom => "勾选想看的指标",
            Self::Cores => "每个逻辑处理器一列灯",
        }
    }
    pub(crate) fn parse(key: &str) -> Self {
        Self::ALL.into_iter().find(|v| v.key() == key).unwrap_or_default()
    }
}
/// 展开页：总览，以及五类硬件各自的详情页。
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    #[default]
    Overview,
    Cpu,
    Gpu,
    Memory,
    Disk,
    Network,
}
impl View {
    pub(crate) const ALL: [Self; 6] = [Self::Overview, Self::Cpu, Self::Gpu, Self::Memory, Self::Disk, Self::Network];
    /// 详情页（页签条里的五项）。
    pub(crate) const DETAILS: [Self; 5] = [Self::Cpu, Self::Gpu, Self::Memory, Self::Disk, Self::Network];
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Overview => "overview",
            Self::Cpu => "cpu",
            Self::Gpu => "gpu",
            Self::Memory => "memory",
            Self::Disk => "disk",
            Self::Network => "network",
        }
    }
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Overview => "总览",
            Self::Cpu => "CPU",
            Self::Gpu => "显卡",
            Self::Memory => "内存",
            Self::Disk => "磁盘",
            Self::Network => "网络",
        }
    }
    /// 旧版的「趋势 / 明细」等未知取值都回到总览。
    pub(crate) fn parse(key: &str) -> Self {
        Self::ALL.into_iter().find(|v| v.key() == key).unwrap_or_default()
    }
}

/// 功耗页里的两个视图。
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerView {
    #[default]
    System,
    Process,
}

impl PowerView {
    pub(crate) const ALL: [Self; 2] = [Self::System, Self::Process];
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Process => "process",
        }
    }
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::System => "系统功耗",
            Self::Process => "进程功耗",
        }
    }
    pub(crate) fn parse(key: &str) -> Self {
        Self::ALL.into_iter().find(|view| view.key() == key).unwrap_or_default()
    }
}

/// 电费币种。默认价格只给有公开预设的币种，其余币种沿用当前输入值。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PowerCurrency {
    #[default]
    Cny,
    Usd,
    Eur,
    Gbp,
    Aud,
    Inr,
    Brl,
    Chf,
}

impl PowerCurrency {
    pub(crate) const ALL: [Self; 8] = [
        Self::Cny,
        Self::Usd,
        Self::Eur,
        Self::Gbp,
        Self::Aud,
        Self::Inr,
        Self::Brl,
        Self::Chf,
    ];

    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Cny => "CNY",
            Self::Usd => "USD",
            Self::Eur => "EUR",
            Self::Gbp => "GBP",
            Self::Aud => "AUD",
            Self::Inr => "INR",
            Self::Brl => "BRL",
            Self::Chf => "CHF",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Cny => "人民币 CNY",
            Self::Usd => "美元 USD",
            Self::Eur => "欧元 EUR",
            Self::Gbp => "英镑 GBP",
            Self::Aud => "澳元 AUD",
            Self::Inr => "印度卢比 INR",
            Self::Brl => "巴西雷亚尔 BRL",
            Self::Chf => "瑞士法郎 CHF",
        }
    }

    pub(crate) fn symbol(self) -> &'static str {
        match self {
            Self::Cny => "¥",
            Self::Usd => "$",
            Self::Eur => "€",
            Self::Gbp => "£",
            Self::Aud => "A$",
            Self::Inr => "₹",
            Self::Brl => "R$",
            Self::Chf => "CHF",
        }
    }

    /// WattSeal 2026 年预设中的居民电价初始值，单位：当地货币/kWh。
    pub(crate) fn default_price(self) -> f64 {
        match self {
            Self::Cny => 0.51,
            Self::Usd => 0.19,
            Self::Eur => 0.35,
            Self::Gbp => 0.30,
            Self::Aud => 0.36,
            Self::Inr => 7.33,
            Self::Brl => 2.37,
            Self::Chf => 0.30,
        }
    }

    pub(crate) fn parse(key: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|currency| currency.key().eq_ignore_ascii_case(key))
            .unwrap_or_default()
    }
}

/// 系统功耗总计的来源。`Components` 是已知部件相加，不是墙插或平台总功率。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PowerSource {
    #[default]
    None,
    /// EMI 的 PSYS 平台功耗。
    Platform,
    /// 笔记本电池放电功率。
    Battery,
    /// CPU、GPU、内存、磁盘、网络相加。
    Components,
}

impl PowerSource {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::None => "无数据",
            Self::Platform => "平台实测",
            Self::Battery => "电池放电",
            Self::Components => "部件（估）",
        }
    }
}

/// 一个程序（同名进程合并）在最近一秒的处理器占用和私有内存。
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Process {
    pub name: String,
    pub cpu: f32,
    /// 逐进程 GPU 引擎占用；没有 PDH 计数器时为 0。
    pub gpu: f32,
    pub memory: u64,
    /// 最近一秒的读写字节数（文件、管道等全部读写，不只磁盘）。
    pub io: f32,
    /// 按系统 CPU/GPU 占用分摊后的估算功耗。
    pub power: Option<f32>,
    /// 同名进程里内存最多的那个进程号，用来找程序文件取图标。
    pub pid: usize,
    /// 程序图标（32 px），取不到时为空，界面画首字母。
    pub icon: Option<std::sync::Arc<eframe::egui::ColorImage>>,
}
/// 一个本地固定磁盘分区的容量。
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Volume {
    pub letter: char,
    pub used: u64,
    pub total: u64,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Reading {
    pub cpu: Option<f32>,
    pub gpu: Option<f32>,
    pub memory: Option<(u64, u64)>,
    pub gpu_name: String,
    pub gpu_temp: Option<f32>,
    pub cpu_temp: Option<f32>,
    pub video_memory: Option<(u64, u64)>,
    /// 共享显存（显卡借用的系统内存）的已用和上限；核显主要用它。
    pub shared_memory: Option<(u64, u64)>,
    /// 各类显卡引擎（3D、视频解码……）的占用率，同类取最忙的那个。
    pub gpu_engines: Vec<(&'static str, f32)>,
    pub network: [Option<f32>; 2],
    pub disk: [Option<f32>; 2],
    /// 处理器时间里内核态所占的百分比（相对全部逻辑处理器）。
    pub cpu_kernel: Option<f32>,
    /// 每个逻辑处理器的占用率。
    pub cores: Vec<f32>,
    pub cpu_mhz: Option<f32>,
    /// 内存构成：系统缓存与内核常驻（非分页池）字节数。
    pub memory_cache: Option<u64>,
    pub memory_kernel: Option<u64>,
    /// 真正空着的内存（空闲 + 已清零页）。可用 = 备用缓存 + 它。
    pub memory_free: Option<u64>,
    /// 磁盘活动时间百分比。
    pub disk_active: Option<f32>,
    /// 当前网卡的链路速率（比特每秒）与网卡启用以来的累计收发字节。
    pub link_speed: Option<u64>,
    pub net_total: Option<[u64; 2]>,
    /// 处理器封装功耗、显卡功耗与总功耗，单位 W。
    pub power_cpu: Option<f32>,
    pub power_gpu: Option<f32>,
    /// 内存功耗：Windows 上优先使用 RAPL DRAM 实测值，没有传感器时按固定 5 W 估算。
    pub power_ram: Option<f32>,
    /// 内存功耗是否为固定估算值。
    pub power_ram_estimated: bool,
    /// 磁盘和网卡功耗按吞吐估算。
    pub power_disk: Option<f32>,
    pub power_network: Option<f32>,
    /// 平台总功耗减去已知部件后的剩余；只有总计来自 PSYS 或电池时才有。
    pub power_other: Option<f32>,
    pub power_total: Option<f32>,
    pub power_total_source: PowerSource,
    /// 逐进程 GPU 计数器是否可用；不可用时界面显示 —，不能把缺失当成 0%。
    pub process_gpu_available: bool,
    /// 全部程序分摊到的功耗之和。
    pub process_power_sum: Option<f32>,
    /// 展开页打开时才统计的程序排行。
    pub by_cpu: Vec<Process>,
    pub by_memory: Vec<Process>,
    pub by_io: Vec<Process>,
    pub by_power: Vec<Process>,
    pub volumes: Vec<Volume>,
}
/// 详情列表最多列几名程序：总览只看前四，CPU、内存详情可以滚动看完这些。
pub(crate) const LIST_LEN: usize = 10;
/// 程序功耗：先按系统 CPU/GPU 占用把计算功耗分给程序，再按计算功耗占总功耗的
/// 比例放大到整机口径。系统总计是已知部件相加时，结果仍是估算。
pub(crate) fn process_power(
    cpu_w: Option<f32>,
    gpu_w: Option<f32>,
    total_w: Option<f32>,
    system_cpu: Option<f32>,
    system_gpu: Option<f32>,
    process_cpu: f32,
    process_gpu: f32,
) -> Option<f32> {
    let cpu_w = cpu_w.filter(|w| w.is_finite() && *w >= 0.);
    let gpu_w = gpu_w.filter(|w| w.is_finite() && *w >= 0.);
    let compute = cpu_w.unwrap_or(0.) + gpu_w.unwrap_or(0.);
    let total = total_w.filter(|w| w.is_finite() && *w >= 0.)?;
    if compute <= 0. || total <= 0. {
        return Some(0.);
    }
    let cpu_share = system_cpu
        .filter(|v| v.is_finite() && *v > 0.)
        .map_or(0., |system| (process_cpu / system).clamp(0., 1.));
    let gpu_share = system_gpu
        .filter(|v| v.is_finite() && *v > 0.)
        .map_or(0., |system| (process_gpu / system).clamp(0., 1.));
    let energy = (cpu_share * cpu_w.unwrap_or(0.) + gpu_share * gpu_w.unwrap_or(0.)).min(compute);
    Some((energy / compute * total).clamp(0., total))
}

/// 按相邻采样的时间差累计电量；暂停或断档超过 5 秒时不把缺口算进去。
/// 返回本次计入的 Wh，供每日累计同步记账。
#[cfg(windows)]
fn add_energy_sample(
    total_wh: &mut f64,
    estimated: &mut bool,
    watts: Option<f32>,
    source: PowerSource,
    elapsed: Duration,
) -> f64 {
    if elapsed.is_zero() || elapsed > Duration::from_secs(5) {
        return 0.0;
    }
    let Some(watts) = watts.filter(|watts| watts.is_finite() && *watts > 0.) else {
        return 0.0;
    };
    let wh = f64::from(watts) * elapsed.as_secs_f64() / 3600.;
    *total_wh += wh;
    *estimated |= source == PowerSource::Components;
    wh
}

impl Reading {
    /// 程序排行、内存构成和分区只在展开页显示时才统计。岛收起后、或刚展开还没算出新一轮时，
    /// 沿用上一次的结果，展开时列表直接就在，下一秒再换成新的，不会每次从空白加载。
    pub fn keep_lists(&mut self, previous: Reading) {
        if self.by_memory.is_empty() {
            self.by_memory = previous.by_memory;
            self.by_cpu = previous.by_cpu;
            self.by_io = previous.by_io;
            self.by_power = previous.by_power;
            self.process_gpu_available = previous.process_gpu_available;
            self.process_power_sum = self.process_power_sum.or(previous.process_power_sum);
            self.memory_cache = self.memory_cache.or(previous.memory_cache);
            self.memory_kernel = self.memory_kernel.or(previous.memory_kernel);
            if self.volumes.is_empty() {
                self.volumes = previous.volumes;
            }
        } else if self.by_cpu.is_empty() && self.by_io.is_empty() {
            // 刚开始统计的第一秒只有内存，CPU 和读写要两次采样才算得出。
            self.by_cpu = previous.by_cpu;
            self.by_io = previous.by_io;
            self.by_power = previous.by_power;
            self.process_gpu_available |= previous.process_gpu_available;
            self.process_power_sum = self.process_power_sum.or(previous.process_power_sum);
        }
    }

    pub fn ram(&self) -> Option<f32> {
        self.memory
            .filter(|&(_, total)| total > 0)
            .map(|(used, total)| 100. * used as f32 / total as f32)
    }
}

#[derive(Default)]
pub(crate) struct DailyEnergy {
    days: BTreeMap<NaiveDate, f64>,
    estimated: BTreeSet<NaiveDate>,
    loaded: bool,
    dirty: bool,
    saved_at: Option<Instant>,
}

const DAILY_FILE: &str = "power-daily.txt";
const DAILY_KEEP_DAYS: i64 = 400;
const DAILY_SAVE_INTERVAL: Duration = Duration::from_secs(30);

impl DailyEnergy {
    fn load_from(path: &std::path::Path) -> Self {
        let mut daily = Self { loaded: true, ..Default::default() };
        for (key, value) in crate::model::read_kv(path) {
            let (key, estimated) = match key.strip_suffix(".est") {
                Some(key) => (key, true),
                None => (key.as_str(), false),
            };
            let Ok(date) = NaiveDate::parse_from_str(key, "%Y-%m-%d") else { continue };
            if estimated {
                if value == "1" {
                    daily.estimated.insert(date);
                }
                continue;
            }
            let Ok(wh) = value.parse::<f64>() else { continue };
            if wh.is_finite() && wh >= 0.0 {
                *daily.days.entry(date).or_default() += wh;
            }
        }
        daily
    }

    pub(crate) fn ensure_loaded(&mut self) {
        if self.loaded {
            return;
        }
        *self = Self::load_from(&crate::model::config_dir().join(DAILY_FILE));
    }

    fn add(&mut self, date: NaiveDate, wh: f64, estimated: bool) {
        if !wh.is_finite() || wh <= 0.0 {
            return;
        }
        self.ensure_loaded();
        *self.days.entry(date).or_default() += wh;
        if estimated {
            self.estimated.insert(date);
        }
        self.dirty = true;
        let cutoff = date - chrono::Duration::days(DAILY_KEEP_DAYS);
        while let Some((&oldest, _)) = self.days.first_key_value() {
            if oldest >= cutoff {
                break;
            }
            self.days.remove(&oldest);
            self.estimated.remove(&oldest);
        }
    }

    pub(crate) fn today(&self) -> f64 {
        self.days.get(&Local::now().date_naive()).copied().unwrap_or(0.0)
    }

    pub(crate) fn today_estimated(&self) -> bool {
        self.estimated.contains(&Local::now().date_naive())
    }

    pub(crate) fn day(&self, date: NaiveDate) -> f64 {
        self.days.get(&date).copied().unwrap_or(0.0)
    }

    /// 最早一条记录的日期；还没有记录时为 None。
    pub(crate) fn first(&self) -> Option<NaiveDate> {
        self.days.keys().next().copied()
    }

    /// 指定月份的 Wh 合计。
    pub(crate) fn month_total(&self, month: NaiveDate) -> f64 {
        let first = NaiveDate::from_ymd_opt(month.year(), month.month(), 1).expect("月初");
        let next = first.checked_add_months(chrono::Months::new(1)).expect("下月 1 号");
        (0..next.signed_duration_since(first).num_days())
            .map(|offset| self.day(first + chrono::Duration::days(offset)))
            .sum()
    }

    /// 当月从 1 号到月末的 Wh；没有记录的日子补 0，未来日期也留空位。
    pub(crate) fn month(&self) -> Vec<(NaiveDate, f64)> {
        let today = Local::now().date_naive();
        let first = NaiveDate::from_ymd_opt(today.year(), today.month(), 1).expect("当月 1 号");
        let next = if today.month() == 12 {
            NaiveDate::from_ymd_opt(today.year() + 1, 1, 1)
        } else {
            NaiveDate::from_ymd_opt(today.year(), today.month() + 1, 1)
        }
        .expect("下月 1 号");
        (0..next.signed_duration_since(first).num_days())
            .map(|offset| {
                let date = first + chrono::Duration::days(offset);
                (date, self.day(date))
            })
            .collect()
    }

    fn save_to(&mut self, path: &std::path::Path, force: bool) {
        if !self.loaded || !self.dirty {
            return;
        }
        if !force && self.saved_at.is_some_and(|at| at.elapsed() < DAILY_SAVE_INTERVAL) {
            return;
        }
        self.saved_at = Some(Instant::now());
        self.estimated.retain(|date| self.days.contains_key(date));
        let mut pairs: Vec<(String, String)> = self
            .days
            .iter()
            .map(|(date, wh)| (date.format("%Y-%m-%d").to_string(), format!("{wh:.6}")))
            .collect();
        pairs.extend(
            self.estimated
                .iter()
                .map(|date| (format!("{}.est", date.format("%Y-%m-%d")), "1".to_string())),
        );
        if crate::model::write_kv(path, &pairs).is_ok() {
            self.dirty = false;
        }
    }

    fn save(&mut self, force: bool) {
        self.save_to(&crate::model::config_dir().join(DAILY_FILE), force);
    }
}

#[derive(Default)]
pub(crate) struct Monitor {
    pub latest: Reading,
    pub history: VecDeque<(Instant, Reading)>,
    /// 本次运行累计电量（Wh）；模块关闭期间不计入。
    pub energy_wh: f64,
    /// 累计值里是否混入了已知部件估算。
    pub energy_estimated: bool,
    /// 跨重启的每日累计电量。
    pub daily: DailyEnergy,
    energy_at: Option<Instant>,
    /// 岛内正在看的页面；切到别的页面或点常驻指标时清空，下次展开回到设置里选的页面。
    pub view: Option<View>,
    /// 最近看过的详情页，退回总览的过渡里继续画它。
    pub last_detail: View,
    /// CPU、内存详情的程序列表滚过了几名；`list_view` 记着是哪一页的，换页时回到顶部。
    pub list_first: usize,
    pub list_view: View,
    #[cfg(windows)]
    worker: Option<Worker>,
}

#[cfg(windows)]
struct Worker {
    stop: std::sync::mpsc::Sender<()>,
    visible: std::sync::Arc<std::sync::atomic::AtomicBool>,
    detail: std::sync::Arc<std::sync::atomic::AtomicBool>,
    samples: std::sync::Arc<std::sync::Mutex<VecDeque<(Instant, Reading)>>>,
}
#[cfg(windows)]
impl Worker {
    fn start(ctx: egui::Context, visible: bool) -> Self {
        use std::sync::{
            atomic::{AtomicBool, Ordering},
            mpsc, Arc, Mutex,
        };
        let (stop, stopped) = mpsc::channel();
        let samples = Arc::new(Mutex::new(VecDeque::with_capacity(60)));
        let output = Arc::clone(&samples);
        let visible = Arc::new(AtomicBool::new(visible));
        let repaint = Arc::clone(&visible);
        let detail = Arc::new(AtomicBool::new(false));
        let wants_detail = Arc::clone(&detail);
        std::thread::spawn(move || {
            let mut sampler = windows::Sampler::default();
            loop {
                let at = Instant::now();
                let reading = sampler.read(at, wants_detail.load(Ordering::Relaxed));
                {
                    let mut queue = output.lock().unwrap();
                    if queue.len() == 60 {
                        queue.pop_front();
                    }
                    queue.push_back((at, reading));
                }
                if repaint.load(Ordering::Relaxed) {
                    ctx.request_repaint();
                }
                let wait = Duration::from_secs(1).saturating_sub(at.elapsed());
                if !matches!(stopped.recv_timeout(wait), Err(mpsc::RecvTimeoutError::Timeout)) {
                    break;
                }
            }
        });
        Self { stop, visible, detail, samples }
    }
}
#[cfg(windows)]
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.stop.send(());
    }
}

impl Monitor {
    /// `detail`：展开页正在显示，需要逐核、程序排行等较重的统计。
    pub fn tick(&mut self, enabled: bool, visible: bool, detail: bool, ctx: &egui::Context) {
        #[cfg(windows)]
        {
            if !enabled {
                if self.worker.take().is_some() {
                    self.latest = Reading::default();
                    self.history.clear();
                }
                self.energy_at = None;
                self.daily.save(true);
                return;
            }
            let worker = self.worker.get_or_insert_with(|| Worker::start(ctx.clone(), visible));
            worker.visible.store(visible, std::sync::atomic::Ordering::Relaxed);
            worker.detail.store(detail, std::sync::atomic::Ordering::Relaxed);
            self.daily.ensure_loaded();
            let mut queue = worker.samples.lock().unwrap();
            let Some((_, last)) = queue.back() else {
                return;
            };
            let today = Local::now().date_naive();
            let previous = std::mem::replace(&mut self.latest, last.clone());
            self.latest.keep_lists(previous);
            let now = Instant::now();
            let mut previous_at = self.energy_at;
            for (at, reading) in queue.drain(..) {
                if let Some(previous_at) = previous_at {
                    let added = add_energy_sample(
                        &mut self.energy_wh,
                        &mut self.energy_estimated,
                        reading.power_total,
                        reading.power_total_source,
                        at.saturating_duration_since(previous_at),
                    );
                    self.daily.add(today, added, reading.power_total_source == PowerSource::Components);
                }
                previous_at = Some(at);
                self.history.push_back((at, reading));
            }
            self.energy_at = previous_at;
            self.daily.save(false);
            while self
                .history
                .front()
                .is_some_and(|(at, _)| self.history.len() > 60 || now.duration_since(*at) >= Duration::from_secs(60))
            {
                self.history.pop_front();
            }
        }
        #[cfg(not(windows))]
        let _ = (enabled, visible, detail, ctx);
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        self.daily.save(true);
    }
}

#[cfg(all(windows, test))]
mod tests {
    use super::*;
    use ::windows::Win32::{
        Foundation::FILETIME,
        System::Threading::{GetCurrentProcess, GetProcessTimes},
    };

    fn cpu_seconds() -> f64 {
        let (mut created, mut ended, mut kernel, mut user) = Default::default();
        unsafe { GetProcessTimes(GetCurrentProcess(), &mut created, &mut ended, &mut kernel, &mut user) }.unwrap();
        let ticks = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
        (ticks(kernel) + ticks(user)) as f64 / 1e7
    }

    #[test]
    fn collapsed_readings_keep_the_last_program_lists() {
        let program = |name: &str| Process { name: name.into(), cpu: 1., memory: 1, ..Default::default() };
        let open = Reading { by_cpu: vec![program("a")], by_memory: vec![program("b")], process_power_sum: Some(7.), memory_cache: Some(5), ..Default::default() };
        let mut collapsed = Reading::default();
        collapsed.keep_lists(open.clone());
        assert_eq!(
            (collapsed.by_cpu.clone(), collapsed.by_memory.clone(), collapsed.process_power_sum, collapsed.memory_cache),
            (open.by_cpu.clone(), open.by_memory.clone(), Some(7.), Some(5))
        );
        let mut warming = Reading { by_memory: vec![program("c")], ..Default::default() };
        warming.keep_lists(open.clone());
        assert_eq!((warming.by_memory[0].name.as_str(), warming.by_cpu.clone()), ("c", open.by_cpu.clone()));
        let mut fresh = Reading { by_memory: vec![program("c")], by_cpu: vec![program("d")], ..Default::default() };
        fresh.keep_lists(open);
        assert_eq!(fresh.by_cpu[0].name, "d");
    }

    #[test]
    fn power_view_has_two_named_modes() {
        assert_eq!(PowerView::ALL.len(), 2);
        assert_eq!(PowerView::System.label(), "系统功耗");
        assert_eq!(PowerView::Process.label(), "进程功耗");
        for view in PowerView::ALL {
            assert_eq!(PowerView::parse(view.key()), view);
        }
        assert_eq!(PowerView::parse("unknown"), PowerView::System);
    }

    #[test]
    fn power_currency_round_trips_and_has_a_default_price() {
        for currency in PowerCurrency::ALL {
            assert_eq!(PowerCurrency::parse(currency.key()), currency);
            assert!(currency.default_price() > 0.);
        }
        assert_eq!(PowerCurrency::default(), PowerCurrency::Cny);
        assert_eq!(PowerCurrency::parse("unknown"), PowerCurrency::Cny);
    }

    #[test]
    fn energy_accumulates_only_short_sampling_gaps() {
        let mut wh = 0.;
        let mut estimated = false;
        let added = add_energy_sample(&mut wh, &mut estimated, Some(60.), PowerSource::Platform, Duration::from_secs(1));
        assert!((added - 60. / 3600.).abs() < 1e-9);
        assert!((wh - 60. / 3600.).abs() < 1e-9);
        assert!(!estimated);

        add_energy_sample(&mut wh, &mut estimated, Some(60.), PowerSource::Components, Duration::from_secs(1));
        assert!((wh - 120. / 3600.).abs() < 1e-9);
        assert!(estimated);

        let before = wh;
        assert_eq!(add_energy_sample(&mut wh, &mut estimated, Some(60.), PowerSource::Platform, Duration::from_secs(6)), 0.);
        assert_eq!(add_energy_sample(&mut wh, &mut estimated, None, PowerSource::Platform, Duration::from_secs(1)), 0.);
        assert_eq!(wh, before);
    }

    #[test]
    fn daily_energy_round_trips() {
        let path = std::env::temp_dir().join(format!("daozai-power-daily-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut daily = DailyEnergy::load_from(&path);
        let day = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        daily.add(day, 100., false);
        daily.add(day, 50., true);
        daily.add(day + chrono::Duration::days(1), 25., false);
        assert_eq!(daily.days.get(&day), Some(&150.));
        assert!(daily.estimated.contains(&day));
        daily.save_to(&path, true);
        let loaded = DailyEnergy::load_from(&path);
        assert_eq!(loaded.days, daily.days);
        assert_eq!(loaded.estimated, daily.estimated);
        let month = loaded.month();
        assert!(month.len() >= 28);
        assert_eq!(month[0].0.format("%d").to_string(), "01");
        assert!(month.iter().any(|(date, _)| *date == Local::now().date_naive()));
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn process_power_is_shared_from_cpu_and_gpu() {
        assert_eq!(
            process_power(Some(40.), Some(20.), Some(100.), Some(50.), Some(100.), 25., 50.),
            Some(50.)
        );
        assert_eq!(
            process_power(Some(40.), None, Some(100.), Some(50.), None, 25., 0.),
            Some(50.)
        );
        assert_eq!(
            process_power(Some(40.), Some(20.), Some(100.), Some(50.), Some(100.), 80., 200.),
            Some(100.)
        );
        assert_eq!(process_power(Some(40.), Some(20.), None, Some(50.), Some(100.), 25., 50.), None);
        assert_eq!(process_power(None, None, Some(100.), Some(50.), None, 25., 0.), Some(0.));
        assert_eq!(process_power(Some(40.), None, Some(0.), Some(50.), None, 25., 0.), Some(0.));
    }

    #[test]
    #[ignore = "单独运行以测量实际系统采样的 CPU 时间"]
    fn continuous_sampling_cost() {
        let ctx = egui::Context::default();
        let mut monitor = Monitor::default();
        monitor.tick(true, false, false, &ctx);
        std::thread::sleep(Duration::from_secs(3));
        monitor.tick(true, false, false, &ctx);
        let wall = Instant::now();
        let cpu = cpu_seconds();
        std::thread::sleep(Duration::from_secs(45));
        monitor.tick(true, true, true, &ctx);
        let elapsed = wall.elapsed().as_secs_f64();
        let used = cpu_seconds() - cpu;
        let count = monitor.history.iter().filter(|(t, _)| *t >= wall).count();
        println!(
            "elapsed={elapsed:.3} cpu_seconds={used:.4} one_core_pct={:.3} samples={count}",
            100. * used / elapsed
        );
        assert!((43..=46).contains(&count));
        assert!(monitor.latest.cpu.is_some() && monitor.latest.memory.is_some());
    }
}
