//! 功耗页：总功耗、每日电量热度、程序桑基图与进程功耗分摊。

use crate::island::App;
use crate::island::settings_theme::color as settings_color;
use crate::model::human_size;
use crate::performance::ui::{program_icon, watts1};
use crate::performance::{PowerCurrency, PowerSource, PowerView, Reading};
use crate::visuals::paint::{alpha, mix, Card, H};
use crate::visuals::theme::{self, size, W};
use chrono::Datelike;
use eframe::egui::{self, Color32};
use std::time::Duration;

pub(crate) const PAGE_H: f32 = 270.0;
const LEFT: f32 = 37.0;
const RIGHT: f32 = 381.0;
const FLOW_TOP: f32 = 138.0;
const FLOW_BOTTOM: f32 = 250.0;
const FLOW_X0: f32 = 47.0;
const FLOW_X1: f32 = 232.0;
const FLOW_LABEL: f32 = 246.0;
const INK: Color32 = Color32::from_rgb(236, 240, 244);
const MUTED: Color32 = Color32::from_rgb(150, 158, 168);
const FAINT: Color32 = Color32::from_rgb(98, 104, 114);
const SURFACE: Color32 = Color32::from_rgb(24, 26, 30);
const GRID: Color32 = Color32::from_rgb(44, 48, 55);
const POWER: Color32 = Color32::from_rgb(255, 190, 92);
const OTHER: Color32 = Color32::from_rgb(126, 214, 165);
const REST: Color32 = Color32::from_rgb(146, 152, 162);
const PROCESS: Color32 = Color32::from_rgb(118, 196, 151);
const ROWS: usize = 7;
const FLOW_PROCESSES: usize = 6;
const PROCESS_COLORS: [Color32; FLOW_PROCESSES] = [
    Color32::from_rgb(118, 196, 151),
    Color32::from_rgb(110, 178, 250),
    Color32::from_rgb(171, 156, 245),
    Color32::from_rgb(255, 190, 92),
    Color32::from_rgb(240, 146, 170),
    Color32::from_rgb(126, 214, 165),
];

/// 桑基图的一条分支：名称、副标题、瓦数与颜色。
struct Part {
    label: String,
    detail: String,
    value: Option<f32>,
    color: Color32,
}

impl App {
    pub(crate) fn page_power(&mut self, c: &Card) {
        if c.live {
            c.ui.ctx().request_repaint_after(Duration::from_secs(1));
            if self.settings.power_view == PowerView::System {
                c.ui.ctx().request_repaint_after(Duration::from_millis(90));
            }
        }
        let view = self.settings.power_view;
        self.power_tabs(c, view);
        let sv = c.ui.ctx().animate_value_with_time(
            egui::Id::new("power-view"),
            if view == PowerView::Process { 1.0 } else { 0.0 },
            0.22,
        );
        let r = self.performance.latest.clone();
        if sv < 0.99 {
            self.power_system(&c.faded(1.0 - sv), &r);
        }
        if sv > 0.01 {
            self.power_process(&c.faded(sv), &r);
        }
        if c.live && sv > 0.01 && sv < 0.99 {
            c.ui.ctx().request_repaint();
        }
    }

    /// 与健康页同位置关系的标题切换：两段都带图标，当前段有实色底。
    fn power_tabs(&mut self, c: &Card, view: PowerView) {
        let title = c.text(15.0, 25.0, "功耗", size::TITLE, W::Bold, theme::WHITE, H::Left);
        let x0 = 15.0 + title + 8.0;
        let (w, y, h) = (64.0, 11.0, 17.0);
        c.fill(x0, y, w * 2.0 + 3.0, h, h / 2.0, Color32::from_rgb(30, 30, 33));
        let active = if view == PowerView::System { 0 } else { 1 };
        let accent = if active == 0 { POWER } else { PROCESS };
        let px = x0 + 1.5 + active as f32 * w;
        c.fill(px, y + 1.5, w, h - 3.0, (h - 3.0) / 2.0, mix(accent, Color32::from_rgb(20, 20, 22), 0.72));
        for i in 0..2 {
            let tab = PowerView::ALL[i];
            let ix = x0 + 1.5 + i as f32 * w;
            let response = c
                .hit(ix, y - 3.0, w, h + 6.0, ("power-tab", i))
                .on_hover_text(tab.label());
            let (hover, _) = c.hover_t(&response);
            let on = i == active;
            let ink = if on { theme::WHITE } else { mix(Color32::from_gray(125), Color32::from_gray(190), hover) };
            if i == 0 {
                bolt(c, ix + 12.0, y + h / 2.0, 7.5, ink);
            } else {
                process_glyph(c, ix + 12.0, y + h / 2.0, ink);
            }
            c.text(ix + 21.0, y + h / 2.0 + 3.1, tab.label(), 8.8, W::Semibold, ink, H::Left);
            if response.clicked() && !on {
                self.settings.power_view = tab;
                self.settings.save();
            }
        }
    }

    fn power_system(&self, c: &Card, r: &Reading) {
        let known = [r.power_cpu, r.power_gpu, r.power_ram, r.power_disk, r.power_network]
            .into_iter()
            .flatten()
            .sum::<f32>();
        let total = r.power_total.unwrap_or(known).max(0.0);
        let max = self.peak(|s| s.power_total, 60.0).unwrap_or(0.0).max(10.0) * 1.2;
        let detail = (r.power_cpu.is_some() || r.power_gpu.is_some())
            .then(|| format!("CPU {} · GPU {}", watts1(r.power_cpu), watts1(r.power_gpu)));
        let source = matches!(r.power_total_source, PowerSource::Platform | PowerSource::Battery)
            .then_some(r.power_total_source.label());
        self.power_summary(c, "总功耗", r.power_total, source, source_color(r.power_total_source), detail, |s| s.power_total, max);
        self.power_energy_line(c, PowerView::System);
        self.power_flow(c, &power_parts(r, total), r.power_total_source);
    }

    fn power_process(&self, c: &Card, r: &Reading) {
        let max = self.peak(|s| s.process_power_sum, 60.0).unwrap_or(0.0).max(5.0) * 1.2;
        self.power_summary(c, "进程合计", r.process_power_sum, None, PROCESS, None, |s| s.process_power_sum, max);
        self.power_energy_line(c, PowerView::Process);
        c.text(LEFT + 4.0, 140.0, "程序", 8.8, W::Regular, MUTED, H::Left);
        c.text(222.0, 140.0, "CPU", 8.8, W::Regular, MUTED, H::Right);
        c.text(272.0, 140.0, "GPU", 8.8, W::Regular, MUTED, H::Right);
        c.text(326.0, 140.0, "内存", 8.8, W::Regular, MUTED, H::Right);
        c.text(RIGHT, 140.0, "功耗（估）", 8.8, W::Regular, MUTED, H::Right);
        c.seg((LEFT, 144.0), (RIGHT, 144.0), 0.6, GRID);
        if r.by_power.is_empty() {
            let note = if r.power_total.is_some() { "暂无程序占用" } else { "等待整机功耗数据" };
            c.text(LEFT + 4.0, 170.0, note, 9.5, W::Regular, FAINT, H::Left);
            return;
        }
        for (i, program) in r.by_power.iter().take(ROWS).enumerate() {
            let base = 158.0 + i as f32 * 15.0;
            if i % 2 == 0 {
                c.fill(LEFT, base - 10.5, RIGHT - LEFT, 15.0, 4.0, alpha(INK, 0.025));
            }
            program_icon(c, LEFT + 4.0, base - 9.5, 13.0, program, PROCESS);
            c.text(
                LEFT + 23.0,
                base,
                &c.fit(&program.name, 9.5, W::Regular, 140.0),
                9.5,
                W::Regular,
                INK,
                H::Left,
            );
            c.text(222.0, base, &format!("{:.0}%", program.cpu), 9.0, W::Bold, INK, H::Right);
            let gpu = if r.process_gpu_available { format!("{:.0}%", program.gpu) } else { "—".into() };
            c.text(272.0, base, &gpu, 9.0, W::Bold, if r.process_gpu_available { INK } else { FAINT }, H::Right);
            let memory = if program.memory == 0 { "—".into() } else { human_size(program.memory) };
            c.text(326.0, base, &memory, 8.8, W::Regular, MUTED, H::Right);
            c.text(RIGHT, base, &watts1(program.power), 9.5, W::Bold, POWER, H::Right);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn power_summary(
        &self,
        c: &Card,
        title: &str,
        value: Option<f32>,
        source: Option<&str>,
        source_color: Color32,
        detail: Option<String>,
        series: impl Fn(&Reading) -> Option<f32>,
        max: f32,
    ) {
        c.fill(LEFT, 38.0, RIGHT - LEFT, 88.0, 11.0, SURFACE);
        c.stroke(LEFT + 0.5, 38.5, RIGHT - LEFT - 1.0, 87.0, 10.5, 1.0, alpha(INK, 0.06));
        c.text(LEFT + 12.0, 53.0, title, 9.0, W::Regular, MUTED, H::Left);
        if let Some(detail) = detail {
            let x = LEFT + 12.0 + c.text_w(title, 9.0, W::Regular) + 8.0;
            let width = (LEFT + 205.0 - x - 6.0).max(0.0);
            c.text(x, 53.0, &c.fit(&detail, 8.2, W::Regular, width), 8.2, W::Regular, MUTED, H::Left);
        }
        let value_text = watts1(value);
        c.text(LEFT + 12.0, 80.0, &value_text, 27.0, W::Bold, if value.is_some() { INK } else { FAINT }, H::Left);
        if let Some(source) = source {
            let x = LEFT + 12.0 + c.text_w(&value_text, 27.0, W::Bold) + 10.0;
            power_chip(c, x, 70.0, source, source_color);
        }
        c.text(LEFT + 205.0, 53.0, "最近 60 秒", 8.8, W::Regular, MUTED, H::Left);
        self.trend(c, series, max, source_color, [LEFT + 205.0, 57.0, 126.0, 46.0]);
    }

    fn power_energy_line(&self, c: &Card, view: PowerView) {
        let wh = self.performance.daily.today().max(0.0);
        let cost = wh / 1000.0 * self.settings.power_price_per_kwh.max(0.0);
        let estimated = if self.performance.daily.today_estimated() || self.performance.energy_estimated { "（估）" } else { "" };
        let text = format!(
            "今日累计{estimated} {:.3} kWh · {}{:.3}",
            wh / 1000.0,
            self.settings.power_currency.symbol(),
            cost
        );
        c.text(LEFT + 12.0, 101.0, &c.fit(&text, 8.5, W::Regular, RIGHT - LEFT - 24.0), 8.5, W::Regular, MUTED, H::Left);
        self.power_heatmap(c, view);
    }

    /// 当月 1 日到月末的每日耗电热度；今天画成圆点，未来日期留空位。
    fn power_heatmap(&self, c: &Card, view: PowerView) {
        let days = self.performance.daily.month();
        let max = days.iter().map(|(_, wh)| *wh).fold(0.0, f64::max).max(0.001);
        let (cell, gap) = (7.0, 2.0);
        let width = days.len() as f32 * cell + days.len().saturating_sub(1) as f32 * gap;
        let x0 = RIGHT - 12.0 - width;
        let y = 108.0;
        let today = chrono::Local::now().date_naive();
        c.text(LEFT + 12.0, 115.0, &format!("{} 月", today.month()), 8.0, W::Regular, FAINT, H::Left);
        for (i, (date, wh)) in days.iter().enumerate() {
            let x = x0 + i as f32 * (cell + gap);
            if *date > today {
                c.fill(x, y, cell, cell, 1.2, Color32::from_rgb(31, 34, 39));
                continue;
            }
            let t = (wh / max).clamp(0.0, 1.0).powf(1.25) as f32;
            let color = if *wh <= 0.0 {
                Color32::from_rgb(39, 42, 48)
            } else {
                mix(Color32::from_rgb(52, 45, 30), POWER, 0.18 + 0.82 * t)
            };
            let response = c.hit(x, y, cell, cell, ("power-day", view.key(), i));
            if *date == today {
                c.circle(x + cell / 2.0, y + cell / 2.0, cell / 2.0 + 0.9, alpha(POWER, 0.35));
                c.circle(x + cell / 2.0, y + cell / 2.0, cell / 2.0, color);
            } else {
                c.fill(x, y, cell, cell, 1.2, color);
            }
            response.on_hover_text(format!("{} · {:.3} kWh", date.format("%m-%d"), wh / 1000.0));
        }
    }

    /// 从整机功率柱分出的桑基带：粗细按瓦数，颜色从来源色渐变到程序色。
    fn power_flow(&self, c: &Card, parts: &[Part], source: PowerSource) {
        c.fill(LEFT, FLOW_TOP - 4.0, RIGHT - LEFT, FLOW_BOTTOM - FLOW_TOP + 8.0, 10.0, SURFACE);
        c.stroke(
            LEFT + 0.5,
            FLOW_TOP - 3.5,
            RIGHT - LEFT - 1.0,
            FLOW_BOTTOM - FLOW_TOP + 7.0,
            9.5,
            1.0,
            alpha(INK, 0.05),
        );
        let step = (FLOW_BOTTOM - FLOW_TOP) / parts.len() as f32;
        let center = (FLOW_TOP + FLOW_BOTTOM) / 2.0;
        let max_value = parts.iter().filter_map(|part| part.value).fold(0.0, f32::max).max(0.001);
        let unit = step * 0.72 / max_value;
        let source_color = source_color(source);
        c.fill(42.0, FLOW_TOP, 5.0, FLOW_BOTTOM - FLOW_TOP, 2.5, alpha(source_color, 0.9));
        let time = c.ui.ctx().input(|input| input.time) as f32;
        for (i, part) in parts.iter().enumerate() {
            let row = FLOW_TOP + step * (i as f32 + 0.5);
            let Some(value) = part.value.filter(|value| value.is_finite() && *value > 0.0) else {
                flow_label(c, row, part);
                continue;
            };
            let thick = (value * unit).clamp(1.5, step * 0.78);
            let source_y = center + (row - center) * 0.8;
            flow_band(c, FLOW_X0, source_y, FLOW_X1, row, thick / 2.0, tint(source_color, 70), tint(part.color, 150));
            for dot in 0..2 {
                let u = (time * 0.16 + dot as f32 * 0.5 + i as f32 * 0.17).rem_euclid(1.0);
                let x = FLOW_X0 + (FLOW_X1 - FLOW_X0) * u;
                let y = source_y + (row - source_y) * (u * u * (3.0 - 2.0 * u));
                let fade = (std::f32::consts::PI * u).sin().powf(0.7);
                c.circle(x, y, 1.25, alpha(mix(part.color, Color32::WHITE, 0.55), 0.7 * fade));
            }
            let cap = thick.max(2.5);
            c.fill(FLOW_X1, row - cap / 2.0, 4.5, cap, 2.2, alpha(part.color, 0.95));
            flow_label(c, row, part);
        }
    }

    pub(crate) fn power_settings(&mut self, ui: &mut egui::Ui) {
        use crate::island::settings::{settings_card, settings_control_row_right, settings_hint, settings_label};
        settings_label(ui, "电费");
        settings_card(ui, |ui| {
            let old = self.settings.power_currency;
            let mut currency = old;
            settings_control_row_right(ui, "币种", |ui| {
                egui::ComboBox::from_id_salt("power-currency")
                    .width(150.0)
                    .selected_text(currency.label())
                    .show_ui(ui, |ui| {
                        for option in PowerCurrency::ALL {
                            ui.selectable_value(&mut currency, option, option.label());
                        }
                    });
            });
            let mut price = self.settings.power_price_per_kwh;
            if currency != old {
                if (price - old.default_price()).abs() < 0.0001 {
                    price = currency.default_price();
                }
                self.settings.power_currency = currency;
            }
            settings_control_row_right(ui, "电价", |ui| {
                ui.horizontal(|ui| {
                    ui.label(currency.symbol());
                    ui.add_sized(
                        [120.0, 28.0],
                        egui::DragValue::new(&mut price)
                            .range(0.0..=10_000.0)
                            .speed(0.01)
                            .suffix(" /kWh")
                            .min_decimals(3)
                            .max_decimals(4),
                    );
                });
            });
            self.settings.power_price_per_kwh = price;
            settings_hint(ui, "按今日累计电量计费。");
        });
        settings_label(ui, "用电记录");
        settings_card(ui, |ui| {
            let ctx = ui.ctx().clone();
            self.performance.daily.ensure_loaded();
            let today = chrono::Local::now().date_naive();
            let current = chrono::NaiveDate::from_ymd_opt(today.year(), today.month(), 1).expect("当月 1 号");
            let earliest = self
                .performance
                .daily
                .first()
                .map(|date| chrono::NaiveDate::from_ymd_opt(date.year(), date.month(), 1).expect("最早月份"))
                .unwrap_or(current);
            let state = egui::Id::new("power-calendar-month");
            let mut month = ui
                .data(|data| data.get_temp::<chrono::NaiveDate>(state))
                .unwrap_or(current)
                .clamp(earliest, current);

            let ink = if ui.is_enabled() { settings_color(&ctx, Color32::from_gray(228), Color32::from_rgb(42, 47, 55)) } else { settings_color(&ctx, Color32::from_gray(95), Color32::from_gray(165)) };
            let muted = settings_color(&ctx, Color32::from_gray(148), Color32::from_gray(115));
            let faint = settings_color(&ctx, Color32::from_gray(80), Color32::from_gray(178));
            let accent = if ui.is_enabled() { settings_color(&ctx, POWER, Color32::from_rgb(196, 130, 30)) } else { faint };
            let cell_bg = settings_color(&ctx, Color32::from_rgb(42, 42, 46), Color32::from_rgb(246, 247, 250));
            let price = self.settings.power_price_per_kwh;
            let symbol = self.settings.power_currency.symbol();

            let mut year = month.year();
            let mut month_no = month.month();
            let mut nav = 0i64;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let arrow = |ui: &mut egui::Ui, glyph: &str, enabled: bool| -> bool {
                    let (rect, response) = ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::click());
                    if enabled && response.hovered() {
                        ui.painter().rect_filled(rect, 7.0, settings_color(&ctx, Color32::from_rgb(48, 48, 52), Color32::from_rgb(233, 236, 241)));
                    }
                    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, glyph, egui::FontId::proportional(17.0), if enabled { ink } else { faint });
                    enabled && response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
                };
                if arrow(ui, "‹", month > earliest) {
                    nav = -1;
                }
                egui::ComboBox::from_id_salt("power-calendar-year")
                    .width(84.0)
                    .selected_text(format!("{year} 年"))
                    .show_ui(ui, |ui| {
                        for option in earliest.year()..=current.year() {
                            ui.selectable_value(&mut year, option, format!("{option} 年"));
                        }
                    });
                let min_month = if year == earliest.year() { earliest.month() } else { 1 };
                let max_month = if year == current.year() { current.month() } else { 12 };
                month_no = month_no.clamp(min_month, max_month);
                egui::ComboBox::from_id_salt("power-calendar-month")
                    .width(70.0)
                    .selected_text(format!("{month_no} 月"))
                    .show_ui(ui, |ui| {
                        for option in min_month..=max_month {
                            ui.selectable_value(&mut month_no, option, format!("{option} 月"));
                        }
                    });
                if arrow(ui, "›", month < current) {
                    nav = 1;
                }
                let shown = if nav < 0 {
                    month.checked_sub_months(chrono::Months::new(1)).unwrap_or(month)
                } else if nav > 0 {
                    month.checked_add_months(chrono::Months::new(1)).unwrap_or(month)
                } else {
                    chrono::NaiveDate::from_ymd_opt(year, month_no, 1).unwrap_or(month)
                }
                .clamp(earliest, current);
                let total = self.performance.daily.month_total(shown);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(format!("{:.3} kWh · {symbol}{:.3}", total / 1000.0, total / 1000.0 * price))
                            .size(11.5)
                            .color(muted),
                    );
                });
                month = shown;
            });
            ui.data_mut(|data| data.insert_temp(state, month));

            let next = month.checked_add_months(chrono::Months::new(1)).expect("下月 1 号");
            let days = next.signed_duration_since(month).num_days();
            let max = (0..days)
                .map(|offset| self.performance.daily.day(month + chrono::Duration::days(offset)))
                .fold(0.0f64, f64::max)
                .max(0.001);
            let width = ui.available_width();
            let gap = 4.0;
            let cell_w = (width - gap * 6.0) / 7.0;
            let head_h = 22.0;
            let row_h = 52.0;
            let (rect, _) = ui.allocate_exact_size(egui::vec2(width, head_h + row_h * 6.0 + gap * 5.0), egui::Sense::hover());
            let painter = ui.painter_at(rect);
            for (i, label) in ["一", "二", "三", "四", "五", "六", "日"].iter().enumerate() {
                painter.text(
                    egui::pos2(rect.left() + (cell_w + gap) * i as f32 + cell_w / 2.0, rect.top() + 11.0),
                    egui::Align2::CENTER_CENTER,
                    label,
                    egui::FontId::proportional(10.5),
                    muted,
                );
            }
            let grid_top = rect.top() + head_h;
            let offset = i64::from(month.weekday().num_days_from_monday());
            let start = month - chrono::Duration::days(offset);
            for i in 0..42i64 {
                let date = start + chrono::Duration::days(i);
                let x = rect.left() + (i % 7) as f32 * (cell_w + gap);
                let y = grid_top + (i / 7) as f32 * (row_h + gap);
                let cell = egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(cell_w, row_h));
                let in_month = date.year() == month.year() && date.month() == month.month();
                let future = date > today;
                let wh = self.performance.daily.day(date);
                if in_month {
                    let heat = if wh > 0.0 && !future { (wh / max).clamp(0.0, 1.0).powf(1.2) as f32 } else { 0.0 };
                    let bg = if heat > 0.0 { mix(cell_bg, accent, 0.06 + 0.20 * heat) } else { cell_bg };
                    painter.rect_filled(cell, 7.0, bg);
                    if date == today {
                        painter.rect_stroke(cell, 7.0, egui::Stroke::new(1.2, accent), egui::StrokeKind::Inside);
                    }
                }
                let day_color = if in_month && !future { ink } else { faint };
                painter.text(
                    egui::pos2(cell.center().x, y + 12.0),
                    egui::Align2::CENTER_CENTER,
                    date.day().to_string(),
                    egui::FontId::proportional(10.5),
                    day_color,
                );
                if in_month && !future && wh > 0.0 {
                    let kwh = wh / 1000.0;
                    painter.text(
                        egui::pos2(cell.center().x, y + 29.0),
                        egui::Align2::CENTER_CENTER,
                        format!("{kwh:.3} kWh"),
                        egui::FontId::proportional(9.0),
                        if date == today { accent } else { ink },
                    );
                    painter.text(
                        egui::pos2(cell.center().x, y + 41.0),
                        egui::Align2::CENTER_CENTER,
                        format!("{symbol}{:.3}", kwh * price),
                        egui::FontId::proportional(8.5),
                        muted,
                    );
                }
                if in_month {
                    let tip = if !future && wh > 0.0 {
                        format!("{} · {:.3} kWh · {symbol}{:.3}", date.format("%Y-%m-%d"), wh / 1000.0, wh / 1000.0 * price)
                    } else {
                        date.format("%Y-%m-%d").to_string()
                    };
                    ui.interact(cell, ui.id().with(("power-calendar", i)), egui::Sense::hover()).on_hover_text(tip);
                }
            }
        });
    }
}

/// 系统视图的流出对象：功耗最高的几个程序，剩余归入「其他」。
fn power_parts(r: &Reading, total: f32) -> Vec<Part> {
    let mut parts: Vec<Part> = r
        .by_power
        .iter()
        .filter_map(|program| {
            let value = program.power.filter(|value| value.is_finite() && *value > 0.0)?;
            Some((program, value))
        })
        .take(FLOW_PROCESSES)
        .enumerate()
        .map(|(index, (program, value))| Part {
            label: program.name.clone(),
            detail: format!("占 {:.0}%", (value / total.max(0.001) * 100.0).clamp(0.0, 100.0)),
            value: Some(value),
            color: PROCESS_COLORS[index],
        })
        .collect();
    let shown = parts.iter().filter_map(|part| part.value).sum::<f32>();
    parts.push(Part {
        label: "其他".into(),
        detail: if parts.is_empty() { "等待进程数据" } else { "内存·磁盘·网络" }.into(),
        value: (total > 0.0).then_some((total - shown).max(0.0)),
        color: REST,
    });
    parts
}

fn flow_label(c: &Card, row: f32, part: &Part) {
    let base = row + 3.2;
    c.text(FLOW_LABEL, base, &part.label, 9.0, W::Semibold, INK, H::Left);
    let detail_x = FLOW_LABEL + c.text_w(&part.label, 9.0, W::Semibold) + 6.0;
    let detail_w = (RIGHT - 48.0 - detail_x).max(0.0);
    c.text(detail_x, base, &c.fit(&part.detail, 8.2, W::Regular, detail_w), 8.2, W::Regular, FAINT, H::Left);
    let ink = if part.value.is_some() { INK } else { FAINT };
    c.text(RIGHT, base, &watts1(part.value), 9.5, W::Bold, ink, H::Right);
}

/// 一条恒定宽度的流带，纵向用 smoothstep 从来源位置弯到目标行。
/// 上下各留一条透明羽化边，避免网格边缘出现锯齿。
fn flow_band(c: &Card, x0: f32, y0: f32, x1: f32, y1: f32, half: f32, from: Color32, to: Color32) {
    const STEPS: usize = 64;
    const FEATHER: f32 = 0.8;
    let mut mesh = egui::Mesh::default();
    for i in 0..=STEPS {
        let u = i as f32 / STEPS as f32;
        let x = x0 + (x1 - x0) * u;
        let y = y0 + (y1 - y0) * (u * u * (3.0 - 2.0 * u));
        let color = blend(from, to, u);
        mesh.colored_vertex(c.pos(x, y - half - FEATHER), Color32::TRANSPARENT);
        mesh.colored_vertex(c.pos(x, y - half), color);
        mesh.colored_vertex(c.pos(x, y + half), color);
        mesh.colored_vertex(c.pos(x, y + half + FEATHER), Color32::TRANSPARENT);
    }
    for i in 0..STEPS as u32 {
        let at = i * 4;
        mesh.add_triangle(at, at + 1, at + 5);
        mesh.add_triangle(at, at + 5, at + 4);
        mesh.add_triangle(at + 1, at + 2, at + 6);
        mesh.add_triangle(at + 1, at + 6, at + 5);
        mesh.add_triangle(at + 2, at + 3, at + 7);
        mesh.add_triangle(at + 2, at + 7, at + 6);
    }
    c.painter.add(egui::Shape::mesh(mesh));
}

fn tint(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

fn blend(from: Color32, to: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        lerp(from.r(), to.r()),
        lerp(from.g(), to.g()),
        lerp(from.b(), to.b()),
        lerp(from.a(), to.a()),
    )
}

fn source_color(source: PowerSource) -> Color32 {
    match source {
        PowerSource::Platform => OTHER,
        PowerSource::Battery => theme::YELLOW,
        PowerSource::Components => POWER,
        PowerSource::None => FAINT,
    }
}

fn bolt(c: &Card, cx: f32, cy: f32, s: f32, color: Color32) {
    c.poly(
        &[
            (cx + 0.35 * s, cy - 1.25 * s),
            (cx - 0.75 * s, cy + 0.2 * s),
            (cx - 0.1 * s, cy + 0.2 * s),
            (cx - 0.35 * s, cy + 1.25 * s),
            (cx + 0.8 * s, cy - 0.35 * s),
            (cx + 0.15 * s, cy - 0.35 * s),
        ],
        color,
    );
}

fn process_glyph(c: &Card, cx: f32, cy: f32, color: Color32) {
    c.fill(cx - 6.0, cy - 5.0, 12.0, 2.0, 1.0, color);
    c.fill(cx - 6.0, cy - 1.0, 9.0, 2.0, 1.0, color);
    c.fill(cx - 6.0, cy + 3.0, 6.0, 2.0, 1.0, color);
}

fn power_chip(c: &Card, x: f32, cy: f32, text: &str, color: Color32) {
    let w = c.text_w(text, 8.5, W::Semibold) + 14.0;
    c.fill(x, cy - 8.0, w, 16.0, 8.0, alpha(color, 0.14));
    c.centered_text(x + 7.0, cy, text, 8.5, W::Semibold, color, H::Left);
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Pos2, Rect, Vec2};

    #[test]
    fn process_flow_balances_total_with_other_bucket() {
        let program = |name: &str, power: f32| crate::performance::Process {
            name: name.into(),
            power: Some(power),
            ..Default::default()
        };
        let reading = Reading {
            by_power: vec![program("a", 20.), program("b", 5.)],
            ..Default::default()
        };
        let parts = power_parts(&reading, 40.);
        assert_eq!(parts.len(), 3);
        assert_eq!((parts[0].label.as_str(), parts[2].label.as_str()), ("a", "其他"));
        assert_eq!(parts[2].value, Some(15.));
        let sum = parts.iter().filter_map(|part| part.value).sum::<f32>();
        assert!((sum - 40.).abs() < 0.01);
    }

    #[test]
    fn flow_band_spans_source_and_target_rows() {
        let ctx = egui::Context::default();
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(420.0, 300.0))),
            ..Default::default()
        };
        let output = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let c = Card::new(ui, Pos2::ZERO, ui.max_rect());
                flow_band(&c, 47.0, 100.0, 232.0, 150.0, 4.0, tint(PROCESS_COLORS[0], 70), tint(PROCESS_COLORS[1], 150));
            });
        });
        let mesh = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Mesh(mesh) if mesh.vertices.len() == 260 => Some(mesh),
                _ => None,
            })
            .expect("桑基带应绘制为 65 段、带上下羽化边的网格");
        let xs = mesh.vertices.iter().map(|v| v.pos.x).fold((f32::INFINITY, f32::NEG_INFINITY), |(min, max), x| (min.min(x), max.max(x)));
        assert!((xs.0 - 47.0).abs() < 0.01 && (xs.1 - 232.0).abs() < 0.01);
        let ys: Vec<f32> = mesh.vertices.iter().map(|v| v.pos.y).collect();
        assert!(ys.iter().any(|y| (*y - 96.0).abs() < 0.01));
        assert!(ys.iter().any(|y| (*y - 154.0).abs() < 0.01));
    }
}
