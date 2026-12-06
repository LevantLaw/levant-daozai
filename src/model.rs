//! 持久化与状态模型。
//!
//! 文件布局与原工具同名同结构（原工具字符串中可见的路径与键名），但默认目录
//! 用独立的 `%APPDATA%\Daozai`，避免与原工具的 `%APPDATA%\Nusa` 互相覆盖：
//!   %APPDATA%\Daozai\settings.txt   -> pet=0/1, browser_minimal=0/1
//!   %APPDATA%\Daozai\todo.txt
//!   %APPDATA%\Daozai\water.txt      -> bottle=<ml> / goal=<ml> / start=YYYY-MM-DD
//!   %APPDATA%\Daozai\shelf.txt      -> 置物清单（每行一个绝对路径）
//!   %APPDATA%\Daozai\power-daily.txt -> YYYY-MM-DD=<Wh>（每日累计电量）
//!
//! 设置环境变量 `DAOZAI_DATA_DIR` 可把以上目录整体改到别处（用于与已安装的
//! 原工具并存、或跑测试时不碰真实数据）。

use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WechatWakeMethod {
    #[default]
    Tray,
    Shortcut,
}

impl WechatWakeMethod {
    fn key(self) -> &'static str {
        match self {
            Self::Tray => "tray",
            Self::Shortcut => "shortcut",
        }
    }

    fn parse(value: &str) -> Self {
        if value == "shortcut" { Self::Shortcut } else { Self::Tray }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WechatWakeShortcut {
    pub(crate) modifiers: u8,
    pub(crate) key: u16,
}

impl WechatWakeShortcut {
    pub(crate) const ALT: u8 = 1;
    pub(crate) const CTRL: u8 = 2;
    pub(crate) const SHIFT: u8 = 4;

    pub(crate) fn parse(value: &str) -> Option<Self> {
        let mut parts = value.split(['+', '＋']).map(str::trim);
        let key = parts.next_back()?.to_ascii_uppercase();
        let key = match key.as_bytes() {
            [key @ (b'A'..=b'Z' | b'0'..=b'9')] => u16::from(*key),
            _ => 0x6f + key.strip_prefix('F')?.parse::<u16>().ok().filter(|key| (1..=12).contains(key))?,
        };
        let mut modifiers = 0;
        for part in parts {
            let modifier = match part.to_ascii_lowercase().as_str() {
                "alt" => Self::ALT,
                "ctrl" | "control" => Self::CTRL,
                "shift" => Self::SHIFT,
                _ => return None,
            };
            if modifiers & modifier != 0 {
                return None;
            }
            modifiers |= modifier;
        }
        // Alt+F4 由 Windows 用来关闭当前窗口。
        (modifiers != 0 && !(modifiers & Self::ALT != 0 && key == 0x73))
            .then_some(Self { modifiers, key })
    }
}

fn env_dir(key: &str) -> PathBuf {
    PathBuf::from(std::env::var(key).unwrap_or_else(|_| ".".into()))
}

pub fn config_dir() -> PathBuf {
    if let Ok(root) = std::env::var("DAOZAI_DATA_DIR") {
        return PathBuf::from(root);
    }
    env_dir("APPDATA").join("Daozai")
}

// ---------- 画布与岛体几何（逻辑点） ----------
pub const PW: f32 = 419.0; // 展开面板宽
pub const PH: f32 = 140.0; // 展开面板内容高（不含顶部状态行）
pub const BAR_H: f32 = 30.0; // 收起药丸高
pub const WIN_W: f32 = 640.0; // 窗口（透明画布）
pub const CANVAS_W: f32 = WIN_W + 320.0; // 保留右侧通知及阴影的完整空间，原岛仍按 WIN_W 定位。
pub const WIN_H: f32 = 300.0;
/// 侧边停靠时的透明画布（窗口）大小，逻辑点。
pub const SIDE_W: f32 = 500.0;
pub const SIDE_H: f32 = 600.0;
/// 收起时竖向胶囊的厚度。
pub const SIDE_BAR_W: f32 = 36.0;
/// 岛体中心能离开屏幕竖直中线的预留：展开面板（最高约 294）与肩部、阴影留在屏幕内。
pub const SIDE_HALF_EXTENT: f32 = 150.0;

pub(crate) fn read_kv(path: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if let Ok(text) = fs::read_to_string(path) {
        for line in text.trim_start_matches('\u{feff}').lines() {
            if let Some((k, v)) = line.split_once('=') {
                out.push((k.trim().to_string(), v.trim().to_string()));
            }
        }
    }
    out
}

pub(crate) fn write_kv(path: &Path, pairs: &[(String, String)]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let body: String = pairs
        .iter()
        .map(|(k, v)| format!("{k}={v}\n"))
        .collect();
    atomic_write(path, body.as_bytes())
}

pub(crate) fn load_health_pending()->[bool;2] {
    let mut pending=[false;2];
    for (key,value) in read_kv(&config_dir().join("health-pending.txt")) {
        match key.as_str() {"water"=>pending[0]=value=="1","sit"=>pending[1]=value=="1",_=>{}}
    }
    pending
}

pub(crate) fn save_health_pending(pending:[bool;2]) {
    let _=write_kv(&config_dir().join("health-pending.txt"),&[
        ("water".into(),u8::from(pending[0]).to_string()),
        ("sit".into(),u8::from(pending[1]).to_string()),
    ]);
}

pub(crate) fn atomic_write(path:&Path,body:&[u8])->std::io::Result<()> {
    use std::io::Write;
    use std::sync::atomic::{AtomicU64,Ordering};
    static SERIAL:AtomicU64=AtomicU64::new(0);
    let (tmp,mut file)=loop {
        let mut name=path.file_name().ok_or_else(||std::io::Error::other("缺少文件名"))?.to_os_string();
        name.push(format!(".{}-{}.tmp",std::process::id(),SERIAL.fetch_add(1,Ordering::Relaxed)));
        let tmp=path.with_file_name(name);
        match fs::OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(file)=>break (tmp,file),
            Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>continue,
            Err(e)=>return Err(e),
        }
    };
    let result=file.write_all(body).and_then(|_|file.sync_all());
    drop(file);
    let result=result.and_then(|_|replace_file(&tmp,path));
    if result.is_err(){let _=fs::remove_file(&tmp);}
    result
}

fn replace_file(tmp:&Path,path:&Path)->std::io::Result<()> {
    let result=fs::rename(tmp,path);
    #[cfg(windows)]
    if result.as_ref().is_err_and(|e|e.kind()==std::io::ErrorKind::CrossesDevices) {
        use std::os::windows::ffi::OsStrExt;
        use windows::core::PCWSTR;
        use windows::Win32::Storage::FileSystem::{MoveFileExW,MOVEFILE_COPY_ALLOWED,MOVEFILE_REPLACE_EXISTING,MOVEFILE_WRITE_THROUGH};
        // Windows 目录映射可能将同目录替换报告为跨卷，交给系统复制并替换。
        let source:Vec<u16>=tmp.as_os_str().encode_wide().chain(Some(0)).collect();
        let target:Vec<u16>=path.as_os_str().encode_wide().chain(Some(0)).collect();
        return unsafe{MoveFileExW(PCWSTR(source.as_ptr()),PCWSTR(target.as_ptr()),MOVEFILE_REPLACE_EXISTING|MOVEFILE_COPY_ALLOWED|MOVEFILE_WRITE_THROUGH)}.map_err(std::io::Error::other);
    }
    result
}

/// 岛体配色皮肤（与形状独立，可任意组合）。
/// - 经典：纯黑；奶油：暖白底深棕字、橙色强调（参考 Oyen）；
/// - 毛玻璃·浅 / 毛玻璃·深：系统实时模糊 + 浅色或深色玻璃。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Skin {
    #[default]
    Classic,
    Cream,
    GlassLight,
    GlassDark,
    Fluid,
}

impl Skin {
    pub const ALL: [Skin; 5] = [Skin::Classic, Skin::Cream, Skin::GlassLight, Skin::GlassDark, Skin::Fluid];
    pub fn key(self) -> &'static str {
        match self { Self::Classic => "classic", Self::Fluid => "fluid", Self::Cream => "cream", Self::GlassLight => "glass_light", Self::GlassDark => "glass" }
    }
    pub fn parse(value: &str) -> Self {
        match value { "fluid" => Self::Fluid, "cream" => Self::Cream, "glass_light" => Self::GlassLight, "glass" | "glass_dark" => Self::GlassDark, _ => Self::Classic }
    }
    pub fn label(self) -> &'static str {
        match self { Self::Classic => "经典", Self::Fluid => "悬浮云", Self::Cream => "奶油", Self::GlassLight => "毛玻璃·浅", Self::GlassDark => "毛玻璃·深" }
    }
    pub fn description(self) -> &'static str {
        match self {
            Self::Classic => "纯黑岛体，与屏幕刘海融为一体，资源占用最低。",
            Self::Fluid => "半透明灰底随音乐封面换色，光晕跟随鼠标，播放进度带有渐隐光尾。皮肤作者：啵（@hanhb123）。",
            Self::Cream => "暖白底色配深棕文字和橙色强调，柔和明亮。",
            Self::GlassLight => "浅色磨砂玻璃，透出身后桌面的颜色，文字为深色；按背景明暗自动调整，保证清晰。",
            Self::GlassDark => "深色磨砂玻璃，透出身后桌面的颜色，文字为白色；按背景明暗自动调整，保证清晰。",
        }
    }
    pub fn is_glass(self) -> bool { matches!(self, Self::GlassLight | Self::GlassDark) }
}

/// 岛体形状：贴着屏幕顶边的刘海，或悬浮在顶边下方的胶囊。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IslandShape {
    #[default]
    Notch,
    Pill,
}

impl IslandShape {
    pub const ALL: [IslandShape; 2] = [IslandShape::Notch, IslandShape::Pill];
    pub fn key(self) -> &'static str {
        match self { Self::Notch => "notch", Self::Pill => "pill" }
    }
    pub fn parse(value: &str) -> Self {
        match value { "pill" => Self::Pill, _ => Self::Notch }
    }
    pub fn label(self) -> &'static str {
        match self { Self::Notch => "刘海", Self::Pill => "胶囊" }
    }
    pub fn description(self) -> &'static str {
        match self {
            Self::Notch => "贴着屏幕顶边，顶部两侧向外柔和过渡，像屏幕刘海。",
            Self::Pill => "悬浮在屏幕顶边下方，四角圆润，收起时是完整的胶囊。",
        }
    }
}

/// 岛体停靠的屏幕边缘：上下为横向刘海 / 胶囊，左右两侧为竖向排列。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Dock {
    #[default]
    Top,
    Bottom,
    Left,
    Right,
}

impl Dock {
    pub const ALL: [Dock; 4] = [Dock::Top, Dock::Bottom, Dock::Left, Dock::Right];
    pub fn key(self) -> &'static str {
        match self { Self::Top => "top", Self::Bottom => "bottom", Self::Left => "left", Self::Right => "right" }
    }
    pub fn parse(value: &str) -> Self {
        match value { "bottom" => Self::Bottom, "left" => Self::Left, "right" => Self::Right, _ => Self::Top }
    }
    pub fn label(self) -> &'static str {
        match self { Self::Top => "顶部", Self::Bottom => "底部", Self::Left => "左侧", Self::Right => "右侧" }
    }
    pub fn is_side(self) -> bool { matches!(self, Self::Left | Self::Right) }
}

/// 顶部任务栏处理方式：不处理、下移避开，或保持在任务栏上方。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TopBarMode {
    #[default]
    Off,
    Avoid,
    OnTop,
}

/// 岛体大小（百分比）的范围与步进。
pub const ISLAND_SIZE_MIN: u32 = 80;
pub const ISLAND_SIZE_MAX: u32 = 140;
pub const ISLAND_SIZE_STEP: u32 = 5;
/// 水平位置：-100 = 最左，0 = 居中，100 = 最右（按可移动范围的百分比）。
pub const ISLAND_OFFSET_MAX: i32 = 100;

pub fn island_size_value(value: u32) -> u32 {
    let value = value.clamp(ISLAND_SIZE_MIN, ISLAND_SIZE_MAX);
    (value + ISLAND_SIZE_STEP / 2) / ISLAND_SIZE_STEP * ISLAND_SIZE_STEP
}

/// 收起时时钟旁常驻的日期：关闭、仅公历、仅农历，或公历加农历。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ResidentDate {
    #[default]
    Off,
    Gregorian,
    LunarOnly,
    Lunar,
}

impl ResidentDate {
    fn key(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Gregorian => "gregorian",
            Self::LunarOnly => "lunar-only",
            Self::Lunar => "lunar",
        }
    }

    fn parse(value: &str) -> Self {
        match value {
            "gregorian" => Self::Gregorian,
            "lunar-only" => Self::LunarOnly,
            "lunar" => Self::Lunar,
            _ => Self::Off,
        }
    }
}

/// 岛体展开、收起与悬停胀大的弹簧速度档位。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MotionSpeed {
    Slow,
    #[default]
    Normal,
    Fast,
}

impl MotionSpeed {
    pub fn parse(value: &str) -> Self {
        match value {
            "slow" => Self::Slow,
            "fast" => Self::Fast,
            _ => Self::Normal,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Slow => "slow",
            Self::Normal => "normal",
            Self::Fast => "fast",
        }
    }

    /// 刚度倍率；阻尼比保持不变。
    pub fn factor(self) -> f32 {
        match self {
            Self::Slow => 0.7,
            Self::Normal => 1.0,
            Self::Fast => 1.4,
        }
    }
}

/// 岛内提醒音；由外壳或平台层播放。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotificationSound { Silent, Complete, Reminder, Email, Sonar }

/// 窗口最大化避让：正在运行的应用候选。
#[derive(Clone, Debug)]
pub(crate) struct Candidate { pub path: String, pub name: String, pub title: String, pub browser: bool }

/// 比较两个应用路径是否指向同一程序（统一分隔符与大小写）。
pub(crate) fn same_app(a: &str, b: &str) -> bool {
    a.replace('/', "\\").to_lowercase() == b.replace('/', "\\").to_lowercase()
}

pub(crate) fn contains_app(apps: &[(String, String)], path: &str) -> bool {
    apps.iter().any(|(p, _)| same_app(p, path))
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub display_id: String,
    /// 岛体皮肤、毛玻璃是否使用系统模糊、大小百分比、水平位置。
    pub skin: Skin,
    pub island_shape: IslandShape,
    pub glass_blur: bool,
    pub island_size: u32,
    pub island_offset: i32,
    /// OLED 像素偏移：岛体收起静止时沿停靠边缓慢移动几个像素，减轻 OLED 静态显示留下的痕迹。
    /// 默认关闭，开启后也不改动 `island_offset`。
    pub oled_shift: bool,
    /// 停靠边缘；左右停靠时 `island_offset` 表示上下位置。
    pub dock: Dock,
    pub settings_theme: crate::island::settings_theme::SettingsTheme,
    pub pet: bool,
    pub browser_minimal: bool,
    pub avoid_browsers: bool,
    pub avoid_apps: Vec<(String,String)>,
    pub visible_pages: [bool; 14],
    /// 设置左栏隐藏入口的页面；只在模块关闭时为真。
    pub hidden_settings_pages: [bool; 14],
    pub page_order: [usize; 14],
    pub show_clock: bool,
    pub resident_date: ResidentDate,
    pub show_battery: bool,
    pub show_weather: bool,
    /// 系统性能常驻指标的开关、样式、自由搭配指标与展开页起始视图。
    pub show_performance: bool,
    pub performance_bar: crate::performance::BarStyle,
    pub performance_metrics: u16,
    pub performance_view: crate::performance::View,
    pub power_view: crate::performance::PowerView,
    pub power_currency: crate::performance::PowerCurrency,
    pub power_price_per_kwh: f64,
    pub show_music: bool,
    pub show_focus: bool,
    /// 事件容器成员：只在数据变化时短暂出现，不再常驻。
    pub tray_weather: bool,
    pub tray_quota: bool,
    pub tray_focus: bool,
    pub tray_mail: bool,
    pub tray_health: bool,
    pub tray_shelf: bool,
    pub tray_todo: bool,
    pub tray_calendar: bool,
    pub tray_music: bool,
    pub tray_battery: bool,
    /// 事件容器成员的显示顺序；空表示默认顺序。
    pub tray_order: Vec<usize>,
    /// 页面徽标：邮箱未读、健康提醒、待办到期、置物架拖入、日程提醒、勿扰模式。
    pub show_mail: bool,
    pub show_health: bool,
    pub show_todo: bool,
    pub show_shelf: bool,
    pub show_calendar: bool,
    pub show_dnd: bool,
    pub clock_12h: bool,
    pub clock_period: u8,
    pub clock_seconds: bool,
    pub resident_order: Vec<usize>,
    /// 系统状态提醒按类别独立开关。
    pub hud_volume: bool,
    pub hud_power: bool,
    pub hud_network: bool,
    pub hud_keyboard: bool,
    pub bluetooth_notifications: bool,
    pub read_notifications:bool,
    pub wechat_notifications:bool,
    pub wecom_notifications:bool,
    pub feishu_notifications:bool,
    pub dingtalk_notifications:bool,
    /// 微信缩在托盘时，点提醒可唤起微信（默认关闭）。
    pub wechat_tray_open:bool,
    pub wechat_wake_method: WechatWakeMethod,
    pub wechat_wake_shortcut: String,
    /// QQ 的 Windows 通知提醒；需要先连接 Windows 通知监听。
    pub qq_notifications:bool,
    pub notification_preview:bool,
    pub notifications: bool,
    /// 聊天与外部通知横幅停留秒数。
    pub notice_hold_secs: f64,
    /// 打开功能页、展开未读胶囊后的停留秒数。
    pub page_hold_secs: f64,
    /// 岛体展开、收起与悬停胀大的弹簧速度。
    pub motion_speed: MotionSpeed,
    /// 岛上提醒的同时发一条 Windows 系统通知（默认开启）；关闭后只在岛上提醒。
    pub system_notify: bool,
    /// 系统通知的提示音；岛上提醒本身不发声。
    pub sound: bool,
    pub lyrics_enabled:bool,
    pub island_lyrics:bool,
    pub lyric_delay_ms:i32,
    pub hide_fullscreen: bool,
    /// 在截图和录屏中隐藏岛仔（Win10 2004+ 的窗口捕获排除）。
    pub exclude_from_capture: bool,
    /// 顶部任务栏处理方式的持久化字段：不处理 / 下移 / 岛仔在上（两者组合）。
    pub avoid_top_bar: bool,
    pub top_bar_on_top: bool,
    pub focus_minutes: u32,
    pub rest_minutes: u32,
    pub water_minutes: u32,
    pub serving_ml: u32,
    pub water_start: u32,
    pub water_end: u32,
    /// 久坐提醒：连续使用电脑达到 sit_minutes 分钟后提醒起身；与喝水共用提醒时段。
    pub sit_remind: bool,
    pub sit_minutes: u32,
    /// 午休免打扰：lunch_start..lunch_end（一天中的分钟数）内喝水和久坐都不提醒。
    pub lunch_rest: bool,
    pub lunch_start: u32,
    pub lunch_end: u32,
    /// v0.5.5 邮件提醒：总开关、验证码高亮、轮询间隔（秒）、会议提前量（分钟）。
    pub mail_enabled: bool,
    pub mail_sync_operations:bool,
    pub mail_code_only_notifications: bool,
    pub mail_code: bool,
    pub mail_code_popup: bool,
    pub mail_code_hide_seconds:u32,
    pub mail_interval: u32,
    pub mail_ics: u32,
    pub ignored_mail_events: Vec<String>,
    /// v0.5.6 日程：还没配置时在岛上给一次「接入飞书日历」的提示；
    /// 用户点开设置或关掉后置 false，不再弹。
    pub calendar_prompt: bool,
    pub calendar_auto_sync: bool,
    /// 记录最近复制的文字（最近记录与固定条目均在本机保存）。
    pub clipboard_history: bool,
    /// 天气页要看的城市；留空表示按网络出口自动定位。
    pub weather_city: String,
    /// 用户确认的具体地点；刷新时直接使用坐标，避免同名城市重新匹配。
    pub weather_position: Option<crate::weather::Position>,
    /// 已保存、可在岛上下拉切换的城市（不含自动定位），最多 `weather::MAX_CITIES` 个。
    pub weather_saved: Vec<crate::weather::Position>,
    /// 兼容渲染：用 Direct3D 12 代替 OpenGL（部分显卡的 OpenGL 驱动会崩溃或画面错乱）。重启后生效。
    pub render_compat: bool,
    /// 自动切换到兼容渲染的原因；手动开启时为空。
    pub render_compat_reason: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self { display_id: String::new(), skin: Skin::Classic, island_shape: IslandShape::Notch, glass_blur: true, island_size: 100, island_offset: 0, oled_shift: false, dock: Dock::Top, settings_theme: Default::default(), pet: true, browser_minimal: false, avoid_browsers: true, avoid_apps: Vec::new(), visible_pages: [true,true,true,true,true,true,true,true,true,true,true,true,false,true], hidden_settings_pages: [false; 14], page_order: [0,1,2,3,11,4,5,6,7,8,12,13,9,10], show_clock: true, resident_date: ResidentDate::Off, show_battery: true, show_weather: true, show_performance: true, performance_bar: Default::default(), performance_metrics: 7, performance_view: Default::default(), power_view: Default::default(), power_currency: Default::default(), power_price_per_kwh: 0.51, show_music: true, show_focus: true, tray_weather: true, tray_quota: true, tray_focus: true, tray_mail: false, tray_health: false, tray_shelf: false, tray_todo: false, tray_calendar: false, tray_music: false, tray_battery: false, tray_order: Vec::new(), show_mail: true, show_health: true, show_todo: true, show_shelf: true, show_calendar: true, show_dnd: true, clock_12h: false, clock_period: 0, clock_seconds: false, resident_order: Vec::new(), hud_volume: true, hud_power: true, hud_network: true, hud_keyboard: true, bluetooth_notifications: true, read_notifications:false, wechat_notifications:false, wecom_notifications:false, feishu_notifications:false, dingtalk_notifications:false, wechat_tray_open:false, wechat_wake_method:Default::default(), wechat_wake_shortcut:String::new(), qq_notifications:true, notification_preview:false, notifications: true, notice_hold_secs: 4.5, page_hold_secs: 4.0, motion_speed: MotionSpeed::Normal, system_notify: true, sound: false, lyrics_enabled:true, island_lyrics:false, lyric_delay_ms:-350, hide_fullscreen: true, exclude_from_capture: false, avoid_top_bar: true, top_bar_on_top: false, focus_minutes: 25, rest_minutes: 5, water_minutes: 45, serving_ml: 250, water_start: 9, water_end: 22, sit_remind: true, sit_minutes: 60, lunch_rest: true, lunch_start: 720, lunch_end: 810, mail_enabled: true, mail_sync_operations:false, mail_code_only_notifications: false, mail_code: true, mail_code_popup: false, mail_code_hide_seconds:60, mail_interval: 120, mail_ics: 15, ignored_mail_events: Vec::new(), calendar_prompt: true, calendar_auto_sync: true, clipboard_history: true, weather_city: String::new(), weather_position: None, weather_saved: Vec::new(), render_compat: false, render_compat_reason: String::new() }
    }
}

impl Settings {
    /// 顶栏处理方式。旧配置仍以两个布尔键保存，读取时归一到三档。
    pub fn top_bar_mode(&self) -> TopBarMode {
        if !self.avoid_top_bar { TopBarMode::Off }
        else if self.top_bar_on_top { TopBarMode::OnTop }
        else { TopBarMode::Avoid }
    }

    pub fn set_top_bar_mode(&mut self, mode: TopBarMode) {
        self.avoid_top_bar = mode != TopBarMode::Off;
        self.top_bar_on_top = mode == TopBarMode::OnTop;
    }

    /// 顶部停靠时是否按工作区顶边下移。左右停靠自动避开对应侧边工作区，不套用顶部任务栏。
    pub fn avoids_top_bar(&self) -> bool {
        self.dock == Dock::Top && self.top_bar_mode() == TopBarMode::Avoid
    }

    /// 主窗口（灵动岛）的界面缩放倍率。
    pub fn island_scale(&self) -> f32 {
        island_size_value(self.island_size) as f32 / 100.0
    }

    /// 水平位置，-1..=1。
    pub fn island_offset_ratio(&self) -> f32 {
        self.island_offset.clamp(-ISLAND_OFFSET_MAX, ISLAND_OFFSET_MAX) as f32 / ISLAND_OFFSET_MAX as f32
    }

    pub fn clock_text(&self, clock: &str) -> String {
        use chrono::Timelike;
        let Ok(time) = chrono::NaiveTime::parse_from_str(clock, "%H:%M:%S").or_else(|_|chrono::NaiveTime::parse_from_str(clock,"%H:%M")) else { return if self.clock_seconds {"--:--:--"}else{"--:--"}.into(); };
        let (pm, hour) = time.hour12();
        let mut digits=if self.clock_12h {format!("{}:{:02}",hour,time.minute())}else{time.format("%H:%M").to_string()};
        if self.clock_seconds {digits.push_str(&format!(":{:02}",time.second()));}
        let period=match self.clock_period {
            1=>if pm {"下午"}else{"上午"},
            2=>match time.hour() {0..=5=>"凌晨",6..=10=>"上午",11..=12=>"中午",13..=16=>"下午",17..=18=>"傍晚",_=>"晚上"},
            _=>return digits,
        };
        format!("{period} {digits}")
    }

    pub fn load() -> Self {
        let mut s = Self::default();
        for (k, v) in read_kv(&config_dir().join("settings.txt")) {
            match k.as_str() {
                "settings_theme" => s.settings_theme=crate::island::settings_theme::SettingsTheme::parse(&v),
                "display_id" => s.display_id = v,
                "skin" => {
                    // 早期测试版把胶囊当作皮肤保存。
                    if v == "pill" { s.island_shape = IslandShape::Pill; }
                    s.skin = Skin::parse(&v);
                }
                "island_shape" => s.island_shape = IslandShape::parse(&v),
                "dock" => s.dock = Dock::parse(&v),
                "glass_blur" => s.glass_blur = v != "0",
                "island_size" => s.island_size = island_size_value(v.parse::<u32>().unwrap_or(100)),
                "island_offset" => s.island_offset = v.parse::<i32>().unwrap_or(0).clamp(-ISLAND_OFFSET_MAX, ISLAND_OFFSET_MAX),
                "oled_shift" => s.oled_shift = v != "0",
                "pet" => s.pet = v == "1" || v.eq_ignore_ascii_case("true"),
                "browser_minimal" => s.browser_minimal = v == "1",
                "avoid_browsers" => s.avoid_browsers = v != "0",
                "avoid_apps" => s.avoid_apps = serde_json::from_str(&v).unwrap_or_default(),
                "resident_order" => {
                    let mut order:Vec<usize>=v.split(',').filter_map(|n|n.parse().ok()).collect();
                    if order.len()==6 && !order.contains(&crate::island::layout::bar::WEATHER) {
                        if let Some(clock)=order.iter().position(|slot|*slot==crate::island::layout::bar::CLOCK){order.insert(clock+1,crate::island::layout::bar::WEATHER);}
                    }
                    if order.len()==7 && crate::island::layout::bar::DEFAULT_ORDER[..7].iter().all(|slot|order.contains(slot)) {
                        // 旧配置里没有 AI 会话槽：接在最后。
                        order.push(crate::island::layout::bar::AGENT);
                    }
                    if order.len()==8 && crate::island::layout::bar::DEFAULT_ORDER[..8].iter().all(|slot|order.contains(slot)) {
                        // 旧配置里没有系统性能槽：接在最后。
                        order.push(crate::island::layout::bar::PERFORMANCE);
                    }
                    if crate::island::layout::bar::valid_order(&order){s.resident_order=order;}
                }
                "page_order" => {
                    if let Ok(mut order)=v.split(',').map(str::parse::<usize>).collect::<Result<Vec<_>,_>>() {
                        if (8..=11).contains(&order.len()) && (0..order.len()).all(|page|order.contains(&page)) {
                            // 旧配置缺少后加的页面：按历史顺序接在最后，再把剪贴板插到置物架之后。
                            for page in 8..=10 {if !order.contains(&page) {order.push(page);}}
                            if let Some(index)=order.iter().position(|page|*page==3) {order.insert(index+1,11);}
                        }
                        if order.len()==12 && (0..12).all(|page|order.contains(&page)) {
                            // 系统性能页后加：放在天气之后。
                            if let Some(index)=order.iter().position(|page|*page==8) {order.insert(index+1,12);}
                        }
                        if order.len()==13 && (0..13).all(|page|order.contains(&page)) {
                            // 功耗页后加：接在系统性能之后。
                            if let Some(index)=order.iter().position(|page|*page==12) {
                                order.insert(index+1,13);
                            } else {
                                order.push(13);
                            }
                        }
                        if order.len()==14 && (0..14).all(|page|order.contains(&page)) {
                            s.page_order.copy_from_slice(&order);
                        }
                    }
                }
                "clock_period" => s.clock_period = v.parse::<u8>().ok().filter(|v|*v<=2).unwrap_or(0),
                "clock_12h" => s.clock_12h = v == "1",
                "clock_seconds" => s.clock_seconds = v == "1",
                "show_battery" => s.show_battery = v != "0",
                "show_clock" => s.show_clock = v != "0",
                "resident_date" => s.resident_date = ResidentDate::parse(&v),
                "show_weather" => s.show_weather = v != "0",
                "show_performance" => s.show_performance = v != "0",
                "performance_bar" => s.performance_bar = crate::performance::BarStyle::parse(&v),
                "performance_metrics" => s.performance_metrics = v.parse::<u16>().unwrap_or(s.performance_metrics) & 0x1ff,
                "performance_view" => s.performance_view = crate::performance::View::parse(&v),
                "power_view" => s.power_view = crate::performance::PowerView::parse(&v),
                "power_currency" => s.power_currency = crate::performance::PowerCurrency::parse(&v),
                "power_price_per_kwh" => s.power_price_per_kwh = v.parse::<f64>().ok().filter(|price| price.is_finite() && *price >= 0.).map_or(s.power_price_per_kwh, |price| price.min(10_000.)),
                "show_music" => s.show_music = v != "0",
                "show_focus" => s.show_focus = v != "0",
                "tray_weather" => s.tray_weather = v != "0",
                "tray_quota" => s.tray_quota = v != "0",
                "tray_focus" => s.tray_focus = v != "0",
                "tray_mail" => s.tray_mail = v != "0",
                "tray_health" => s.tray_health = v != "0",
                "tray_shelf" => s.tray_shelf = v != "0",
                "tray_todo" => s.tray_todo = v != "0",
                "tray_calendar" => s.tray_calendar = v != "0",
                "tray_music" => s.tray_music = v != "0",
                "tray_battery" => s.tray_battery = v != "0",
                "tray_order" => {
                    let mut order:Vec<usize>=v.split(',').filter_map(|n|n.parse().ok()).collect();
                    if order.len()==9 && crate::island::layout::bar::TRAY_ORDER.iter().filter(|slot|**slot!=crate::island::layout::bar::CALENDAR).all(|slot|order.contains(slot)) {
                        // 旧配置里没有日程槽：接在置物架之后。
                        if let Some(index)=order.iter().position(|slot|*slot==crate::island::layout::bar::SHELF){order.insert(index+1,crate::island::layout::bar::CALENDAR);}
                    }
                    if crate::island::layout::bar::valid_tray_order(&order){s.tray_order=order;}
                }
                "show_mail" => s.show_mail = v != "0",
                "show_health" => s.show_health = v != "0",
                "show_todo" => s.show_todo = v != "0",
                "show_shelf" => s.show_shelf = v != "0",
                "show_calendar" => s.show_calendar = v != "0",
                "show_dnd" => s.show_dnd = v != "0",
                "visible_pages" if (6..=14).contains(&v.len()) && v.bytes().all(|b| b==b'0' || b==b'1') => {
                    for (enabled,value) in s.visible_pages.iter_mut().zip(v.bytes()) { *enabled=value==b'1'; }
                    // 系统性能页后加且默认关闭，旧配置升级时保持关闭。
                    for enabled in &mut s.visible_pages[v.len().min(12)..12]{*enabled=v.bytes().any(|b|b==b'1');}
                    // 新增的 AI 会话页默认开启；Windows 通知页跟随已有页面是否开启。
                    if v.len()==9 {s.visible_pages[9]=true;}
                    // 功耗页后加；旧配置本来还有页面时直接显示入口。
                    if v.len()<=13 {s.visible_pages[13]=s.visible_pages[..13].iter().any(|enabled|*enabled);}
                }
                "hidden_settings_pages" if v.len()<=s.hidden_settings_pages.len() && v.bytes().all(|b| b==b'0' || b==b'1') => {
                    for (hidden,value) in s.hidden_settings_pages.iter_mut().zip(v.bytes()) { *hidden=value==b'1'; }
                }
                "read_notifications" => s.read_notifications=v=="1",
                "wechat_notifications" => s.wechat_notifications=v=="1",
                "wecom_notifications" => s.wecom_notifications=v=="1",
                "feishu_notifications" => s.feishu_notifications=v=="1",
                "dingtalk_notifications" => s.dingtalk_notifications=v=="1",
                "wechat_tray_open" => s.wechat_tray_open=v=="1",
                "wechat_wake_method" => s.wechat_wake_method = WechatWakeMethod::parse(&v),
                "wechat_wake_shortcut" => s.wechat_wake_shortcut = v,
                "qq_notifications" => s.qq_notifications=v!="0",
                "notification_preview" => s.notification_preview=v=="1",
                // 旧版总开关：四类系统提醒一起开关。
                "system_hud" => {
                    let on=v!="0";
                    s.hud_volume=on;s.hud_power=on;s.hud_network=on;s.hud_keyboard=on;
                }
                "hud_volume" => s.hud_volume = v != "0",
                "hud_power" => s.hud_power = v != "0",
                "hud_network" => s.hud_network = v != "0",
                "hud_keyboard" => s.hud_keyboard = v != "0",
                "bluetooth_notifications" => s.bluetooth_notifications = v != "0",
                "notifications" => s.notifications = v != "0",
                "notice_hold_secs" => s.notice_hold_secs = v.parse::<f64>().ok().filter(|value|value.is_finite()).unwrap_or(4.5).clamp(1.0, 15.0),
                "page_hold_secs" => s.page_hold_secs = v.parse::<f64>().ok().filter(|value|value.is_finite()).unwrap_or(4.0).clamp(1.0, 15.0),
                "motion_speed" => s.motion_speed = MotionSpeed::parse(&v),
                "system_notify" => s.system_notify = v != "0",
                "sound" => s.sound = v == "1",
                "lyrics_enabled" => s.lyrics_enabled=v!="0",
                "island_lyrics" => s.island_lyrics=v=="1",
                "lyric_delay_ms" => s.lyric_delay_ms=v.parse::<i32>().unwrap_or(-350).clamp(-5000,5000),
                "hide_fullscreen" => s.hide_fullscreen = v != "0",
                "exclude_from_capture" => s.exclude_from_capture = v == "1",
                "avoid_top_bar" => s.avoid_top_bar = v != "0",
                "top_bar_on_top" => s.top_bar_on_top = v == "1",
                "focus_minutes" => s.focus_minutes = v.parse::<u32>().unwrap_or(25).clamp(1, 180),
                "rest_minutes" | "short_minutes" => s.rest_minutes = v.parse::<u32>().unwrap_or(5).clamp(1, 60),
                "water_minutes" => s.water_minutes = v.parse::<u32>().unwrap_or(45).clamp(5, 180),
                "serving_ml" => s.serving_ml = v.parse::<u32>().unwrap_or(250).clamp(50, 1000),
                "water_start" => s.water_start = v.parse::<u32>().unwrap_or(9).min(23),
                "water_end" => s.water_end = v.parse::<u32>().unwrap_or(22).min(24),
                "sit_remind" => s.sit_remind = v != "0",
                "sit_minutes" => s.sit_minutes = v.parse::<u32>().unwrap_or(60).clamp(15, 180),
                "lunch_rest" => s.lunch_rest = v != "0",
                "lunch_start" => s.lunch_start = v.parse::<u32>().unwrap_or(720).min(1439),
                "lunch_end" => s.lunch_end = v.parse::<u32>().unwrap_or(810).min(1439),
                "mail_enabled" => s.mail_enabled = v != "0",
                "mail_sync_operations" => s.mail_sync_operations=v=="1",
                "mail_code_only_notifications" => s.mail_code_only_notifications = v == "1",
                "mail_code" => s.mail_code = v != "0",
                "mail_code_popup" => s.mail_code_popup = v == "1",
                "mail_code_hide_seconds" => s.mail_code_hide_seconds=v.parse::<u32>().unwrap_or(60).clamp(15,300),
                "mail_interval" => s.mail_interval = match v.parse::<u32>().unwrap_or(120) { 60 => 60, 300 => 300, _ => 120 },
                "ignored_mail_events" => s.ignored_mail_events = serde_json::from_str(&v).unwrap_or_default(),
                "mail_ics" => s.mail_ics = match v.parse::<u32>().unwrap_or(15) { 5 => 5, 30 => 30, _ => 15 },
                "calendar_prompt" => s.calendar_prompt = v != "0",
                "calendar_auto_sync" => s.calendar_auto_sync = v != "0",
                "clipboard_history" => s.clipboard_history = v != "0",
                "weather_city" => s.weather_city = v.trim().to_string(),
                "weather_position" => s.weather_position=serde_json::from_str::<Option<crate::weather::Position>>(&v).ok().flatten().filter(|p|p.valid()),
                "weather_saved" => s.weather_saved=serde_json::from_str::<Vec<crate::weather::Position>>(&v).unwrap_or_default().into_iter().filter(|p|p.valid()).collect(),
                "render_compat" => s.render_compat = v == "1",
                "render_compat_reason" => s.render_compat_reason = v.chars().filter(|c| !c.is_control()).take(200).collect(),
                _ => {}
            }
        }
        if !s.visible_pages.contains(&true) { s.visible_pages[0]=true; }
        for (hidden,enabled) in s.hidden_settings_pages.iter_mut().zip(s.visible_pages) {
            *hidden &= !enabled;
        }
        // 旧版只有一个指定城市：迁移进已保存列表，升级后下拉框里能直接看到它。
        if let Some(position)=s.weather_position.clone().filter(|p|p.label==s.weather_city) {
            if !s.weather_saved.contains(&position) {s.weather_saved.insert(0,position);}
        }
        s.weather_saved.dedup();s.weather_saved.truncate(crate::weather::MAX_CITIES);
        s
    }

    pub fn save(&self) {
        let notice_hold=if self.notice_hold_secs.is_finite() {self.notice_hold_secs.clamp(1.0,15.0)}else{4.5};
        let page_hold=if self.page_hold_secs.is_finite() {self.page_hold_secs.clamp(1.0,15.0)}else{4.0};
        let _ = write_kv(
            &config_dir().join("settings.txt"),
            &[
                ("display_id".into(),self.display_id.clone()),
                ("skin".into(),self.skin.key().into()),
                ("island_shape".into(),self.island_shape.key().into()),
                ("dock".into(),self.dock.key().into()),
                ("glass_blur".into(),(self.glass_blur as u8).to_string()),
                ("island_size".into(),island_size_value(self.island_size).to_string()),
                ("island_offset".into(),self.island_offset.clamp(-ISLAND_OFFSET_MAX,ISLAND_OFFSET_MAX).to_string()),
                ("oled_shift".into(),(self.oled_shift as u8).to_string()),
                ("settings_theme".into(),self.settings_theme.key().into()),
                ("pet".into(), if self.pet { "1".to_string() } else { "0".to_string() }),
                ("browser_minimal".into(), (self.browser_minimal as u8).to_string()),
                ("avoid_browsers".into(), (self.avoid_browsers as u8).to_string()),
                ("avoid_apps".into(), serde_json::to_string(&self.avoid_apps).unwrap_or_default()),
                ("visible_pages".into(), self.visible_pages.iter().map(|enabled|if *enabled {'1'}else{'0'}).collect()),
                ("hidden_settings_pages".into(), self.hidden_settings_pages.iter().map(|hidden|if *hidden {'1'}else{'0'}).collect()),
                ("page_order".into(),self.page_order.iter().map(usize::to_string).collect::<Vec<_>>().join(",")),
                ("resident_order".into(),self.resident_order.iter().map(usize::to_string).collect::<Vec<_>>().join(",")),
                ("clock_period".into(), self.clock_period.to_string()),
                ("clock_12h".into(), (self.clock_12h as u8).to_string()),
                ("clock_seconds".into(), (self.clock_seconds as u8).to_string()),
                ("show_battery".into(), (self.show_battery as u8).to_string()),
                ("show_clock".into(), (self.show_clock as u8).to_string()),
                ("resident_date".into(), self.resident_date.key().to_owned()),
                ("show_weather".into(), (self.show_weather as u8).to_string()),
                ("show_performance".into(), (self.show_performance as u8).to_string()),
                ("performance_bar".into(), self.performance_bar.key().into()),
                ("performance_metrics".into(), self.performance_metrics.to_string()),
                ("performance_view".into(), self.performance_view.key().into()),
                ("power_view".into(), self.power_view.key().into()),
                ("power_currency".into(), self.power_currency.key().into()),
                ("power_price_per_kwh".into(), self.power_price_per_kwh.clamp(0., 10_000.).to_string()),
                ("show_music".into(), (self.show_music as u8).to_string()),
                ("show_focus".into(), (self.show_focus as u8).to_string()),
                ("tray_weather".into(), (self.tray_weather as u8).to_string()),
                ("tray_quota".into(), (self.tray_quota as u8).to_string()),
                ("tray_focus".into(), (self.tray_focus as u8).to_string()),
                ("tray_mail".into(), (self.tray_mail as u8).to_string()),
                ("tray_health".into(), (self.tray_health as u8).to_string()),
                ("tray_shelf".into(), (self.tray_shelf as u8).to_string()),
                ("tray_todo".into(), (self.tray_todo as u8).to_string()),
                ("tray_calendar".into(), (self.tray_calendar as u8).to_string()),
                ("tray_music".into(), (self.tray_music as u8).to_string()),
                ("tray_battery".into(), (self.tray_battery as u8).to_string()),
                ("tray_order".into(),self.tray_order.iter().map(usize::to_string).collect::<Vec<_>>().join(",")),
                ("show_mail".into(), (self.show_mail as u8).to_string()),
                ("show_health".into(), (self.show_health as u8).to_string()),
                ("show_todo".into(), (self.show_todo as u8).to_string()),
                ("show_shelf".into(), (self.show_shelf as u8).to_string()),
                ("show_calendar".into(), (self.show_calendar as u8).to_string()),
                ("show_dnd".into(), (self.show_dnd as u8).to_string()),
                ("read_notifications".into(),(self.read_notifications as u8).to_string()),
                ("wechat_notifications".into(),(self.wechat_notifications as u8).to_string()),
                ("wecom_notifications".into(),(self.wecom_notifications as u8).to_string()),
                ("feishu_notifications".into(),(self.feishu_notifications as u8).to_string()),
                ("dingtalk_notifications".into(),(self.dingtalk_notifications as u8).to_string()),
                ("wechat_tray_open".into(),(self.wechat_tray_open as u8).to_string()),
                ("wechat_wake_method".into(),self.wechat_wake_method.key().into()),
                ("wechat_wake_shortcut".into(),self.wechat_wake_shortcut.chars().filter(|c| !c.is_control()).collect()),
                ("qq_notifications".into(),(self.qq_notifications as u8).to_string()),
                ("notification_preview".into(),(self.notification_preview as u8).to_string()),
                ("hud_volume".into(), (self.hud_volume as u8).to_string()),
                ("hud_power".into(), (self.hud_power as u8).to_string()),
                ("hud_network".into(), (self.hud_network as u8).to_string()),
                ("hud_keyboard".into(), (self.hud_keyboard as u8).to_string()),
                ("bluetooth_notifications".into(), (self.bluetooth_notifications as u8).to_string()),
                ("notifications".into(), (self.notifications as u8).to_string()),
                ("notice_hold_secs".into(), notice_hold.to_string()),
                ("page_hold_secs".into(), page_hold.to_string()),
                ("motion_speed".into(), self.motion_speed.key().into()),
                ("system_notify".into(), (self.system_notify as u8).to_string()),
                ("sound".into(), (self.sound as u8).to_string()),
                ("lyrics_enabled".into(),(self.lyrics_enabled as u8).to_string()),
                ("island_lyrics".into(),(self.island_lyrics as u8).to_string()),
                ("lyric_delay_ms".into(),self.lyric_delay_ms.to_string()),
                ("hide_fullscreen".into(), (self.hide_fullscreen as u8).to_string()),
                ("exclude_from_capture".into(), (self.exclude_from_capture as u8).to_string()),
                ("avoid_top_bar".into(), (self.avoid_top_bar as u8).to_string()),
                ("top_bar_on_top".into(), (self.top_bar_on_top as u8).to_string()),
                ("focus_minutes".into(), self.focus_minutes.to_string()),
                ("rest_minutes".into(), self.rest_minutes.to_string()),
                ("water_minutes".into(), self.water_minutes.to_string()),
                ("serving_ml".into(), self.serving_ml.to_string()),
                ("water_start".into(), self.water_start.to_string()),
                ("water_end".into(), self.water_end.to_string()),
                ("sit_remind".into(), (self.sit_remind as u8).to_string()),
                ("sit_minutes".into(), self.sit_minutes.to_string()),
                ("lunch_rest".into(), (self.lunch_rest as u8).to_string()),
                ("lunch_start".into(), self.lunch_start.to_string()),
                ("lunch_end".into(), self.lunch_end.to_string()),
                ("mail_enabled".into(), (self.mail_enabled as u8).to_string()),
                ("mail_sync_operations".into(),(self.mail_sync_operations as u8).to_string()),
                ("mail_code_only_notifications".into(), (self.mail_code_only_notifications as u8).to_string()),
                ("mail_code".into(), (self.mail_code as u8).to_string()),
                ("mail_code_popup".into(), (self.mail_code_popup as u8).to_string()),
                ("mail_code_hide_seconds".into(), self.mail_code_hide_seconds.to_string()),
                ("mail_interval".into(), self.mail_interval.to_string()),
                ("mail_ics".into(), self.mail_ics.to_string()),
                ("ignored_mail_events".into(), serde_json::to_string(&self.ignored_mail_events).unwrap()),
                ("calendar_prompt".into(), (self.calendar_prompt as u8).to_string()),
                ("calendar_auto_sync".into(), (self.calendar_auto_sync as u8).to_string()),
                ("clipboard_history".into(), (self.clipboard_history as u8).to_string()),
                ("weather_city".into(), self.weather_city.clone()),
                ("weather_position".into(), serde_json::to_string(&self.weather_position).unwrap()),
                ("weather_saved".into(), serde_json::to_string(&self.weather_saved).unwrap()),
                ("render_compat".into(), (self.render_compat as u8).to_string()),
                ("render_compat_reason".into(), self.render_compat_reason.clone()),
            ],
        );
    }
}

pub fn human_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let b = bytes as f64;
    if b >= KB * KB * KB {
        format!("{:.1} GB", b / (KB * KB * KB))
    } else if b >= KB * KB {
        format!("{:.1} MB", b / (KB * KB))
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn island_appearance_values_are_normalized() {
        assert_eq!(island_size_value(100), 100);
        assert_eq!(island_size_value(10), ISLAND_SIZE_MIN);
        assert_eq!(island_size_value(999), ISLAND_SIZE_MAX);
        assert_eq!(island_size_value(113), 115);
        assert_eq!(island_size_value(112), 110);
        for skin in Skin::ALL { assert_eq!(Skin::parse(skin.key()), skin); }
        assert_eq!(Skin::parse("unknown"), Skin::Classic);
        assert_eq!(Skin::parse("glass"), Skin::GlassDark, "旧版本保存的毛玻璃即深色毛玻璃");
        for shape in IslandShape::ALL { assert_eq!(IslandShape::parse(shape.key()), shape); }
        assert_eq!(Settings::default().island_shape, IslandShape::Notch);
        let mut s = Settings::default();
        assert_eq!((s.skin, s.glass_blur, s.island_scale(), s.island_offset_ratio()), (Skin::Classic, true, 1.0, 0.0));
        s.island_size = 125; s.island_offset = -250;
        assert_eq!((s.island_scale(), s.island_offset_ratio()), (1.25, -1.0));
    }

    #[test]
    fn capture_exclusion_defaults_to_disabled_and_round_trips() {
        let _guard = crate::ui_tests::ENV_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let dir = std::env::temp_dir().join(format!("daozai-capture-settings-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.txt");
        fs::write(&path, b"hide_fullscreen=0\n").unwrap();
        let previous = std::env::var_os("DAOZAI_DATA_DIR");
        std::env::set_var("DAOZAI_DATA_DIR", &dir);
        let mut settings = Settings::load();
        let legacy_disabled = !settings.exclude_from_capture && !settings.hide_fullscreen;
        settings.exclude_from_capture = true;
        settings.save();
        let enabled = Settings::load();
        settings.exclude_from_capture = false;
        settings.save();
        let disabled = Settings::load();
        match previous {
            Some(previous) => std::env::set_var("DAOZAI_DATA_DIR", previous),
            None => std::env::remove_var("DAOZAI_DATA_DIR"),
        }
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();

        assert!(!Settings::default().exclude_from_capture);
        assert!(legacy_disabled);
        assert!(enabled.exclude_from_capture && !enabled.hide_fullscreen);
        assert!(!disabled.exclude_from_capture && !disabled.hide_fullscreen);
    }

    #[test]
    fn wechat_wake_shortcut_validates_the_whole_combination() {
        let shortcut = WechatWakeShortcut::parse(" ctrl ＋ Alt + w ").unwrap();
        assert_eq!(shortcut.modifiers, WechatWakeShortcut::CTRL | WechatWakeShortcut::ALT);
        assert_eq!(shortcut.key, u16::from(b'W'));
        assert_eq!(WechatWakeShortcut::parse("Shift+F1").unwrap().key, 0x70);
        for invalid in ["", "W", "Ctrl+Ctrl+W", "Ctrl++W", "Alt+F4", "Win+W", "Alt+F13"] {
            assert!(WechatWakeShortcut::parse(invalid).is_none(), "{invalid}");
        }
    }

    #[test]
    fn wechat_wake_method_preserves_existing_tray_preference() {
        let _guard = crate::ui_tests::ENV_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let dir = std::env::temp_dir().join(format!("daozai-wechat-wake-settings-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.txt");
        let previous = std::env::var_os("DAOZAI_DATA_DIR");
        std::env::set_var("DAOZAI_DATA_DIR", &dir);

        fs::write(&path, "wechat_tray_open=0\n").unwrap();
        let legacy_off = Settings::load();
        fs::write(&path, "wechat_tray_open=1\n").unwrap();
        let mut settings = Settings::load();
        let legacy_on = settings.wechat_tray_open && settings.wechat_wake_method == WechatWakeMethod::Tray;
        settings.wechat_wake_method = WechatWakeMethod::Shortcut;
        settings.wechat_wake_shortcut = "Ctrl+Alt+W".into();
        settings.save();
        let reloaded = Settings::load();

        if let Some(previous) = previous {
            std::env::set_var("DAOZAI_DATA_DIR", previous);
        } else {
            std::env::remove_var("DAOZAI_DATA_DIR");
        }
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();

        assert!(!legacy_off.wechat_tray_open);
        assert_eq!(legacy_off.wechat_wake_method, WechatWakeMethod::Tray);
        assert!(legacy_on && reloaded.wechat_tray_open);
        assert_eq!(reloaded.wechat_wake_method, WechatWakeMethod::Shortcut);
        assert_eq!(reloaded.wechat_wake_shortcut, "Ctrl+Alt+W");
    }

    #[test]
    fn quality_save_preserves_neighbor_and_cleans_failed_writes() {
        let dir=std::env::temp_dir().join(format!("daozai-quality-save-{}",std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path=dir.join("settings.txt");let neighbor=dir.join("settings.tmp");
        fs::write(&neighbor,b"other data").unwrap();
        let saved=atomic_write(&path,b"settings");
        let untouched=fs::read(&neighbor).ok()==Some(b"other data".to_vec());
        let blocked=dir.join("blocked.txt");fs::create_dir_all(&blocked).unwrap();
        assert!(atomic_write(&blocked,b"cannot replace directory").is_err());
        let leftovers=fs::read_dir(&dir).unwrap().flatten().filter(|e|e.path()!=path && e.path()!=neighbor && e.path()!=blocked).count();
        let failed_tmp=blocked.with_extension("tmp").exists();
        for entry in fs::read_dir(&dir).unwrap().flatten(){if entry.file_type().unwrap().is_file(){fs::remove_file(entry.path()).unwrap();}}
        fs::remove_dir(blocked).unwrap();fs::remove_dir(dir).unwrap();
        assert!(saved.is_ok() && untouched,"保存不能覆盖或移走同名 .tmp 文件");
        assert!(!failed_tmp && leftovers==0,"失败的保存应清除本次临时文件");
    }

    #[test]
    fn atomic_write_replaces_existing_settings() {
        let dir=std::env::temp_dir().join(format!("daozai-save-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir_all(&dir).unwrap();
        let path=dir.join("settings.txt");
        atomic_write(&path,b"focus_minutes=25\n").unwrap();
        atomic_write(&path,b"focus_minutes=26\n").unwrap();
        assert_eq!(fs::read(&path).unwrap(),b"focus_minutes=26\n");
        assert!(!path.with_extension("tmp").exists(),"保存后不应遗留临时配置");
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn quality_concurrent_saves_publish_one_complete_value() {
        let dir=std::env::temp_dir().join(format!("daozai-quality-concurrent-{}",std::process::id()));fs::create_dir_all(&dir).unwrap();
        let path=dir.join("cache.lrc");let gate=std::sync::Arc::new(std::sync::Barrier::new(4));
        let workers:Vec<_>=(0..4u8).map(|byte|{let path=path.clone();let gate=gate.clone();std::thread::spawn(move||{gate.wait();atomic_write(&path,&vec![byte;128*1024])})}).collect();
        for worker in workers{worker.join().unwrap().unwrap();}
        let content=fs::read(&path).unwrap();assert_eq!(content.len(),128*1024);assert!(content.iter().all(|b|*b==content[0]));
        assert_eq!(fs::read_dir(&dir).unwrap().count(),1);fs::remove_file(path).unwrap();fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn human_size_formats_units() {
        assert_eq!(human_size(0), "0 B");
        assert_eq!(human_size(512), "512 B");
        assert_eq!(human_size(1024), "1.0 KB");
        assert_eq!(human_size(1536 * 1024), "1.5 MB");
        assert_eq!(human_size(2 * 1024 * 1024 * 1024), "2.0 GB");
    }

    #[test]
    fn top_bar_mode_round_trips_and_only_applies_to_top_dock() {
        let mut settings=Settings::default();
        assert_eq!(settings.top_bar_mode(),TopBarMode::Avoid);
        assert!(settings.avoids_top_bar());
        settings.set_top_bar_mode(TopBarMode::OnTop);
        assert!(settings.avoid_top_bar&&settings.top_bar_on_top);
        assert!(!settings.avoids_top_bar(),"置顶时不按工作区下移");
        settings.dock=Dock::Left;
        assert!(!settings.avoids_top_bar(),"左右停靠不套用顶部任务栏");
        settings.dock=Dock::Top;
        settings.set_top_bar_mode(TopBarMode::Off);
        assert_eq!(settings.top_bar_mode(),TopBarMode::Off);
        assert!(!settings.avoids_top_bar());
    }

    #[test]
    fn resident_date_and_mail_code_settings_roundtrip() {
        for mode in [ResidentDate::Off, ResidentDate::Gregorian, ResidentDate::LunarOnly, ResidentDate::Lunar] {
            assert_eq!(ResidentDate::parse(mode.key()), mode);
        }
        assert_eq!(ResidentDate::parse("future"), ResidentDate::Off);
        let _guard = crate::ui_tests::ENV_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let dir = std::env::temp_dir().join(format!("daozai-resident-date-settings-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let previous = std::env::var_os("DAOZAI_DATA_DIR");
        std::env::set_var("DAOZAI_DATA_DIR", &dir);
        let mut settings = Settings::load();
        settings.resident_date = ResidentDate::Lunar;
        settings.mail_code_only_notifications = true;
        settings.mail_code_popup = true;
        settings.save();
        let reloaded = Settings::load();
        if let Some(previous) = previous {
            std::env::set_var("DAOZAI_DATA_DIR", previous);
        } else {
            std::env::remove_var("DAOZAI_DATA_DIR");
        }
        fs::remove_file(dir.join("settings.txt")).unwrap();
        fs::remove_dir(dir).unwrap();
        assert_eq!(reloaded.resident_date, ResidentDate::Lunar);
        assert!(reloaded.mail_code_only_notifications && reloaded.mail_code_popup);
    }

}

/// 仅保存应用标识与开关，不保存通知内容。
#[derive(Clone,Debug,Default)]
pub struct NotificationApps {pub items:Vec<(String,String,bool)>}
impl NotificationApps {
    pub fn load()->Self {
        let path=config_dir().join("notification-apps.json");
        let Ok(raw)=fs::read(path) else{return Self::default()};
        let Ok(json)=serde_json::from_slice::<serde_json::Value>(&raw) else{return Self::default()};
        let items=json.as_array().into_iter().flatten().filter_map(|a|Some((a.get("id")?.as_str()?.to_owned(),a.get("name")?.as_str()?.to_owned(),a.get("enabled")?.as_bool()?))).collect();Self{items}
    }
    pub fn save(&self){
        let list:Vec<_>=self.items.iter().map(|(id,name,enabled)|serde_json::json!({"id":id,"name":name,"enabled":enabled})).collect();
        let path=config_dir().join("notification-apps.json");if let Some(parent)=path.parent(){let _=fs::create_dir_all(parent);}if let Ok(data)=serde_json::to_vec(&list){let _=atomic_write(&path,&data);}
    }
    pub fn observe(&mut self,id:&str,name:&str)->bool{
        if let Some(item)=self.items.iter().find(|a|a.0==id){return item.2;}
        let enabled=true;
        self.items.push((id.to_string(),name.to_string(),enabled));self.save();enabled
    }
}
