# 上游更新适配记录

把上游 v0.6.70 / v0.6.71 中可吸纳的修复和功能适配到本 fork。第三类（插件生态、上游设置重构、自动更新链路等）不做。

## 基线

- fork：v2.0.0，基于上游 v0.6.66
- 上游：v0.6.71（2026-11-27）
- 分支：`local`
- 方式：按功能手工移植，不整包 merge，不直接 cherry-pick
- 粒度：一项一提交；每批结束可独立编译、跑对应测试
- 版本号：分批期间不 bump，全部完成后再发版

已知补丁可用性：

- `edfa2cd` 的 `vendor/imap` 部分已验证可直接打补丁。
- `f351a7e` 的日历部分、`301fc7c` 的 `vendor/egui-wgpu` 部分不能直接打，需手工对齐。
- 其余提交按本地模块拆分手工移植。

## 状态

`[ ]` 未开始　`[~]` 进行中　`[x]` 已完成　`[-]` 跳过/不适用

## 批次 0：建立记录

| 状态 | 事项 |
|---|---|
| [x] | 创建本文件，记录批次、上游提交与本地落点 |
| [x] | 确认批次顺序与提交粒度 |

## 批次 1：可靠性（邮件 / 日历 / 渲染 / 通知）

| 状态 | 更新项 | 上游提交 | 本地落点（初判） | 验证 |
|---|---|---|---|---|
| [x] | IMAP UID 收信 + 邮箱通知积压 | edfa2cd | `vendor/imap/src/client.rs`、`vendor/imap/src/parse.rs`、`src/mail.rs` | vendor 补丁直接可用；邮件测试通过 |
| [x] | CalDAV Digest 认证 + TLS 错误分类 | f351a7e、c2c6845 | `src/calendar.rs`、新增 `src/calendar/digest.rs`、`src/calendar/digest_tests.rs`、`Cargo.toml` | Digest 单测 10 项、日历模块 136 项通过 |
| [x] | 兼容渲染取帧失败内存积压 #351 | 301fc7c | `vendor/egui-wgpu/src/winit.rs`、`src/support/resources.rs` | 手工对齐；`cargo check --lib` 通过 |
| [x] | 顶部任务栏遮挡通知点击 #301 | 507b394 | `src/os/native.rs`、`src/island/app.rs`、`src/island/frame.rs`、`src/main.rs`、`src/ui_tests.rs` | 通知命中区 UI 测试与原生测试通过 |
| [x] | Gmail 手动代理 | 5223c02 | `src/mail/proxy.rs`、`src/mail/proxy_routing_tests.rs`、`src/mail.rs`、`src/island/settings.rs`、`src/mail/state.rs` | 代理单测 8 项、邮件 UI 测试 36 项通过 |
| [x] | Windows 通知变化事件唤醒 #298 | 6b3c349、d7c38a1 | `src/windows_toasts/wake.rs`、`src/windows_toasts/listener.rs`、`Cargo.toml` | 事件订阅失败回退轮询；通知测试 25 项通过 |

## 批次 2：低风险修复（UI / 音乐 / 健康）

| 状态 | 更新项 | 上游提交 | 本地落点（初判） | 验证 |
|---|---|---|---|---|
| [x] | 资源管理器避让 #333 | 8eaf4ee | `src/os/foreground.rs` | 桌面表面识别与避让测试通过 |
| [x] | 长岛边缘悬停展开误收起 | 2d6424d | `src/island/app.rs`、`src/island/frame.rs`、`src/main.rs`、`src/os/native.rs`、`src/ui_tests/island.rs` | `long_island_hover_keeps_open_at_the_original_edge` 通过 |
| [x] | 微信唤起方式切换 | c0d26fd | `src/instant_messaging/wechat.rs`、`src/instant_messaging/client.rs`、`src/model.rs`、`src/island/settings/reminders.rs` | 设置页与唤起路径测试通过 |
| [x] | 双周期额度环描边间距 | d6e8da9 | `src/quota/ui.rs` | `quota_double_ring_gap_stays_constant_when_one_ring_is_full_or_empty` 通过 |
| [x] | 波点曲目编号显示 | 93aec79 | `src/music/players/bodian.rs` | `track_codes_fall_back_to_duration_and_real_song_names` 通过 |
| [x] | 输入法组字误保存/误选 | 042f938 | `vendor/egui/src/context.rs`、`src/weather/ui.rs`、`src/weather/source_ui.rs`、`src/island/app.rs`、`src/main.rs` | 天气城市与日历/待办编辑器的组字测试通过 |
| [x] | 喝水图表卡顿 | ed035e7 | `src/island/frame.rs`、`src/main.rs`、`src/ui_tests/focus_health.rs` | `water_view_transition_keeps_repainting_after_the_click` 通过 |
| [x] | 组件增减居中偏移 | 743b8a3 | `src/island/layout.rs`、`src/island/layout/bar.rs`、`src/island/layout/dock.rs`、`src/island/frame.rs` | 组件增减与未读胶囊居中测试通过 |
| [x] | 兼容渲染背景模糊开关 | db11a4d | `src/model.rs`、`src/visuals/paint.rs`、`src/island/frame.rs`、`src/os/native.rs`、`src/main.rs` | `blur_follows_its_switch_even_when_compat_rendering_needs_the_contour` 通过 |
| [x] | 诊断原生归档 | 9b539fe | `src/os/diagnostics_tool.rs`、新增 `src/os/diagnostics_tool/environment.rs`、`src/music/playback.rs`、`Cargo.toml` | 单元测试与 `tests/diagnostics_archive.ps1` 通过；只取原生归档，未取同提交的 ZCode 凭据收紧 |

## 批次 3：音乐兼容改造

| 状态 | 更新项 | 上游提交 | 本地落点（初判） | 验证 |
|---|---|---|---|---|
| [x] | 版本适配表 + 自动适配进度 | 243ce97、e49d37e | `src/music/players/netease_timeline.rs`、新增 `src/music/compat.rs` | 适配表、自动适配与学习测试通过 |
| [x] | 分项降级提示 + 系统事件通知 | 243ce97、a0f92b5、08dcc21 | `src/music/compat.rs`、`src/music/lyrics_state.rs`、`src/island/layout.rs`、`src/music/playback.rs`、`src/music/players/{bodian,kuwo,kugou_metadata}.rs` | 版本较旧提示与歌词回退测试通过；系统事件唤醒与兜底间隔测试通过；兼容卡片与开关已按上游移除，预览导出测试不适用 |
| [x] | 播放器兼容补充 | 7a2b933 等 | `src/music/playback.rs`、`src/music/players/netease_timeline.rs` | 事件登记完整性、`sampled_at` 变化重绘测试通过；窗口胶囊空隙在批次 5 完成 |

## 批次 4：日历与邮件增强

| 状态 | 更新项 | 上游提交 | 本地落点（初判） | 验证 |
|---|---|---|---|---|
| [x] | 日程按日期浏览 | 898d72e | `src/calendar/ui.rs`、`src/calendar/state.rs`、`src/island/frame.rs` | `agenda_tab_lists_month_events_and_row_returns_to_day_view` 通过 |
| [x] | 农历/节气/日期常驻 | 9614258、c9fc7f3、5cbf311、08e8610 | 新增 `src/calendar/lunar.rs`、`src/calendar/ui.rs`、`src/model.rs`、新增 `src/island/resident_date.rs`、`src/island/layout.rs`、`src/island/layout/bar.rs`、`src/island/layout/dock.rs`、`src/island/app.rs`、`src/island/resident_settings.rs`、`src/island/settings.rs` | `resident_date_modes_show_alongside_the_clock`、`date_group_resizes_clock_slot_without_overlapping_other_items` 通过 |
| [x] | 日期时间选择器 | e5326ba | `src/calendar/editor.rs`、`src/calendar/local.rs` | `calendar_picker_sets_date_and_time_without_typing` 通过 |
| [x] | 邮箱仅提醒验证码 | 0cdf0f1 | `src/mail/state.rs`、`src/model.rs`、`src/island/settings.rs` | `code_only_mail_notifications_keep_regular_mail_silent` 通过 |
| [x] | 避让时横幅显示验证码 | b553ee2 | `src/island/banner.rs`、`src/island/layout.rs`、`src/mail/state.rs`、`src/mail/privacy.rs`、`src/island/frame.rs` | `avoiding_browser_shows_new_mail_code_as_copyable_banner` 通过 |

## 批次 5：页面管理与岛体交互

| 状态 | 更新项 | 上游提交 | 本地落点（初判） | 验证 |
|---|---|---|---|---|
| [x] | 页面关闭并隐藏侧栏入口 | ffdc53e | `src/island/settings.rs`、`src/island/nav.rs`、`src/model.rs` | `page_visibility_skips_hidden_pages_in_every_navigation_control` 等通过 |
| [x] | 固定各页翻页箭头位置 | 0c216b6 | `src/island/nav.rs`、`src/calendar/ui.rs` | `page_arrows_stay_at_same_position_across_pages_and_docks` 通过 |
| [x] | 底部停靠与向上展开 | a2d5898 | `src/island/layout.rs`、`src/island/layout/dock.rs`、`src/island/frame.rs`、`src/os/display_layout.rs`、`src/os/foreground.rs`、`src/model.rs` | `bottom_dock_hover_opens_upward_with_stable_edge_and_visible_header`、`bottom_dock_drag_snaps_at_taskbar_top_before_cursor_enters_taskbar` 通过 |
| [x] | 跨屏拖动与接缝停靠 | c16ba8e | `src/os/display_layout.rs`、`src/island/layout.rs`、`src/island/frame.rs`、`src/island/app.rs`、`src/main.rs` | `island_position_drag_crosses_shared_edge_and_persists_target` 通过 |
| [x] | 截图/录屏时隐藏岛仔 | 2dc3801 | 新增 `src/os/native/capture.rs`、`src/os/native.rs`、`src/os/composition.rs`、`src/island/avoidance.rs`、`src/main.rs`、`src/model.rs` | `capture_exclusion_*`、`capture_exclusion_defaults_to_disabled_and_round_trips` 通过 |
| [x] | 窗口胶囊空隙唤醒悬停 | 7a2b933 | `src/os/native.rs`、`src/main.rs` | `collapsed_pill_wakes_at_the_docked_edge_outside_the_native_outline` 通过；音乐部分批次 3 已完成，窗口裁剪修复本地无对应实现 |

## 批次 6：性能与设备

| 状态 | 更新项 | 上游提交 | 本地落点（初判） | 验证 |
|---|---|---|---|---|
| [x] | 系统性能页 | da47dc8、3e4a4cc 等 | 新增 `src/performance.rs` + `src/performance/`（`windows.rs`、`ui.rs`）、设置入口 | `performance::` 7 项测试通过；页面默认关闭，开启后常驻指标与详情页可用 |
| [x] | 无线/蓝牙设备电量 | 78f4602、f0b6516、58107c8、1406f10 + 0.6.71 协议 | `src/os/bt.rs` + `src/os/bt/`（`state`、`bas`、`windows`）、连接提醒 | `os::bt` 17 项测试通过；2.4G 接收器协议依赖上游无线设备页与兼容包集市（已排除），未移植 |
| [x] | 兼容渲染 60fps/逐帧交付 | a7d923b、b048336、2147839、0f0890b | `src/main.rs`、`vendor/egui-wgpu/src/capture.rs` | 交互截图帧后逐帧交付；读回缓冲复用，展开/收起/切页保持 60 帧 |
| [x] | 帧诊断/慢帧记录 | e909979 等 | `src/main.rs` | 慢帧日志按前置/岛体/窗口/设置分段记录 |

## 提交约定

- 一项一提交；同批内相互依赖的改动可合并，但不同功能不混。
- 提交信息：`fix(mail): 适配 IMAP UID 收信（upstream edfa2cd）`、`feat(calendar): 支持 CalDAV Digest（upstream f351a7e）`。
- 每批结束：`cargo build` + 对应模块测试；UI 改动用 `target\x86_64-pc-windows-msvc\release\daozai.exe` 或 debug 版手测。
- 全量测试较慢（回环 RST），按需跑，不作为每批阻塞项。
- 每批提交后推送 `origin/local` 备份（按 AGENTS.md）；首次推送前确认。
- 全部批次验证通过前不覆盖 `D:\Program Files\Daozai\daozai.exe`。

## 不做（第三类）

- 插件集市、插件 SDK、插件画布、GPU 材质、`mail.view`、插件页面排序、无线兼容包插件化。
- 上游设置页/侧栏/主题重构、支持作者、感谢墙。
- 上游自动更新提示与在线升级链路（fork 已改更新源）。
- 实时工资/金价等官方插件。
- vendored wgpu-hal 大版本更新（只取定点修复）。
