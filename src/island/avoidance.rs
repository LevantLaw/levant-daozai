//! 避让设置与正在运行的应用选择。
use eframe::egui::{self,Color32,Rect,Vec2};
use crate::{island::extras::{setting_row,setting_row_nested,settings_group_fold_switch,settings_hint},model::{Candidate,Settings,contains_app,same_app}};
use std::sync::mpsc::{self,Receiver};

#[derive(Default)]
pub(crate) struct Picker {
    pub(crate) open:bool,
    pub(crate) entries:Vec<Candidate>,
    query:String,
    selected:Option<String>,
    rx:Option<Receiver<Result<Vec<Candidate>,String>>>,
    error:String,
    icons:crate::os::icons::Cache,
    /// 「全部添加」先进入确认状态，再点一次「确定添加」才真正添加。
    confirm_all:bool,
}
impl Picker {
    fn refresh(&mut self,ctx:&egui::Context) {
        if self.rx.is_some(){return;}
        let (tx,rx)=mpsc::channel();self.rx=Some(rx);self.error.clear();self.selected=None;
        let ctx=ctx.clone();
        std::thread::spawn(move||{
            #[cfg(windows)] let result=crate::os::foreground::avoidance_windows();
            #[cfg(not(windows))] let result=Err("应用选择仅支持 Windows".into());
            let _=tx.send(result);ctx.request_repaint();
        });
    }
    fn icon(&mut self,ui:&egui::Ui,rect:Rect,path:&str,name:&str) {
        if let Some(texture)=self.icons.get(ui.ctx(),std::path::Path::new(path)).and_then(|p|p.image) {
            ui.painter().image(texture.id(),rect,Rect::from_min_max(egui::Pos2::ZERO,egui::pos2(1.0,1.0)),Color32::WHITE);
        }else{
            ui.painter().rect_filled(rect,7.0,ui.visuals().widgets.inactive.bg_fill);
            ui.painter().text(rect.center(),egui::Align2::CENTER_CENTER,name.chars().next().unwrap_or('▦'),crate::visuals::theme::font(17.0,crate::visuals::theme::W::Semibold),ui.visuals().text_color());
        }
    }
    /// 渲染「避让」卡片：全屏时隐藏、截图排除，以及窗口最大化避让折叠区
    /// （常用浏览器、游戏全屏防误触与自定义应用）。
    /// 返回截图排除的新请求，由外壳应用后回写设置。
    pub(crate) fn section(&mut self,ui:&mut egui::Ui,settings:&mut Settings,error:Option<&str>)->Option<bool> {
        setting_row(ui,"全屏时隐藏","窗口盖住整块屏幕时整岛隐藏，期间不弹提醒、不抢焦点",&mut settings.hide_fullscreen);
        ui.separator();
        #[cfg(windows)] let supported=crate::os::native::Window::capture_exclusion_supported();
        #[cfg(not(windows))] let supported=false;
        let mut enabled=settings.exclude_from_capture;
        ui.add_enabled_ui(supported,|ui|{
            setting_row(ui,"截图和录屏中隐藏","桌面上照常显示，支持的截图和录屏工具会略过岛仔",&mut enabled);
        });
        if let Some(error)=error.or((!supported).then_some("当前系统不支持在截图和录屏中隐藏岛仔。")) {
            settings_hint(ui,error);
        }
        let request=(enabled!=settings.exclude_from_capture).then_some(enabled);
        ui.add_space(6.0);
        ui.separator();
        ui.add_space(2.0);
        let mut picker=false;
        settings_group_fold_switch(ui,"avoidance-maximized","窗口最大化避让",&mut settings.browser_minimal,
            |ui,on|{
                let mut used=false;
                if ui.add_enabled(on,egui::Button::new("＋ 添加应用")).clicked(){picker=true;used=true;}
                used
            },
            |ui,on|{
                ui.horizontal(|ui|{
                    ui.add_space(12.0);
                    ui.vertical(|ui|{
                        ui.set_width(ui.available_width());
                        ui.add_enabled_ui(on,|ui|{
                            setting_row_nested(ui,"常用浏览器","",&mut settings.avoid_browsers);
                        });
                        ui.separator();
                        // 游戏全屏与窗口最大化是两种触发条件，不受上面的总开关影响。
                        setting_row_nested(ui,"游戏全屏防误触","",&mut settings.fullscreen_game_guard);
                        ui.separator();
                        ui.add_enabled_ui(on,|ui|{
                            self.custom_apps(ui,&mut settings.avoid_apps);
                        });
                    });
                });
            });
        if picker{self.open_picker(ui.ctx());}
        request
    }
    /// 从折叠标题行打开应用选择。
    pub(crate) fn open_picker(&mut self,ctx:&egui::Context) {
        self.open=true;self.query.clear();self.refresh(ctx);
    }
    /// 自定义应用名单：每行一个应用，删除键靠右。
    fn custom_apps(&mut self,ui:&mut egui::Ui,apps:&mut Vec<(String,String)>) {
        if apps.is_empty(){ui.label(egui::RichText::new("还没有自定义应用。点「＋ 添加应用」从正在运行的应用里选择。").size(11.5).weak());}
        let mut remove=None;
        for index in 0..apps.len() {
            let (path,name)=apps[index].clone();
            if index>0{ui.separator();}
            ui.horizontal(|ui|{
                let (rect,_)=ui.allocate_exact_size(Vec2::splat(28.0),egui::Sense::hover());
                self.icon(ui,rect,&path,&name);
                let width=(ui.available_width()-76.0).max(80.0);
                ui.allocate_ui_with_layout(egui::vec2(width,38.0),egui::Layout::top_down(egui::Align::LEFT),|ui|{
                    ui.add(egui::Label::new(egui::RichText::new(&name).size(13.0)).truncate());
                    ui.add(egui::Label::new(egui::RichText::new(&path).size(11.0).weak()).truncate());
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                    if ui.button("删除").clicked(){remove=Some(index);}
                });
            }).response.on_hover_text(format!("{name}\n{path}"));
        }
        if let Some(index)=remove{apps.remove(index);}
    }
    fn reason(app:&Candidate,settings:&Settings)->Option<&'static str> {
        if settings.avoid_browsers && app.browser {Some("浏览器规则已覆盖")}
        else if contains_app(&settings.avoid_apps,&app.path){Some("已添加")}else{None}
    }
    pub(crate) fn dialog(&mut self,ctx:&egui::Context,settings:&mut Settings) {
        if !self.open{return;}
        if let Some(rx)=&self.rx {
            match rx.try_recv() {
                Ok(result)=>{self.rx=None;match result{Ok(entries)=>self.entries=entries,Err(error)=>self.error=error}},
                Err(mpsc::TryRecvError::Disconnected)=>{self.rx=None;self.error="无法读取应用列表，请刷新重试".into();},
                _=>{},
            }
        }
        let mut close=false;
        let response=egui::Modal::new(egui::Id::new("avoidance-picker"))
            .frame(crate::island::extras::settings_modal_frame(ctx)).backdrop_color(Color32::from_black_alpha(110)).show(ctx,|ui|{
            ui.visuals_mut().override_text_color=Some(crate::island::settings_theme::color(ctx,Color32::from_gray(235),Color32::from_gray(30)));
            ui.set_width(410.0);
            if crate::island::extras::settings_modal_title(ui,"添加应用"){close=true;}
            ui.label(egui::RichText::new("选择正在运行的应用，添加后自动记住。").size(12.0).weak());
            ui.add_space(12.0);
            ui.add(egui::TextEdit::singleline(&mut self.query).hint_text("搜索应用或窗口标题").desired_width(f32::INFINITY));
            ui.add_space(8.0);
            if !self.error.is_empty(){ui.colored_label(ui.visuals().error_fg_color,&self.error);}
            if self.rx.is_some(){ui.horizontal(|ui|{ui.spinner();ui.label("正在读取应用…");});}
            let query=self.query.trim().to_lowercase();
            let entries:Vec<_>=self.entries.iter().filter(|a|a.name.to_lowercase().contains(&query)||a.title.to_lowercase().contains(&query)).cloned().collect();
            egui::ScrollArea::vertical().id_salt("avoidance-apps").max_height((ctx.screen_rect().height()-250.0).clamp(100.0,285.0)).show(ui,|ui|{
                if entries.is_empty() && self.rx.is_none(){ui.label("未找到匹配的应用，请先打开应用后刷新。");}
                for app in &entries {
                    let reason=Self::reason(app,settings);
                    let (rect,response)=ui.allocate_exact_size(egui::vec2(ui.available_width(),58.0),egui::Sense::click());
                    if self.selected.as_ref().is_some_and(|p|same_app(p,&app.path)) {
                        ui.painter().rect_filled(rect,7.0,ui.visuals().selection.bg_fill);
                    }else if reason.is_none() && response.hovered(){ui.painter().rect_filled(rect,7.0,ui.visuals().widgets.hovered.bg_fill);}
                    self.icon(ui,Rect::from_min_size(rect.min+egui::vec2(8.0,13.0),Vec2::splat(32.0)),&app.path,&app.name);
                    let c=crate::visuals::paint::Card::new(ui,rect.min,rect);
                    let ink=if reason.is_some(){ui.visuals().weak_text_color()}else{ui.visuals().text_color()};
                    let width=(rect.width()-56.0-if reason.is_some(){112.0}else{0.0}).max(40.0);
                    c.centered_text(50.0,19.0,&c.fit(&app.name,13.0,crate::visuals::theme::W::Regular,width),13.0,crate::visuals::theme::W::Regular,ink,crate::visuals::paint::H::Left);
                    c.centered_text(50.0,39.0,&c.fit(&app.title,11.0,crate::visuals::theme::W::Regular,width),11.0,crate::visuals::theme::W::Regular,ui.visuals().weak_text_color(),crate::visuals::paint::H::Left);
                    if let Some(reason)=reason{c.centered_text(rect.width()-8.0,29.0,reason,10.5,crate::visuals::theme::W::Regular,ui.visuals().weak_text_color(),crate::visuals::paint::H::Right);}
                    if response.clicked() && reason.is_none(){self.selected=Some(app.path.clone());}
                    response.on_hover_text(format!("{}\n{}",app.title,app.path));
                }
            });
            ui.add_space(10.0);
            ui.horizontal(|ui|{
                ui.label(egui::RichText::new("没有找到？先打开应用，再").size(11.5).weak());
                if ui.add_enabled(self.rx.is_none(),egui::Button::new("刷新列表")).clicked(){self.refresh(ctx);}
            });
            ui.add_space(12.0);
            // 二次确认：一次添加很多应用，先说清楚数量。
            if self.confirm_all {
                let addable=entries.iter().filter(|app|Self::reason(app,settings).is_none()).count();
                ui.add_space(8.0);
                egui::Frame::new().fill(crate::island::settings_theme::color(ctx,Color32::from_rgb(51,41,26),Color32::from_rgb(255,246,230))).corner_radius(8.0).inner_margin(egui::Margin::symmetric(12,10)).show(ui,|ui|{
                    ui.set_width(ui.available_width());
                    ui.label(egui::RichText::new(format!("将把当前列表中 {addable} 个应用全部加入避让，确定吗？")).size(12.5));
                    ui.add_space(6.0);
                    ui.horizontal(|ui|{
                        if ui.add_sized([88.0,28.0],egui::Button::new("确定添加")).clicked(){
                            for app in &entries {
                                if Self::reason(app,settings).is_none(){settings.avoid_apps.push((app.path.clone(),app.name.clone()));}
                            }
                            self.confirm_all=false;close=true;
                        }
                        if ui.add_sized([72.0,28.0],egui::Button::new("再想想")).clicked(){self.confirm_all=false;}
                    });
                });
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                let selected=self.entries.iter().find(|a|self.selected.as_ref().is_some_and(|p|same_app(p,&a.path)) && Self::reason(a,settings).is_none());
                if ui.add_enabled(selected.is_some(),egui::Button::new("添加").min_size(egui::vec2(72.0,30.0))).clicked(){
                    let app=selected.unwrap();settings.avoid_apps.push((app.path.clone(),app.name.clone()));close=true;
                }
                let addable=entries.iter().filter(|app|Self::reason(app,settings).is_none()).count();
                let can_add_all=self.rx.is_none() && self.error.is_empty() && addable>0;
                if !self.confirm_all {
                    if ui.add_enabled(can_add_all,egui::Button::new("全部添加").min_size(egui::vec2(80.0,30.0)))
                        .on_hover_text("添加当前列表中所有可添加的应用").clicked(){self.confirm_all=true;}
                }
                if ui.add_sized([72.0,30.0],egui::Button::new("取消")).clicked(){if self.confirm_all{self.confirm_all=false;}else{close=true;}}
            });
        });
        if close || response.should_close(){self.open=false;self.confirm_all=false;}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn custom_apps_match_full_path_and_ignore_case_and_slashes() {
        let apps=vec![(r"D:\Apps\Editor.exe".into(),"编辑器".into())];
        assert!(contains_app(&apps,"d:/apps/EDITOR.exe"));
        assert!(!contains_app(&apps,r"C:\Other\Editor.exe"));
    }
    #[test]
    fn picker_disables_duplicates_and_browser_rules_only_when_enabled() {
        let app=Candidate{path:r"D:\Quark\quark.exe".into(),name:"夸克".into(),title:"新标签页".into(),browser:true};
        let mut settings=Settings::default();
        assert_eq!(Picker::reason(&app,&settings),Some("浏览器规则已覆盖"));
        settings.avoid_browsers=false;assert_eq!(Picker::reason(&app,&settings),None);
        settings.avoid_apps.push((app.path.to_uppercase(),app.name.clone()));
        assert_eq!(Picker::reason(&app,&settings),Some("已添加"));
    }
}
