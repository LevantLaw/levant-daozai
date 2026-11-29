//! 岛内日程：左侧月历，右侧按时间排列邮件邀请与工作日程；可切换成按日期浏览整月列表。
use crate::{island::{App, Cmd, Env, CALENDAR_PAGE}, calendar, mail,visuals,visuals::paint::{self,Card,H},visuals::theme::{self,W}};
use chrono::{Datelike, NaiveDate};
use eframe::egui::{self,Color32};
use std::collections::{BTreeMap, HashMap};

/// 右侧日程列表的起点、行高和同屏条数；展开卡片占两行。
const LIST_TOP: f32 = 52.0;
const ROW_H: f32 = 18.8;
const EXPANDED_H: f32 = 44.0;
const VISIBLE_ROWS: usize = 6;
/// 按日期浏览列表的行高、首行位置与同屏条数。
const AGENDA_ROWS: usize = 7;
const AGENDA_TOP: f32 = 53.0;
const AGENDA_ROW_H: f32 = 22.0;
const WEEKDAYS: [&str;7] = ["周一","周二","周三","周四","周五","周六","周日"];

pub(crate) struct State {
    pub month: NaiveDate,
    pub day: NaiveDate,
    pub loaded: Option<NaiveDate>,
    pub events: Vec<mail::Meeting>,
    pub loading: bool,
    pub error: String,
    pub warning:String,
    pub focus: Option<String>,
    pub scroll_to_focus: bool,
    pub first: usize,
    pub show_ended: bool,
}
impl Default for State {
    fn default() -> Self {
        let day=chrono::Local::now().date_naive();
        Self { month:calendar::month_start(day), day, loaded:None, events:vec![], loading:false,
            error:String::new(), warning:String::new(), focus:None, scroll_to_focus:false, first:0, show_ended:false }
    }
}

fn event_day(event:&mail::Meeting)->Option<NaiveDate> {
    chrono::DateTime::from_timestamp(event.start,0).map(|at|at.with_timezone(&chrono::Local).date_naive())
}

fn event_days(event:&mail::Meeting)->Option<(NaiveDate,NaiveDate)> {
    let start=event_day(event)?;
    let last=event.end.and_then(|end|chrono::DateTime::from_timestamp(end-1,0)).map(|at|at.with_timezone(&chrono::Local).date_naive()).unwrap_or(start);
    Some((start,last))
}

fn occurs_on(event:&mail::Meeting,day:NaiveDate)->bool {
    let Some((start,last))=event_days(event) else{return false;};
    start<=day && day<=last
}

#[derive(Clone,Copy,PartialEq,Eq)]
pub(crate) enum Source<'a> { Calendar(Option<calendar::Provider>), Mail(&'a str), Local }
impl Source<'_> {
    fn icon_key(self)->&'static str {
        match self {Self::Calendar(Some(provider))=>provider.key(),Self::Calendar(None)=>"calendar",Self::Mail(_)=>"mail",Self::Local=>"local"}
    }
    fn label(self)->String {
        match self {Self::Calendar(provider)=>provider.map(|p|p.label()).unwrap_or("工作日历").to_string(),Self::Mail(account)=>format!("邮件 · {account}"),Self::Local=>"本机日程".into()}
    }
    fn color(self)->Color32 {
        match self {
            Self::Calendar(Some(calendar::Provider::WeCom))=>Color32::from_rgb(105,208,157),
            Self::Calendar(Some(calendar::Provider::DingTalk))=>Color32::from_rgb(77,192,242),
            Self::Calendar(Some(calendar::Provider::ICloud))=>Color32::from_rgb(255,105,97),
            Self::Calendar(_)=>Color32::from_rgb(112,162,255),
            Self::Mail(_)=>Color32::from_rgb(199,168,255),
            Self::Local=>Color32::from_rgb(105,208,157),
        }
    }
}

pub(crate) fn marker_colors(sources:&[Source<'_>])->Vec<Color32> {
    let mut colors=Vec::new();
    for source in sources {
        let color=source.color();
        if !colors.contains(&color){colors.push(color);}
        if colors.len()==3{break;}
    }
    colors
}

pub(crate) struct Entry<'a> {pub event:&'a mail::Meeting,pub sources:Vec<Source<'a>>}
fn entry_key(event:&mail::Meeting)->String {
    if event.uid.is_empty(){format!("{}|{}",event.start,event.title.trim())}else{calendar::dedupe_key(event)}
}
fn merge_entries<'a>(items: impl IntoIterator<Item=(&'a mail::Meeting, Source<'a>)>) -> Vec<Entry<'a>> {
    let mut events:Vec<Entry<'_>>=vec![];
    let mut seen=HashMap::<String,usize>::new();
    for (event,source) in items {
        let key=entry_key(event);
        if let Some(&index)=seen.get(&key) {
            let entry=&mut events[index];
            if !entry.sources.contains(&source){entry.sources.push(source);}
        }else{seen.insert(key,events.len());events.push(Entry{event,sources:vec![source]});}
    }
    events.sort_by(|a,b|(!a.event.all_day,a.event.start,&a.event.title,&a.event.uid).cmp(&(!b.event.all_day,b.event.start,&b.event.title,&b.event.uid)));
    events
}
pub(crate) fn has_ended(event:&mail::Meeting,now:i64)->bool {
    let end=event.end.or_else(||event.all_day.then(||event_day(event)?.succ_opt()?.and_hms_opt(0,0,0)?.and_local_timezone(chrono::Local).earliest().map(|at|at.timestamp())).flatten());
    end.unwrap_or(event.start.saturating_add(60))<=now
}

fn calendar_now(env:&Env)->i64{
    chrono::NaiveDateTime::parse_from_str(&format!("{} {}",env.today,env.clock),"%Y-%m-%d %H:%M:%S").ok()
            .and_then(|at|at.and_local_timezone(chrono::Local).earliest()).map(|at|at.timestamp()).unwrap_or_else(||chrono::Local::now().timestamp())
}

fn calendar_today(env:&Env)->NaiveDate {
    NaiveDate::parse_from_str(&env.today,"%Y-%m-%d").unwrap_or_else(|_|chrono::Local::now().date_naive())
}

fn event_time(event:&mail::Meeting,day:NaiveDate)->String {
    if event.all_day{"全天".into()}
    else if event_day(event)!=Some(day){"跨天".into()}
    else{chrono::DateTime::from_timestamp(event.start,0).unwrap().with_timezone(&chrono::Local).format("%H:%M").to_string()}
}

/// 月历左栏的农历行；节气另配深色徽标。
fn draw_calendar_annotation(c:&Card,lunar:&crate::calendar::lunar::LunarDate) {
    let label=format!("农历{}",lunar.label);
    c.centered_text(40.0,42.0,&label,8.5,W::Regular,Color32::from_rgb(168,168,178),H::Left);
    if let Some(term)=lunar.solar_term {
        let x=40.0+c.text_w(&label,8.5,W::Regular)+3.0;
        let width=c.text_w(term,7.6,W::Semibold)+10.0;
        c.fill(x,36.5,width,11.0,5.5,Color32::from_rgb(27,45,63));
        c.centered_text(x+width/2.0,42.0,term,7.6,W::Semibold,theme::WHITE,H::Center);
    }
}

/// 当前展开的日程：优先用户选中的卡片，否则默认展开下一场未开始的定时日程。
/// 选中卡片只在本行放大，不改变列表顺序。
fn expanded_index(events:&[Entry<'_>],focus:Option<&str>,now:i64)->Option<usize> {
    events.iter().position(|entry| focus==Some(entry_key(entry.event).as_str()))
        .or_else(||events.iter().enumerate().filter(|(_,entry)|!entry.event.all_day && !has_ended(entry.event,now)).min_by_key(|(_,entry)|(entry.event.start>now,entry.event.start)).map(|(i,_)|i))
}

fn event_status(event:&mail::Meeting,now:i64,today:NaiveDate)->String {
    let left=event.start-now;
    if left>0 {
        if event_day(event)!=Some(today){"待开始".into()}
        else if left<60{"即将开始".into()}
        else if left<3600{format!("{} 分钟后",(left+59)/60)}
        else{format!("{} 小时后",(left+3599)/3600)}
    }else if event.end.is_some_and(|end|end<=now){"已结束".into()}
    else if event.end.is_some(){"进行中".into()}
    else{"已开始".into()}
}
pub(crate) fn source_icon(c:&Card,source:Source<'_>,x:f32,y:f32,size:f32) {
    let rect=c.rect(x,y,size,size);
    let ding=matches!(source,Source::Calendar(Some(calendar::Provider::DingTalk)));
    let rect=if ding{
        c.fill(x,y,size,size,size*5.0/24.0,Color32::from_rgb(0,127,255));
        rect.shrink(rect.width()*0.1)
    }else{rect};
    let icon=match source {
        Source::Calendar(Some(calendar::Provider::DingTalk))=>egui::include_image!("../../assets/calendar/dingtalk.svg"),
        Source::Calendar(Some(calendar::Provider::WeCom))=>egui::include_image!("../../assets/calendar/wecom.svg"),
        Source::Mail(_)=>egui::include_image!("../../assets/calendar/mail.svg"),
        Source::Calendar(Some(calendar::Provider::Feishu))=>egui::include_image!("../../assets/calendar/feishu.svg"),
        Source::Calendar(Some(calendar::Provider::ICloud))=>egui::include_image!("../../assets/calendar/icloud.svg"),
        Source::Calendar(Some(calendar::Provider::Exchange))=>egui::include_image!("../../assets/calendar/outlook.svg"),
        Source::Local=>egui::include_image!("../../assets/calendar/windows.svg"),
        _=>egui::include_image!("../../assets/settings-icons/calendar-days.svg"),
    };
    let egui::ImageSource::Bytes{uri,bytes}=icon else{return};
    let pixels=(rect.width()*c.ui.ctx().pixels_per_point()).ceil() as u32;
    let icon=egui::Image::from_bytes(format!("{uri}/{pixels}.svg"),bytes);
    if let Ok(egui::load::TexturePoll::Ready{texture})=icon.fit_to_exact_size(rect.size()).load_for_size(c.ui.ctx(),rect.size()) {
        let tint=if matches!(source,Source::Calendar(None|Some(calendar::Provider::Custom))){source.color()}else{Color32::WHITE};
        c.painter.image(texture.id,rect,egui::Rect::from_min_max(egui::Pos2::ZERO,egui::pos2(1.0,1.0)),tint);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn expanded_calendar_excludes_ended_and_all_day_by_default() {
        let make=|uid:&str,start,end,all_day|mail::Meeting{uid:uid.into(),title:uid.into(),start,end:Some(end),all_day,at:String::new()};
        let events=[make("全天",0,86400,true),make("已结束",10,20,false),make("下一场",200,300,false),make("进行中",80,150,false)];
        let entries:Vec<_>=events.iter().map(|event|Entry{event,sources:vec![Source::Local]}).collect();
        assert_eq!(expanded_index(&entries,None,100),Some(3));
        assert_eq!(expanded_index(&entries,None,160),Some(2));
        assert_eq!(expanded_index(&entries,Some(entry_key(&events[0]).as_str()),160),Some(0));
        assert_eq!(expanded_index(&entries,Some(entry_key(&events[1]).as_str()),160),Some(1));
        assert_eq!(expanded_index(&entries,None,400),None);
        assert!(has_ended(&events[1],20));
    }
    #[test]
    fn source_svg_rasterizes_at_notification_size_and_screen_scale() {
        for source in [Source::Mail("test"),Source::Calendar(Some(calendar::Provider::Feishu)),Source::Calendar(Some(calendar::Provider::WeCom)),Source::Calendar(Some(calendar::Provider::ICloud)),Source::Calendar(Some(calendar::Provider::Exchange)),Source::Calendar(Some(calendar::Provider::Custom)),Source::Calendar(None),Source::Local] {
        let ctx=egui::Context::default();egui_extras::install_image_loaders(&ctx);
        let raw=egui::RawInput{viewports:std::iter::once((egui::ViewportId::ROOT,egui::ViewportInfo{native_pixels_per_point:Some(2.0),..Default::default()})).collect(),..Default::default()};
        let output=ctx.run(raw,|ctx|{
            egui::CentralPanel::default().show(ctx,|ui|{
                let c=Card::new(ui,egui::Pos2::ZERO,ui.clip_rect());
                source_icon(&c,source,0.0,0.0,13.0);
                source_icon(&c,source,40.0,0.0,28.0);
            });
        });
        assert!(output.textures_delta.set.iter().any(|(_,delta)|delta.image.size()==[56,56]),"放大的通知图标必须按屏幕像素重新栅格化，不能拉伸小图：{:?}",output.textures_delta.set.iter().map(|(_,d)|d.image.size()).collect::<Vec<_>>());
        }
    }

    #[test]
    fn dingtalk_logo_rasterizes_at_screen_size_and_reuses_textures(){
        let ctx=egui::Context::default();egui_extras::install_image_loaders(&ctx);
        let frame=|ctx:&egui::Context|ctx.run(egui::RawInput{
            viewports:std::iter::once((egui::ViewportId::ROOT,egui::ViewportInfo{native_pixels_per_point:Some(2.0),..Default::default()})).collect(),..Default::default()
        },|ctx|{egui::CentralPanel::default().show(ctx,|ui|{
            let c=Card::new(ui,egui::Pos2::ZERO,ui.clip_rect());
            source_icon(&c,Source::Calendar(Some(calendar::Provider::DingTalk)),0.0,0.0,20.0);
            source_icon(&c.scaled(50.0,0.0,1.5),Source::Calendar(Some(calendar::Provider::DingTalk)),50.0,0.0,20.0);
        });});
        let first=frame(&ctx);let sizes=first.textures_delta.set.iter().map(|(_,delta)|delta.image.size()).collect::<Vec<_>>();
        assert!(sizes.contains(&[32,32]) && sizes.contains(&[48,48]),"图标应按实际物理像素过滤，而非直接缩小原始大图：{sizes:?}");
        let logo=first.textures_delta.set.iter().find_map(|(_,delta)|match &delta.image{egui::ImageData::Color(image) if image.size==[32,32]=>Some(image),_=>None}).unwrap();
        let rows=(0..32).filter(|y|logo.pixels[y*32..(y+1)*32].iter().any(|pixel|pixel.a()>=128)).collect::<Vec<_>>();
        assert!(rows.last().unwrap()-rows.first().unwrap()+1>=30,"钉钉标记不能因重复留白而缩小到丢失翅膀和闪电细节");
        let next=frame(&ctx);
        assert!(!next.textures_delta.set.iter().any(|(_,delta)|matches!(delta.image.size(),[32,32]|[48,48])),"不同显示尺寸应各自复用贴图，不能每帧重新上传");
    }
    #[test]
    fn date_markers_merge_repeat_sources_and_show_at_most_three_colors() {
        let feishu=Source::Calendar(Some(calendar::Provider::Feishu));
        let mail=Source::Mail("work@example.com");
        assert_eq!(marker_colors(&[feishu,mail,Source::Mail("other@example.com"),feishu]),vec![feishu.color(),mail.color()]);
        let colors=marker_colors(&[feishu,Source::Calendar(Some(calendar::Provider::DingTalk)),Source::Calendar(Some(calendar::Provider::WeCom)),mail]);
        assert_eq!(colors.len(),3);
        assert!(colors.iter().enumerate().all(|(i,color)|!colors[..i].contains(color)));
    }
}

impl App {
    /// 光标在日程内容区时滚动当前视图；返回（是否可滚动，是否滚动）。
    pub(crate) fn calendar_scroll(&mut self,cursor:egui::Pos2,env:&Env,next:bool)->Option<(bool,bool)>{
        let left=if self.calendar.agenda {34.0}else{163.0};
        if !egui::Rect::from_min_max(egui::pos2(left,52.0),egui::pos2(378.0,208.0)).contains(cursor) {
            return None;
        }
        let (agenda,max)=if self.calendar.agenda {
            (true,self.agenda_entries(calendar_today(env)).len().saturating_sub(AGENDA_ROWS))
        } else {
            let now=calendar_now(env);
            let count=self.calendar_entries(self.calendar.view.day).into_iter()
                .filter(|entry|self.calendar.view.show_ended || !has_ended(entry.event,now)).count();
            (false,count.saturating_sub(VISIBLE_ROWS))
        };
        let first=if agenda {&mut self.calendar.agenda_first}else{&mut self.calendar.view.first};
        let target=if next {(*first+1).min(max)}else{first.saturating_sub(1)};
        let changed=target!=*first;*first=target;
        Some((max>0,changed))
    }

    pub(crate) fn mail_event_ignored(&self,event:&mail::Meeting)->bool {
        self.settings.ignored_mail_events.contains(&calendar::dedupe_key(event))
    }
    pub(crate) fn toggle_mail_event(&mut self,event:&mail::Meeting) {
        let key=calendar::dedupe_key(event);
        if self.mail_event_ignored(event){self.settings.ignored_mail_events.retain(|k|k!=&key);}
        else{self.settings.ignored_mail_events.push(key);}
        self.settings.save();
    }

    pub fn open_calendar(&mut self, meeting:Option<mail::Meeting>) {
        if let Some(meeting)=meeting {
            self.calendar.agenda=false;
            if let Some(day)=event_day(&meeting){self.select_calendar_day(day);}
            self.calendar.view.show_ended=has_ended(&meeting,chrono::Local::now().timestamp());
            self.calendar.view.focus=Some(entry_key(&meeting));
            self.calendar.view.scroll_to_focus=true;
        }
        self.show_page(CALENDAR_PAGE);
        self.request_calendar_month(false);
    }

    pub(crate) fn select_calendar_day(&mut self, day:NaiveDate) {
        self.calendar.view.day=day;
        self.calendar.view.show_ended=day<chrono::Local::now().date_naive();
        self.calendar.view.focus=None;
        self.calendar.view.scroll_to_focus=false;
        self.calendar.view.first=0;
        self.select_calendar_month(calendar::month_start(day));
    }

    fn select_calendar_month(&mut self, month: NaiveDate) {
        let view=&mut self.calendar.view;
        let changed=month!=view.month;
        if changed {
            view.month=month;
            view.loading=false;
            view.error.clear();
            view.warning.clear();
            for feed in &mut self.calendar.feeds {
                feed.month.loading=false;
                feed.month.error.clear();
            }
        }
        self.request_calendar_month(changed);
    }

    pub(crate) fn request_calendar_month(&mut self, force:bool) {
        let has_accounts=!self.calendar_configs().is_empty();
        let view=&mut self.calendar.view;
        if !has_accounts || !force && (view.loaded==Some(view.month) || view.loading || !view.error.is_empty()){return;}
        view.loading=true;view.error.clear();view.warning.clear();
        for feed in &mut self.calendar.feeds {feed.month.loading=true;feed.month.error.clear();feed.month.warning.clear();}
        self.pending.push(Cmd::CalendarMonth(view.month));
    }

    pub(crate) fn calendar_work_events(&self, month:Option<NaiveDate>)->Vec<(&mail::Meeting,Option<calendar::Provider>)> {
        if self.calendar.feeds.is_empty() {
            let events=if month.is_some() && self.calendar.view.loaded==month {&self.calendar.view.events}else{&self.calendar.events};
            return events.iter().map(|event|(event,self.calendar.config.as_ref().map(|cfg|cfg.provider))).collect();
        }
        self.calendar.feeds.iter().flat_map(|feed|{
            let events=if month.is_some() && feed.month.loaded==month {&feed.month.events}else{&feed.events};
            events.iter().map(move |event|(event,Some(feed.config.provider)))
        }).collect()
    }

    fn calendar_sources(&self, month: NaiveDate) -> impl Iterator<Item=(&mail::Meeting, Source<'_>)> {
        let work=self.calendar_work_events(Some(month)).into_iter().map(|(event,provider)|(event,Source::Calendar(provider)));
        let mail=self.mail.recent.iter().filter_map(|item|item.meeting.as_ref().filter(|event|!self.mail_event_ignored(event)).map(|event|(event,Source::Mail(item.account.as_str()))));
        let local=self.calendar.local.iter().map(|entry|(&entry.event,Source::Local));
        work.chain(mail).chain(local)
    }

    pub(crate) fn calendar_entries(&self, day:NaiveDate)->Vec<Entry<'_>> {
        merge_entries(self.calendar_sources(calendar::month_start(day)).filter(|(event,_)|occurs_on(event,day)))
    }

    fn agenda_entries(&self, today: NaiveDate) -> Vec<(NaiveDate, Entry<'_>)> {
        let month=self.calendar.view.month;
        let first=month.max(today);
        let last=month.checked_add_months(chrono::Months::new(1)).and_then(|date|date.pred_opt()).unwrap_or(NaiveDate::MAX);
        let mut days=BTreeMap::<NaiveDate,Vec<_>>::new();
        for (event,source) in self.calendar_sources(month) {
            let Some((start,end))=event_days(event) else{continue;};
            for day in start.max(first).iter_days().take_while(|day| *day<=end.min(last)) {
                days.entry(day).or_default().push((event,source));
            }
        }
        days.into_iter().flat_map(|(day,items)|merge_entries(items).into_iter().map(move |entry|(day,entry))).collect()
    }

    fn show_calendar_agenda(&mut self, month: NaiveDate) {
        self.calendar.agenda=true;
        self.calendar.agenda_first=0;
        self.select_calendar_month(month);
    }

    fn draw_calendar_sync(&mut self, c: &Card, muted: Color32) {
        let status=if self.calendar.view.loading{"同步中".to_string()}else if !self.calendar.view.error.is_empty(){"重试同步".to_string()}else if !self.calendar.view.warning.is_empty(){"部分同步".to_string()}else {let at=self.calendar.feeds.iter().map(|feed|feed.last_sync.as_str()).max().unwrap_or(&self.calendar.last_sync);if at.is_empty(){"".into()}else{format!("{} 更新",at.split_whitespace().last().unwrap_or(""))}};
        c.text(376.0,44.0,&status,7.4,W::Regular,muted,H::Right);
        let sync_hint=if !self.calendar.view.error.is_empty(){self.calendar.view.error.as_str()}else if !self.calendar.view.warning.is_empty(){self.calendar.view.warning.as_str()}else{"同步这个月份"};
        if !self.calendar_configs().is_empty() && !self.calendar.view.loading && c.hit(326.0,33.0,52.0,15.0,"calendar-sync").on_hover_text(sync_hint).clicked(){self.request_calendar_month(true);}
    }

    pub(crate) fn page_calendar(&mut self,c:&Card,env:&Env) {
        let accent=Color32::from_rgb(82,162,255);
        let muted=Color32::from_rgb(142,142,150);
        let today=calendar_today(env);
        let current_month=calendar::month_start(today);
        let now=calendar_now(env);
        c.fill(37.0,9.0,54.0,18.0,8.0,Color32::from_rgb(30,30,33));
        source_icon(c,Source::Calendar(None),43.0,13.0,10.0);
        c.centered_text(69.0,18.0,"日程",10.0,W::Semibold,visuals::theme::WHITE,H::Center);
        if c.hit(37.0,9.0,54.0,18.0,"calendar-today").on_hover_text("回到今天").clicked(){
            if self.calendar.agenda {self.show_calendar_agenda(current_month);}
            else {self.select_calendar_day(today);}
        }
        let (add,b)=paint::capsule(c,97.0,9.0,54.0,18.0,"calendar-add-local",visuals::theme::BTN,visuals::theme::BTN_HOVER);
        b.centered_text(124.0,18.0,"＋ 添加日程",8.4,W::Regular,visuals::theme::WHITE,H::Center);
        if add.clicked(){self.open_calendar_editor(None);return;}
        c.fill(284.0,9.0,92.0,18.0,9.0,visuals::theme::CARD);
        for (agenda,label,x) in [(false,"日历",286.0),(true,"列表",330.0)] {
            let active=self.calendar.agenda==agenda;
            let tab=c.hit(x,9.0,44.0,18.0,("calendar-view",agenda));
            if active || tab.hovered() {
                c.fill(x,11.0,44.0,14.0,7.0,if active {visuals::theme::BTN_HOVER}else{visuals::theme::BTN});
            }
            c.centered_text(x+22.0,18.0,label,9.5,W::Semibold,if active{visuals::theme::WHITE}else{visuals::theme::GRAY},H::Center);
            if tab.clicked() && !active {
                if agenda {self.show_calendar_agenda(current_month);}
                else {
                    self.calendar.agenda=false;
                    self.select_calendar_month(calendar::month_start(self.calendar.view.day));
                }
            }
        }
        self.draw_calendar_sync(c,muted);
        if self.calendar.agenda {
            if c.live && self.calendar.view.month<current_month {self.show_calendar_agenda(current_month);}
            self.draw_calendar_agenda(c,today,now,accent,muted);
            return;
        }
        c.seg((155.0,36.0),(155.0,208.0),0.6,Color32::from_gray(38));
        let day=self.calendar.view.day;
        let weekday=["星期一","星期二","星期三","星期四","星期五","星期六","星期日"][day.weekday().num_days_from_monday() as usize];
        let date_label=format!("{}月{}日",day.month(),day.day());
        let lunar=crate::calendar::lunar::for_date(day);
        if let Some(lunar)=&lunar {draw_calendar_annotation(c,lunar);}
        let date_width=c.text(40.0,61.0,&date_label,14.0,W::Semibold,visuals::theme::WHITE,H::Left);
        if lunar.is_some() {c.centered_text(40.0+date_width+8.0,61.0,weekday,8.0,W::Regular,accent,H::Left);}
        else {c.text(40.0,42.0,weekday,9.0,W::Regular,accent,H::Left);}
        let month=self.calendar.view.month;
        c.centered_text(45.0,80.0,"‹",14.0,W::Regular,muted,H::Center);
        c.centered_text(87.0,80.0,&format!("{}年{}月",month.year(),month.month()),9.5,W::Regular,visuals::theme::GRAY,H::Center);
        c.centered_text(129.0,80.0,"›",14.0,W::Regular,muted,H::Center);
        for (x,next) in [(38.0,false),(122.0,true)] {
            if c.hit(x,72.0,14.0,16.0,("calendar-month",next)).clicked(){
                let date=if next{month.checked_add_months(chrono::Months::new(1))}else{month.checked_sub_months(chrono::Months::new(1))};
                if let Some(date)=date{self.select_calendar_day(date);}
            }
        }
        let column_width=17.0;
        let column_x=|i:usize|43.0+i as f32*column_width;
        for (i,label) in ["一","二","三","四","五","六","日"].iter().enumerate(){c.centered_text(column_x(i),98.0,label,9.0,W::Regular,muted,H::Center);}
        let grid=calendar::month_grid(self.calendar.view.month);
        let mut dots:std::collections::HashMap<NaiveDate,Vec<Source<'_>>>=std::collections::HashMap::new();
        for (event,source) in self.calendar_sources(self.calendar.view.month) {
            let Some((start,last))=event_days(event) else{continue;};
            if last<grid[0] || start>grid[41]{continue;}
            for date in grid.iter().filter(|date|start<=**date && **date<=last) {
                dots.entry(*date).or_default().push(source);
            }
        }
        let dots:std::collections::HashMap<_,_>=dots.into_iter().map(|(date,sources)|(date,marker_colors(&sources))).collect();
        for (i,date) in grid.iter().enumerate() {
            let x=column_x(i%7);let y=114.0+(i/7) as f32*16.5;
            let selected=*date==self.calendar.view.day;
            let hit=c.hit(x-column_width/2.0,y-7.0,column_width,16.5,("calendar-day",date));
            if selected || hit.hovered(){c.circle(x,y-0.6,6.3,if selected{accent}else{Color32::from_gray(36)});}
            if *date==today && !selected{c.ring(x,y-0.6,6.3,0.8,accent);}
            let color=if selected{theme::WHITE}else if date.month()!=self.calendar.view.month.month(){Color32::from_gray(82)}else{Color32::from_gray(219)};
            c.centered_text(x,y,&date.day().to_string(),10.2,W::Regular,color,H::Center);
            if let Some(colors)=dots.get(date){for (i,color) in colors.iter().enumerate(){c.circle(x+(i as f32-(colors.len()-1) as f32/2.0)*2.8,y+8.6,0.9,*color);}}
            if hit.on_hover_text(date.format("%Y年%m月%d日").to_string()).clicked(){self.select_calendar_day(*date);}
        }
        let day=self.calendar.view.day;
        let heading=format!("{} · {}月{}日",if day==today{"今天"}else{WEEKDAYS[day.weekday().num_days_from_monday() as usize]},day.month(),day.day());
        c.text(167.0,44.0,&heading,8.8,W::Semibold,accent,H::Left);
        let focus=self.calendar.view.focus.clone();
        let scroll_to_focus=if c.live{std::mem::take(&mut self.calendar.view.scroll_to_focus)}else{false};
        let mut first=self.calendar.view.first;
        let all_events=self.calendar_entries(day);
        let ended_count=all_events.iter().filter(|entry|has_ended(entry.event,now)).count();
        let show_ended=self.calendar.view.show_ended;
        let mut events:Vec<_>=all_events.into_iter().filter(|entry|show_ended || !has_ended(entry.event,now)).collect();
        events.sort_by_key(|entry|(has_ended(entry.event,now),!entry.event.all_day,entry.event.start));
        let mut connect=false;let mut toggle_ended=false;
        let expanded=expanded_index(&events,focus.as_deref(),now);
        let max=events.len().saturating_sub(VISIBLE_ROWS);
        if scroll_to_focus {first=expanded.map(|index|index.min(max)).unwrap_or(0);}
        first=first.min(max);
        if events.is_empty() {
            let message=if self.calendar.view.loading{"正在获取日程…"}else if !self.calendar.view.error.is_empty(){"暂时无法获取日程"}else if !self.calendar.view.warning.is_empty(){"部分日程未同步"}else if ended_count>0{"当天日程已结束"}else{"当天暂无日程"};
            c.centered_text(271.0,76.0,message,11.0,W::Regular,visuals::theme::GRAY,H::Center);
            if self.calendar_configs().is_empty(){
                c.centered_text(271.0,103.0,"连接日历",9.0,W::Regular,muted,H::Center);
                if c.hit(235.0,93.0,72.0,20.0,"calendar-connect").clicked(){connect=true;}
            }
        }
        if ended_count>0 {
            c.centered_text(248.0,44.0,&format!("{} 已结束 {ended_count}",if show_ended{"-"}else{"+"}),8.0,W::Regular,muted,H::Left);
            if c.hit(242.0,34.0,76.0,18.0,"calendar-toggle-ended").clicked(){toggle_ended=true;}
        }
        let mut clicked=None;let mut ignored=None;let mut edit_local=None;
        let mut y=LIST_TOP;
        for (index,entry) in events.iter().enumerate().skip(first).take(VISIBLE_ROWS) {
            let event=entry.event;
            let expanded_card=Some(index)==expanded;
            let height=if expanded_card{EXPANDED_H}else{ROW_H};
            let key=entry_key(event);
            let selected=focus.as_deref()==Some(key.as_str());
            let hit=c.hit(164.0,y,214.0,height,("calendar-event",key.clone()));
            if selected || hit.hovered(){c.fill(164.0,y,214.0,height,5.0,Color32::from_gray(if selected{29}else{20}));}
            let time=event_time(event,day);
            let sources=entry.sources.iter().map(|source|source.label()).collect::<Vec<_>>().join(" · ");
            let can_ignore=entry.sources.iter().any(|source|matches!(source,Source::Mail(_)));
            let is_local=entry.sources.contains(&Source::Local);
            if expanded_card {
                // 展开卡片固定两行：时间、名称、状态同一行，结束时间与编辑同一行。
                let title_size=14.0;
                let title_color=if has_ended(event,now){muted}else{theme::WHITE};
                let status=event_status(event,now,today);
                let status_width=(c.text_w(&status,7.5,W::Semibold)+14.0).max(46.0);
                let capsule_x=366.0-status_width;
                let ended=event.end.is_some_and(|end|end<=now);
                c.fill(capsule_x,y+6.0,status_width,14.0,7.0,if ended{theme::BTN}else{Color32::from_rgb(28,48,68)});
                c.centered_text(capsule_x+status_width/2.0,y+13.0,&status,7.5,W::Semibold,if ended{muted}else{accent},H::Center);
                c.centered_text(167.0,y+13.0,&time,title_size,W::Semibold,title_color,H::Left);
                let mut x=167.0+c.text_w(&time,title_size,W::Semibold)+8.0;
                let mut kinds=Vec::new();
                for source in &entry.sources {
                    let icon_key=source.icon_key();
                    if kinds.contains(&icon_key){continue;}
                    kinds.push(icon_key);
                    source_icon(c,*source,x,y+6.0,14.0);
                    x+=14.0+4.0;
                }
                if !kinds.is_empty(){x+=2.0;}
                let title_right=(capsule_x-8.0).max(x+20.0);
                c.centered_text(x,y+13.0,&c.fit(&event.title,title_size,W::Semibold,title_right-x),title_size,W::Semibold,title_color,H::Left);
                if let Some(end)=event.end.and_then(|end|chrono::DateTime::from_timestamp(end,0)).map(|end|end.with_timezone(&chrono::Local)) {
                    let label=if event.all_day {format!("截至 {}",(end-chrono::Duration::seconds(1)).format("%m-%d"))}else{format!("{} 结束",end.format(if end.date_naive()==day{"%H:%M"}else{"%m-%d %H:%M"}))};
                    c.centered_text(167.0,y+33.0,&label,8.4,W::Regular,muted,H::Left);
                }
                if is_local {
                    c.centered_text(365.0,y+33.0,"编辑",7.5,W::Regular,accent,H::Center);
                    if c.hit(354.0,y+25.0,23.0,16.0,("calendar-edit-local",event.uid.as_str())).clicked(){edit_local=Some(event.uid.clone());}
                }
                if can_ignore {
                    let button=c.hit(357.0,y+25.0,18.0,16.0,("calendar-ignore-mail",key.clone())).on_hover_text("忽略此邮件日程；可在邮件详情恢复");
                    paint::close(c,366.0,y+33.0,3.0,if button.hovered(){theme::WHITE}else{muted});
                    if button.clicked(){ignored=Some(event.clone());}
                }
            } else {
                let cy=y+8.0;
                c.centered_text(169.0,cy,&time,8.7,W::Regular,if selected{accent}else{muted},H::Left);
                let mut x=204.0;
                let mut kinds=Vec::new();
                for source in &entry.sources {
                    let icon_key=source.icon_key();
                    if kinds.contains(&icon_key){continue;}
                    kinds.push(icon_key);
                    source_icon(c,*source,x,cy-6.5,13.0);
                    x+=13.0+2.0;
                }
                let title_right=if can_ignore || is_local{352.0}else{371.0};
                c.centered_text(x+2.0,cy,&c.fit(&event.title,10.2,W::Semibold,title_right-x-2.0),10.2,W::Semibold,if has_ended(event,now){muted}else{theme::WHITE},H::Left);
                if is_local {
                    c.centered_text(365.0,cy,"编辑",7.5,W::Regular,accent,H::Center);
                    if c.hit(354.0,cy-8.0,23.0,16.0,("calendar-edit-local",event.uid.as_str())).clicked(){edit_local=Some(event.uid.clone());}
                }
                if can_ignore {
                    let button=c.hit(357.0,cy-8.0,18.0,16.0,("calendar-ignore-mail",key.clone())).on_hover_text("忽略此邮件日程；可在邮件详情恢复");
                    paint::close(c,366.0,cy,3.0,if button.hovered(){theme::WHITE}else{muted});
                    if button.clicked(){ignored=Some(event.clone());}
                }
            }
            if hit.on_hover_text(format!("{}\n{}\n{}",event.title,event.at,sources)).clicked(){clicked=Some(key);}
            y+=height;
        }
        if events.len()>VISIBLE_ROWS {c.text(376.0,208.0,&format!("列表 {}–{} / {}",first+1,(first+VISIBLE_ROWS).min(events.len()),events.len()),7.0,W::Regular,muted,H::Right);}
        self.calendar.view.first=first;
        if toggle_ended{self.calendar.view.show_ended=!show_ended;self.calendar.view.first=0;}
        if let Some(key)=clicked{self.calendar.view.focus=Some(key);}
        if let Some(uid)=edit_local{self.open_calendar_editor(Some(&uid));}
        if let Some(event)=ignored{self.toggle_mail_event(&event);}
        // 从日程窗口「连接日历」进来：直接打开设置页的添加日历弹窗。
        if connect {self.settings_tab=8;self.calendar.form.open=true;self.calendar.form.guide_open=true;self.open_settings();}
    }

    fn draw_calendar_agenda(&mut self,c:&Card,today:NaiveDate,now:i64,accent:Color32,muted:Color32) {
        let month=self.calendar.view.month;
        let one_month=chrono::Months::new(1);
        let previous=month.checked_sub_months(one_month).filter(|date|*date>=calendar::month_start(today));
        c.centered_text(220.0,42.0,&format!("{}年{}月",month.year(),month.month()),9.5,W::Regular,theme::GRAY,H::Center);
        for (date,x,label,hint) in [
            (previous,171.0,"‹","上个月"),
            (month.checked_add_months(one_month),269.0,"›","下个月"),
        ] {
            let color=if let Some(date)=date {
                let button=c.hit(x-11.0,33.0,22.0,18.0,("agenda-month",label)).on_hover_text(hint);
                if button.clicked(){self.show_calendar_agenda(date);return;}
                if button.hovered(){theme::WHITE}else{theme::GRAY}
            }else{Color32::from_gray(70)};
            c.centered_text(x,42.0,label,15.0,W::Regular,color,H::Center);
        }
        c.seg((34.0,52.0),(378.0,52.0),0.6,Color32::from_gray(38));

        let entries=self.agenda_entries(today);
        let max=entries.len().saturating_sub(AGENDA_ROWS);
        let first=self.calendar.agenda_first.min(max);
        if entries.is_empty() {
            let message=if self.calendar.view.loading {"正在获取日程…"}
                else if !self.calendar.view.error.is_empty() {"暂时无法获取日程"}
                else if !self.calendar.view.warning.is_empty() {"部分日程未同步"}
                else {"这个月暂无日程"};
            c.centered_text(210.0,118.0,message,11.0,W::Regular,theme::GRAY,H::Center);
        }
        let mut previous_day=None;
        let mut selected=None;
        for (index,(day,entry)) in entries.iter().skip(first).take(AGENDA_ROWS).enumerate() {
            let event=entry.event;
            let y=AGENDA_TOP+index as f32*AGENDA_ROW_H;
            let cy=y+AGENDA_ROW_H/2.0;
            let key=entry_key(event);
            let row=c.hit(34.0,y,338.0,AGENDA_ROW_H,("agenda-event",day,&key));
            if row.hovered(){c.fill(34.0,y,338.0,AGENDA_ROW_H,5.0,theme::CARD);}
            let new_day=previous_day!=Some(*day);
            if index>0 {
                c.seg((if new_day{36.0}else{134.0},y),(369.0,y),0.6,Color32::from_gray(if new_day{43}else{34}));
            }
            if new_day {
                let weekday=WEEKDAYS[day.weekday().num_days_from_monday() as usize];
                let label=if *day==today{"今天"}else{weekday};
                c.centered_text(41.0,cy,&format!("{}月{}日",day.month(),day.day()),10.3,W::Semibold,theme::WHITE,H::Left);
                c.centered_text(102.0,cy,label,8.6,W::Regular,if *day==today{accent}else{muted},H::Left);
            }
            previous_day=Some(*day);
            let ended=has_ended(event,now);
            c.centered_text(134.0,cy,&event_time(event,*day),9.2,W::Regular,muted,H::Left);
            source_icon(c,entry.sources[0],174.0,cy-6.5,13.0);
            c.centered_text(194.0,cy,&c.fit(&event.title,10.5,W::Semibold,172.0),10.5,W::Semibold,if ended{muted}else{theme::WHITE},H::Left);
            let sources=entry.sources.iter().map(|source|source.label()).collect::<Vec<_>>().join(" · ");
            if row.on_hover_text(format!("{}\n{}\n{}",event.title,event.at,sources)).clicked(){
                selected=Some((*day,key,ended));
            }
        }
        if max>0 {
            let height=AGENDA_ROWS as f32*AGENDA_ROW_H;
            let thumb=(height*AGENDA_ROWS as f32/entries.len() as f32).max(16.0);
            let y=AGENDA_TOP+(height-thumb)*first as f32/max as f32;
            c.fill(376.0,y,2.0,thumb,1.0,theme::BTN_HOVER);
        }
        self.calendar.agenda_first=first;
        if let Some((day,key,ended))=selected {
            self.calendar.agenda=false;
            self.select_calendar_day(day);
            self.calendar.view.show_ended=ended;
            self.calendar.view.focus=Some(key);
            self.calendar.view.scroll_to_focus=true;
        }
    }
}
