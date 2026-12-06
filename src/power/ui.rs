//! 功耗页：整机功率拆分、最近一分钟曲线与进程功耗分摊。

use crate::island::App;
use crate::model::human_size;
use crate::performance::ui::{program_icon, watts1};
use crate::performance::{PowerCurrency, PowerSource, PowerView, Reading};
use crate::visuals::paint::{alpha, mix, Card, H};
use crate::visuals::theme::{self, size, W};
use eframe::egui::{self, Color32};
use std::time::Duration;

pub(crate) const PAGE_H: f32 = 270.0;
const LEFT: f32 = 37.0;
const RIGHT: f32 = 381.0;
const CARD_W: f32 = 110.0;
const CARD_GAP: f32 = 7.0;
const INK: Color32 = Color32::from_rgb(236, 240, 244);
const MUTED: Color32 = Color32::from_rgb(150, 158, 168);
const FAINT: Color32 = Color32::from_rgb(98, 104, 114);
const SURFACE: Color32 = Color32::from_rgb(24, 26, 30);
const GRID: Color32 = Color32::from_rgb(44, 48, 55);
const POWER: Color32 = Color32::from_rgb(255, 190, 92);
const CPU: Color32 = crate::performance::ui::CPU_COLOR;
const GPU: Color32 = Color32::from_rgb(171, 156, 245);
const RAM: Color32 = Color32::from_rgb(233, 189, 117);
const DISK: Color32 = Color32::from_rgb(240, 146, 170);
const NET: Color32 = Color32::from_rgb(110, 178, 250);
const OTHER: Color32 = Color32::from_rgb(126, 214, 165);
const PROCESS: Color32 = Color32::from_rgb(118, 196, 151);
const ROWS: usize = 7;

impl App {
    pub(crate) fn page_power(&mut self, c: &Card) {
        if c.live {
            c.ui.ctx().request_repaint_after(Duration::from_secs(1));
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
        let max = self.peak(|s| s.power_total, 60.0).unwrap_or(0.0).max(10.0) * 1.2;
        let title = match r.power_total_source {
            PowerSource::Platform => "平台功耗",
            PowerSource::Battery => "电池放电",
            PowerSource::Components => "已知部件合计",
            PowerSource::None => "整机功耗",
        };
        self.power_summary(
            c,
            title,
            r.power_total,
            r.power_total_source.label(),
            source_color(r.power_total_source),
            |s| s.power_total,
            max,
        );
        self.power_energy_line(c);

        let total = r.power_total.unwrap_or(known).max(0.001);
        let disk_mbps = r.disk.iter().flatten().sum::<f32>() / 1_048_576.0;
        let net_mbps = r.network.iter().flatten().sum::<f32>() / 1_048_576.0;
        let cards = [
            ("CPU 封装", r.power_cpu, CPU, r.cpu.map_or_else(|| "—".into(), |v| format!("负载 {v:.0}%"))),
            ("GPU", r.power_gpu, GPU, r.gpu.map_or_else(|| "—".into(), |v| format!("负载 {v:.0}%"))),
            (
                "内存",
                r.power_ram,
                RAM,
                r.ram().map_or_else(|| "—".into(), |v| format!("占用 {v:.0}%")),
            ),
            ("磁盘（估）", r.power_disk, DISK, if r.power_disk.is_some() { format!("{disk_mbps:.1} MB/s") } else { "—".into() }),
            ("网络（估）", r.power_network, NET, if r.power_network.is_some() { format!("{net_mbps:.1} MB/s") } else { "—".into() }),
            (
                "其他（估）",
                r.power_other,
                OTHER,
                r.power_other.map_or_else(|| "—".into(), |v| format!("占 {:.0}%", (v / total * 100.0).clamp(0.0, 100.0))),
            ),
        ];
        for (i, (label, value, color, detail)) in cards.into_iter().enumerate() {
            let x = LEFT + (i % 3) as f32 * (CARD_W + CARD_GAP);
            let y = 134.0 + (i / 3) as f32 * 58.0;
            self.power_component(c, x, y, CARD_W, 54.0, label, value, total, color, &detail);
        }
    }

    fn power_process(&self, c: &Card, r: &Reading) {
        let max = self.peak(|s| s.process_power_sum, 60.0).unwrap_or(0.0).max(5.0) * 1.2;
        self.power_summary(
            c,
            "进程合计",
            r.process_power_sum,
            "按占用分摊（估）",
            PROCESS,
            |s| s.process_power_sum,
            max,
        );
        self.power_energy_line(c);
        c.text(
            LEFT,
            134.0,
            &c.fit(&coverage_note(r), 8.5, W::Regular, RIGHT - LEFT),
            8.5,
            W::Regular,
            MUTED,
            H::Left,
        );
        c.text(LEFT + 4.0, 150.0, "程序", 8.8, W::Regular, MUTED, H::Left);
        c.text(222.0, 150.0, "CPU", 8.8, W::Regular, MUTED, H::Right);
        c.text(272.0, 150.0, "GPU", 8.8, W::Regular, MUTED, H::Right);
        c.text(326.0, 150.0, "内存", 8.8, W::Regular, MUTED, H::Right);
        c.text(RIGHT, 150.0, "功耗（估）", 8.8, W::Regular, MUTED, H::Right);
        c.seg((LEFT, 154.0), (RIGHT, 154.0), 0.6, GRID);
        if r.by_power.is_empty() {
            let note = if r.power_total.is_some() { "暂无程序占用" } else { "等待整机功耗数据" };
            c.text(LEFT + 4.0, 178.0, note, 9.5, W::Regular, FAINT, H::Left);
            return;
        }
        for (i, program) in r.by_power.iter().take(ROWS).enumerate() {
            let base = 168.0 + i as f32 * 15.0;
            if i % 2 == 0 {
                c.fill(LEFT, base - 11.0, RIGHT - LEFT, 15.0, 4.0, alpha(INK, 0.025));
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
        source: &str,
        source_color: Color32,
        series: impl Fn(&Reading) -> Option<f32>,
        max: f32,
    ) {
        c.fill(LEFT, 38.0, RIGHT - LEFT, 72.0, 11.0, SURFACE);
        c.stroke(LEFT + 0.5, 38.5, RIGHT - LEFT - 1.0, 71.0, 10.5, 1.0, alpha(INK, 0.06));
        c.text(LEFT + 12.0, 53.0, title, 9.0, W::Regular, MUTED, H::Left);
        c.text(LEFT + 12.0, 80.0, &watts1(value), 27.0, W::Bold, if value.is_some() { INK } else { FAINT }, H::Left);
        power_chip(c, LEFT + 12.0, 97.0, source, source_color);
        c.text(LEFT + 177.0, 53.0, "最近 60 秒", 8.8, W::Regular, MUTED, H::Left);
        self.trend(c, series, max, source_color, [LEFT + 177.0, 57.0, 154.0, 46.0]);
    }

    fn power_energy_line(&self, c: &Card) {
        let wh = self.performance.energy_wh.max(0.0);
        let cost = wh / 1000.0 * self.settings.power_price_per_kwh.max(0.0);
        let estimated = if self.performance.energy_estimated { "（估）" } else { "" };
        let text = format!(
            "整机本次运行{estimated} {} · {}{:.2}",
            format_energy(wh),
            self.settings.power_currency.symbol(),
            cost
        );
        c.text(LEFT, 116.0, &c.fit(&text, 8.5, W::Regular, RIGHT - LEFT), 8.5, W::Regular, MUTED, H::Left);
    }

    #[allow(clippy::too_many_arguments)]
    fn power_component(
        &self,
        c: &Card,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        label: &str,
        value: Option<f32>,
        total: f32,
        color: Color32,
        detail: &str,
    ) {
        c.fill(x, y, w, h, 8.0, SURFACE);
        c.stroke(x + 0.5, y + 0.5, w - 1.0, h - 1.0, 7.5, 0.8, alpha(color, 0.18));
        c.text(x + 9.0, y + 16.0, label, 9.0, W::Regular, MUTED, H::Left);
        c.text(x + w - 9.0, y + 16.0, &watts1(value), 9.5, W::Bold, if value.is_some() { INK } else { FAINT }, H::Right);
        c.fill(x + 9.0, y + 27.0, w - 18.0, 4.0, 2.0, alpha(color, 0.12));
        if let Some(value) = value.filter(|value| *value > 0.0) {
            let fill = ((value / total).clamp(0.0, 1.0) * (w - 18.0)).max(2.0);
            c.fill(x + 9.0, y + 27.0, fill, 4.0, 2.0, color);
        }
        c.text(x + 9.0, y + 45.0, &c.fit(detail, 8.2, W::Regular, w - 18.0), 8.2, W::Regular, FAINT, H::Left);
    }

    pub(crate) fn power_settings(&mut self, ui: &mut egui::Ui) {
        use crate::island::settings::{settings_card, settings_control_row_right, settings_hint, settings_label, settings_segmented};
        settings_label(ui, "展开页");
        settings_card(ui, |ui| {
            settings_segmented(ui, &mut self.settings.power_view, &PowerView::ALL.map(|view| (view, view.label())), 72.0);
            settings_hint(ui, "打开功耗页时先显示的视图。");
        });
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
                            .min_decimals(2)
                            .max_decimals(4),
                    );
                });
            });
            self.settings.power_price_per_kwh = price;
            settings_hint(ui, "按本次运行累计电量计费。");
        });
    }
}

fn format_energy(wh: f64) -> String {
    if wh < 1_000.0 {
        format!("{wh:.1} Wh")
    } else if wh < 1_000_000.0 {
        format!("{:.2} kWh", wh / 1_000.0)
    } else {
        format!("{:.2} MWh", wh / 1_000_000.0)
    }
}

fn source_color(source: PowerSource) -> Color32 {
    match source {
        PowerSource::Platform => OTHER,
        PowerSource::Battery => theme::YELLOW,
        PowerSource::Components => POWER,
        PowerSource::None => FAINT,
    }
}

fn coverage_note(r: &Reading) -> String {
    let cpu = r
        .process_cpu_sum
        .zip(r.cpu)
        .filter(|(_, system)| *system > 0.1)
        .map(|(process, system)| format!("{:.0}%", (process / system * 100.0).clamp(0.0, 100.0)))
        .unwrap_or_else(|| "—".into());
    let gpu = if r.process_gpu_available {
        r.process_gpu_sum
            .zip(r.gpu)
            .filter(|(_, system)| *system > 0.1)
            .map(|(process, system)| format!("{:.0}%", (process / system * 100.0).clamp(0.0, 100.0)))
            .unwrap_or_else(|| "—".into())
    } else {
        "—".into()
    };
    format!("CPU 覆盖 {cpu} · GPU {gpu}")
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
