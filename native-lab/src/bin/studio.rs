use super::*;
use manga_core::{Generation, Page, Panel, Recipe, Take};
use serde_json::Value;
use std::{
    collections::{HashSet, VecDeque},
    sync::mpsc::{self, Receiver},
    time::Instant,
};
#[derive(serde::Serialize, serde::Deserialize, Default)]
#[serde(default)]
pub struct Preferences {
    pub rows: Option<usize>,
    pub spaces: std::collections::BTreeMap<String, WorkspaceLayout>,
    pub models: Vec<String>,
    pub gateways: Vec<String>,
    pub route: Option<String>,
    pub artists: Vec<Recipe>,
    pub covers: std::collections::BTreeMap<String, String>,
    pub roles: Vec<Recipe>,
    pub recent: Vec<PathBuf>,
    pub last_page: std::collections::BTreeMap<PathBuf, String>,
    pub folders: Vec<PathBuf>,
    pub default_artist: Option<String>,
    pub default_style: Option<manga_core::Lettering>,
    pub auto_agent: bool,
    pub reconnect: bool,
    pub translate: bool,

    pub language_initialized: bool,
    pub online_tags: bool,
    pub picks: Option<f32>,
    pub tile: Option<f32>,
    pub rail: Option<f32>,
    pub columns: Option<usize>,
    pub layer_size: Option<(f32, f32)>,
    pub layer_pos: Option<(f32, f32)>,
    pub sidebar: Option<f32>,
    pub snap: Option<bool>,
    pub autosave: Option<u64>,
    pub favorites: Vec<String>,
    pub bindings: std::collections::BTreeMap<String, String>,
    pub aliases: std::collections::BTreeMap<String, String>,
    pub system_theme: bool,
    pub prefetch: Option<usize>,
    pub dark: bool,
    pub notes: bool,
    pub layouts: Vec<library::Template>,
}
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Default)]
#[serde(default)]
pub struct WorkspaceLayout {
    sidebar: Option<f32>,
    picks: Option<f32>,
    tile: Option<f32>,
    rail: Option<f32>,
    rows: Option<usize>,
    columns: Option<usize>,
    layer_size: Option<(f32, f32)>,
    layer_pos: Option<(f32, f32)>,
}
impl Preferences {
    fn layout(&self) -> WorkspaceLayout {
        WorkspaceLayout {
            sidebar: self.sidebar,
            picks: self.picks,
            tile: self.tile,
            rail: self.rail,
            rows: self.rows,
            columns: self.columns,
            layer_size: self.layer_size,
            layer_pos: self.layer_pos,
        }
    }
    fn apply_layout(&mut self, space: WorkspaceLayout) {
        self.sidebar = space.sidebar;
        self.picks = space.picks;
        self.tile = space.tile;
        self.rail = space.rail;
        self.rows = space.rows;
        self.columns = space.columns;
        self.layer_size = space.layer_size;
        self.layer_pos = space.layer_pos;
    }
}
fn settings_path() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    std::env::var_os("LOCALAPPDATA")
        .map(|p| PathBuf::from(p).join("Manga Atelier").join("native.json"))
}
impl Preferences {
    pub fn read() -> Self {
        let mut prefs: Self = settings_path()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        if !prefs.language_initialized && !cfg!(test) {
            prefs.translate = true;
            prefs.online_tags = true;
            prefs.language_initialized = true;
            if let Some(path) = settings_path().map(|p| p.with_file_name("artist-import.json"))
                && let Ok(bytes) = std::fs::read(path)
                && let Ok(import) = serde_json::from_slice::<Self>(&bytes)
            {
                if prefs.route.is_none()
                    && prefs.gateways.is_empty()
                    && let Some(route) = import.route
                    && manga_nai::address(Some(&route)).is_ok()
                {
                    prefs.route = Some(route.clone());
                    prefs.gateways.push(route);
                    prefs.reconnect = true;
                }
                for a in import.artists {
                    if !prefs.artists.iter().any(|v| v.name == a.name) {
                        prefs.artists.push(a);
                    }
                }
                for (k, v) in import.covers {
                    prefs.covers.entry(k).or_insert(v);
                }
                prefs.default_artist = prefs.default_artist.or(import.default_artist);
            }
            let _ = prefs.persist();
        }
        prefs
    }
    pub fn persist(&self) -> Result<(), String> {
        if let Some(path) = settings_path() {
            let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
            std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
            std::fs::write(
                &tmp,
                serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?,
            )
            .and_then(|()| std::fs::rename(tmp, path))
            .map_err(|e| e.to_string())?
        }
        Ok(())
    }
}
#[derive(Clone)]
struct Job {
    page: String,
    id: String,
    label: String,
    spec: Generation,
    guide: Option<Page>,
    manual: bool,
    ticket: Option<i64>,
    limit: Option<u32>,
}
impl Job {
    fn new(i: usize, p: &Page, f: &Panel, manual: bool) -> Result<Self, String> {
        let spec = spec::build(p, f)?;
        let guide = (p.whole && p.guide.is_some_and(|v| v > 0.)).then(|| p.clone());
        let label = format!(
            "P{:02} · {}",
            i + 1,
            if p.whole {
                "整页".into()
            } else {
                format!(
                    "格 {}",
                    p.panels
                        .iter()
                        .position(|x| x.id == f.id)
                        .unwrap_or_default()
                        + 1
                )
            }
        );
        Ok(Self {
            page: p.id.clone(),
            id: f.id.clone(),
            label,
            spec,
            guide,
            manual,
            ticket: None,
            limit: None,
        })
    }
    fn free(&self, q: &Value) -> bool {
        spec::free(&self.spec, q, self.guide.is_some())
    }
}
#[derive(Default, PartialEq, Copy, Clone)]
pub enum Section {
    #[default]
    Main,
    Queue,
    Settings,
    Styles,
    Batch,
    Templates,

    Fonts,

    Roles,
}
struct Reply {
    thumb: Option<atelier_native_lab::RgbaImage>,
    quota: Value,
    result: Result<Option<String>, String>,
}
#[path = "batch.rs"]
mod batch;
#[path = "preferences_ui.rs"]
mod preferences_ui;
#[path = "queue_ui.rs"]
mod queue_ui;
pub struct Studio {
    pub options: usize,
    nav: preferences_ui::Navigation,
    space_name: String,
    new_gateway: bool,
    pub alias: String,
    pub cover_cache: library::Covers,
    pub artist_query: String,
    pub style_negative: bool,
    pub artist_cursor: Option<usize>,
    pub prompt_rect: Option<Rect>,
    pub prompt_pin: bool,
    pub prompt_focus: bool,
    pub artist_more: bool,
    pub prefs: Preferences,
    pub section: Section,
    pub message: String,
    url: String,
    secret: String,
    quota: Value,
    pub(super) synced: Option<String>,
    pub(super) quota_hover: bool,
    pub(super) version_name: String,
    pub(super) page_title: String,
    pub(super) page_size: [u32; 2],
    count: usize,
    queue: VecDeque<Job>,
    running: Option<Job>,
    pub models_rx: Option<Receiver<Result<Vec<String>, String>>>,
    pub models_status: String,
    rx: Option<Receiver<Reply>>,
    log: VecDeque<queue_ui::ResultRow>,
    queue_filter: usize,
    confirm: Vec<Job>,
    chosen: HashSet<(String, String)>,
    pub batch_query: String,
    pub batch_typing: bool,
    pub batch_selection: bool,
    pub batch_hover: Option<(usize, usize)>,
    started: Instant,
    reconnect: bool,
    paused: HashSet<(String, String)>,
    polled: Instant,
    requests: Vec<manga_core::Request>,
    pub search: String,
    pub layouts: Vec<cpui::Bitmap>,
    pub layout_count: usize,
    pub layout_name: String,
    pub role: usize,
    pub hints: [tags::Hints; 10],
    pub restore: Option<i64>,
}
impl Default for Studio {
    fn default() -> Self {
        let prefs = Preferences::read();
        Self {
            options: 0,
            nav: Default::default(),
            space_name: String::new(),
            new_gateway: false,
            alias: prefs
                .route
                .as_ref()
                .and_then(|v| prefs.aliases.get(v))
                .cloned()
                .unwrap_or_default(),
            cover_cache: Default::default(),
            artist_query: String::new(),
            style_negative: false,
            artist_cursor: None,
            prompt_rect: None,
            prompt_pin: false,
            prompt_focus: false,
            artist_more: false,
            url: prefs.route.clone().unwrap_or_default(),
            prefs,
            section: Section::Main,
            message: String::new(),
            secret: String::new(),
            quota: Value::Null,
            synced: None,
            quota_hover: false,
            version_name: String::new(),
            page_title: String::new(),
            page_size: [832, 1216],
            count: 1,
            queue: VecDeque::new(),
            running: None,
            models_rx: None,
            models_status: String::new(),
            rx: None,
            log: VecDeque::new(),
            queue_filter: 0,
            confirm: vec![],
            chosen: HashSet::new(),
            batch_query: String::new(),
            batch_typing: false,
            batch_selection: false,
            batch_hover: None,
            started: Instant::now(),
            reconnect: true,
            paused: HashSet::new(),
            polled: Instant::now(),
            requests: vec![],
            search: String::new(),
            layouts: vec![],
            layout_count: 0,
            layout_name: String::new(),
            role: 0,
            hints: Default::default(),
            restore: None,
        }
    }
}
impl Studio {
    pub(super) fn poll_home(&mut self, ui: &mut Ui<'_>) {
        if let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok(reply) => {
                    self.rx = None;
                    self.quota = reply.quota;
                    match reply.result {
                        Ok(_) => {
                            self.prefs.reconnect = true;
                            self.save_settings();
                            self.message = "已连接".into()
                        }
                        Err(e) => self.message = e,
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ui.request_repaint_after(Duration::from_millis(60))
                }
                Err(_) => {
                    self.rx = None;
                    self.message = "查询中断".into()
                }
            }
        }
    }
    pub fn busy(&self) -> bool {
        self.rx.is_some() || !self.queue.is_empty()
    }
    pub fn save_settings(&mut self) {
        if let Err(e) = self.prefs.persist() {
            self.message = e
        }
    }
    fn connect(&mut self, route: Option<String>) {
        if self.busy() {
            return;
        }
        if let Err(e) = manga_nai::address(route.as_deref()) {
            self.message = e;
            return;
        }
        self.prefs.reconnect = false;
        self.prefs.route = route.clone();
        if let Some(address) = &route
            && !self.prefs.gateways.contains(address)
        {
            self.prefs.gateways.push(address.clone())
        }
        self.url = route.clone().unwrap_or_default();
        self.quota = Value::Null;
        self.save_settings();
        self.message = "正在查询额度…".into();
        let key = std::mem::take(&mut self.secret);
        self.dispatch(None, PathBuf::new(), key);
    }
    fn dispatch(&mut self, job: Option<Job>, dir: PathBuf, key: String) {
        let route = self.prefs.route.clone();
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.running = job.clone();
        self.started = Instant::now();
        std::thread::spawn(move || {
            let mut quota = Value::Null;
            let result = manga_nai::runtime().and_then(|rt| {
                rt.block_on(async {
                    quota = manga_nai::subscription(route.clone(), key.clone()).await?;
                    if !key.is_empty() && job.is_none() {
                        manga_nai::credential(route.clone(), "save".into(), key.clone()).await?;
                    }
                    let Some(job) = job else { return Ok(None) };
                    if !job.free(&quota) {
                        let Some(limit) = job.limit else {
                            return Err("免费条件未满足，未发送".into());
                        };
                        if spec::estimate(&job.spec, &quota) > limit {
                            return Err("费用变化，未发送".into());
                        }
                    }
                    let payload = spec::payload(&job.spec, job.guide.as_ref(), &dir)?;
                    let file =
                        manga_nai::generate(&dir, route.clone(), key.clone(), payload).await?;
                    if let Ok(updated) = manga_nai::subscription(route, key).await {
                        quota = updated
                    }
                    Ok(Some(file))
                })
            });
            let thumb = result
                .as_ref()
                .ok()
                .and_then(|v| v.as_ref())
                .and_then(|name| {
                    atelier_native_lab::media::queue_thumb(&dir.join("assets").join(name))
                });
            let _ = tx.send(Reply {
                quota,
                result,
                thumb,
            });
        });
    }
    fn queue_jobs(&mut self, ed: &Editor, paid: bool) {
        let mut held = vec![];
        for mut j in self.confirm.drain(..) {
            if !j.free(&self.quota) {
                if !paid || self.quota.is_null() {
                    held.push(j);
                    continue;
                }
                j.limit = Some(spec::estimate(&j.spec, &self.quota))
            }
            if let Some(id) = j.ticket
                && !ed.claim(id, "claimed")
            {
                continue;
            }
            if j.manual {
                let pos = self
                    .queue
                    .iter()
                    .position(|q| !q.manual)
                    .unwrap_or(self.queue.len());
                self.queue.insert(pos, j)
            } else {
                self.queue.push_back(j)
            }
        }
        self.confirm = held;
        self.message = format!("排队 {} 张", self.queue.len());
        if !self.confirm.is_empty() {
            self.section = Section::Queue
        }
    }
    pub fn submit(&mut self, ed: &Editor, mode: &str) {
        if !self.confirm.is_empty() {
            self.section = Section::Queue;
            return;
        }
        let manual = mode == "manual";
        let mut jobs = vec![];
        let mut skipped = 0;
        for (i, p) in ed.source.book.pages.iter().enumerate() {
            let frames = if p.whole {
                p.full.as_slice()
            } else {
                p.panels.as_slice()
            };
            for f in frames {
                let ticket = self
                    .requests
                    .iter()
                    .find(|r| r.revision == ed.revision && r.page == p.id && r.panel == f.id);
                let yes = match mode {
                    "manual" => i == ed.view.index && ed.panel().is_some_and(|v| v.id == f.id),
                    "missing" => f.image.is_none(),
                    "agent" => ticket.is_some() && !ed.dirty(),
                    _ => self.chosen.contains(&(p.id.clone(), f.id.clone())),
                };
                if !yes {
                    continue;
                }
                if !manual
                    && self
                        .running
                        .iter()
                        .chain(&self.queue)
                        .any(|j| j.id == f.id && j.page == p.id)
                {
                    continue;
                }
                for _ in 0..if manual { self.count } else { 1 } {
                    match Job::new(i, p, f, manual) {
                        Ok(mut j) => {
                            if mode == "agent" {
                                j.ticket = ticket.map(|r| r.id);
                                j.label.push_str(" · Agent")
                            }
                            jobs.push(j)
                        }
                        Err(e) => {
                            if manual {
                                self.message = e;
                                return;
                            }
                            skipped += 1
                        }
                    }
                }
            }
        }
        if jobs.is_empty() {
            self.message = format!("无可提交任务 · 无效 {skipped}");
            return;
        }
        self.confirm = jobs;
        if self.quota.is_null() {
            self.section = Section::Settings;
            self.message = "请先连接渠道并查询额度".into();
            return;
        }
        if self.confirm.iter().all(|j| j.free(&self.quota)) || mode == "agent" {
            self.queue_jobs(ed, false)
        } else {
            self.section = Section::Queue
        }
        if skipped > 0 {
            self.message += &format!(" · 跳过 {skipped} 个无效目标")
        }
    }
    pub fn poll(&mut self, ed: &mut Editor, cache: &mut Stream, ui: &mut Ui<'_>) {
        if let Some(rx) = &self.models_rx {
            match rx.try_recv() {
                Ok(Ok(ids)) => {
                    self.models_rx = None;
                    self.models_status = format!("已读取 {} 个上游模型", ids.len());
                    self.prefs.models = ids;
                    self.save_settings();
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ui.request_repaint_after(Duration::from_millis(100))
                }
                _ => {
                    self.models_rx = None;
                    self.models_status = "刷新失败，已保留本地模型".into();
                }
            }
        }

        if self.reconnect {
            self.reconnect = false;
            if self.prefs.reconnect && !cfg!(test) && self.rx.is_none() {
                self.dispatch(None, PathBuf::new(), String::new())
            }
        }
        if let Some(rx) = &self.rx {
            let reply = match rx.try_recv() {
                Ok(r) => Some(r),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(_) => Some(Reply {
                    thumb: None,
                    quota: Value::Null,
                    result: Err("工作线程已结束".into()),
                }),
            };
            if let Some(reply) = reply {
                self.rx = None;
                if !reply.quota.is_null() {
                    self.synced = Some(chrono::Local::now().format("%H:%M:%S").to_string());
                    self.quota = reply.quota;
                }
                let job = self.running.take();
                let label = job.as_ref().map(|j| j.label.as_str()).unwrap_or("渠道");
                match reply.result {
                    Ok(Some(image)) => {
                        let j = job.as_ref().unwrap();
                        let is_blank = ed
                            .source
                            .book
                            .pages
                            .iter()
                            .find(|p| p.id == j.page)
                            .and_then(|p| {
                                p.panels.iter().chain(p.full.iter()).find(|f| f.id == j.id)
                            })
                            .is_some_and(|f| f.image.is_none());
                        match ed.receive(
                            &j.page,
                            &j.id,
                            Take {
                                image: image.clone(),
                                generation: Some(j.spec.clone()),
                                framing: None,
                                crop: None,
                            },
                        ) {
                            Ok(i) => {
                                if is_blank {
                                    cache.invalidate_page(i);
                                }
                                self.record(j, Ok(image), reply.thumb)
                            }
                            Err(e) => self.record(j, Err(format!("{e} · {image}")), None),
                        }
                    }
                    Ok(None) => {
                        self.prefs.reconnect = true;
                        self.save_settings();
                        self.message = "已连接".into();
                        if !self.confirm.is_empty() {
                            self.section = Section::Queue
                        }
                    }
                    Err(e) => {
                        if let Some(j) = job.as_ref() {
                            self.record(j, Err(e), None)
                        } else {
                            self.message = format!("{label} · {e}")
                        }
                    }
                }
                ui.request_repaint()
            }
        }
        if self.polled.elapsed() > Duration::from_secs(2) {
            self.polled = Instant::now();
            if !self.busy() && self.confirm.is_empty() {
                match ed.refresh_external() {
                    Ok(true) => {
                        self.message = "已载入外部更新".into();
                        ui.request_repaint()
                    }
                    Err(e) => self.message = e,
                    Ok(false) => {}
                }
            }
            if let Ok(list) = ed.pending() {
                self.requests = list;
                if self.prefs.auto_agent
                    && self.confirm.is_empty()
                    && !self.quota.is_null()
                    && !self.busy()
                    && !ed.dirty()
                    && self.requests.iter().any(|r| r.revision == ed.revision)
                {
                    self.submit(ed, "agent")
                }
            }
        }
        if self.rx.is_none()
            && let Some(k) = self
                .queue
                .iter()
                .position(|j| !self.paused.contains(&(j.page.clone(), j.id.clone())))
            && let Some(j) = self.queue.remove(k)
        {
            self.dispatch(Some(j), ed.root.clone(), String::new())
        }
        ui.request_repaint_after(if self.busy() {
            Duration::from_millis(100)
        } else {
            Duration::from_secs(2)
        });
    }
    pub fn changed(&mut self, ed: &Editor, page_scope: bool) {
        for j in &self.queue {
            if ed.page().id == j.page && (page_scope || ed.panel().is_some_and(|f| f.id == j.id)) {
                self.paused.insert((j.page.clone(), j.id.clone()));
            }
        }
    }
    pub fn decide(&mut self, ed: &Editor, ui: &mut Ui<'_>) {
        if self.paused.is_empty() {
            return;
        }
        ui.text(format!("{} 格已改词，排队中暂停", self.paused.len()));
        ui.row().w_fill().gap(4).children(|ui| {
            if ui.button("同步新词").small().clicked() {
                let mut rerun = vec![];
                self.queue.retain(|j| {
                    if !self.paused.contains(&(j.page.clone(), j.id.clone())) {
                        return true;
                    }
                    if let Some((i, p)) = ed
                        .source
                        .book
                        .pages
                        .iter()
                        .enumerate()
                        .find(|(_, p)| p.id == j.page)
                        && let Some(f) = p.panels.iter().chain(p.full.iter()).find(|f| f.id == j.id)
                    {
                        match Job::new(i, p, f, j.manual) {
                            Ok(job) => rerun.push(job),
                            Err(e) => self.message = e,
                        }
                    }
                    false
                });
                self.paused.clear();
                self.confirm.extend(rerun);
                self.section = Section::Queue
            }
            if ui.button("保留原词").small().clicked() {
                self.paused.clear()
            }
            if ui.button("取消这些").small().clicked() {
                self.queue
                    .retain(|j| !self.paused.contains(&(j.page.clone(), j.id.clone())));
                self.paused.clear()
            }
        });
    }
    pub fn waiting(&self) -> usize {
        self.queue.len()
            + usize::from(self.running.is_some())
            + self.requests.len()
            + self.confirm.iter().filter(|j| j.ticket.is_none()).count()
    }
    pub fn allowance(&self) -> Option<(f64, f64)> {
        Some((
            self.quota["remaining"].as_f64()?,
            self.quota["capacity"].as_f64()?,
        ))
    }
    pub(super) fn opus(&self) -> bool {
        self.quota["opus"] == true
    }
    pub(super) fn quota_popup(&mut self, ui: &mut Ui<'_>, q: &cpui::Response) {
        let r = q.rect();
        let x = r.x.max(6.);
        let y = r.y + r.h + 5.;
        self.quota_hover = q.hovered()
            || self.quota_hover
                && ui
                    .pointer()
                    .is_some_and(|(u, v)| u >= x - 4. && u < x + 244. && v >= r.y && v < y + 186.);
        let mut refresh = q.clicked();
        if self.quota_hover && !ui.is_dialog_open("preferences") {
            let bg = ui.theme().surface;
            ui.overlay(cpui::Place::At(x, y))
                .w(240)
                .p(13)
                .gap(11)
                .rounded_lg()
                .bordered()
                .bg(bg)
                .children(|ui| {
                    ui.row().items_center().w_fill().children(|ui| {
                        ui.heading("Opus 免费额度").w_fill();
                        refresh |= mini(ui, "刷新额度", Icon::Redo, self.busy());
                    });
                    ui.row().w_fill().items_center().children(|ui| {
                        let n = self.allowance().map(|v| v.0);
                        ui.text(n.map_or("未同步".into(), |v| format!("{v:.1}%")))
                            .text_size(20)
                            .font_semibold()
                            .text_color(Color::hex(if self.opus() { 0x0b9979 } else { 0xd34f48 }))
                            .w_fill();
                        if let Some(v) = n {
                            ui.text(if self.opus() {
                                format!("约 {:.0} 张", v * 17.3)
                            } else {
                                "不可用".into()
                            });
                        }
                    });
                    ui.row().w_fill().children(|ui| {
                        ui.text(if self.quota["wallet"] == true {
                            "成员钱包"
                        } else {
                            "Anlas"
                        })
                        .w_fill();
                        ui.text(
                            self.quota["balance"]
                                .as_u64()
                                .map_or("—".into(), |n| n.to_string()),
                        )
                        .font_semibold();
                    });
                    ui.separator();
                    ui.text(if self.rx.is_some() && self.running.is_none() {
                        "同步中…".to_owned()
                    } else if let Some(t) = &self.synced {
                        format!("上次同步 {t} · 点击刷新")
                    } else if self.message.is_empty() {
                        "点击配置渠道".into()
                    } else {
                        self.message.clone()
                    })
                    .muted()
                    .text_size(12);
                });
        }
        if refresh && !self.busy() {
            if !self.prefs.reconnect {
                self.options = 0;
                ui.open_dialog("preferences");
            } else {
                self.dispatch(None, PathBuf::new(), String::new());
            }
        }
    }

    pub fn actions(&mut self, ed: &Editor, ui: &mut Ui<'_>) {
        ui.row().w_fill().items_center().gap(6).children(|ui| {
            let current = ed
                .page()
                .artist
                .as_ref()
                .and_then(|a| a.params.as_ref())
                .map_or("V5 High", |a| library::model_name(&a.model));
            let page = ed.page();
            let spec = ed.panel().and_then(|f| spec::preview(page, f).ok());
            let wide = ui.window_size().0 >= 1300. && self.prefs.sidebar.unwrap_or(398.) >= 380.;
            let label = match &spec {
                Some(g) if wide => format!("{current}   {}×{}", g.width, g.height),
                _ => current.to_owned(),
            };
            let spec_button = ui.button(label).small().ghost().response();
            if let Some(g) = spec {
                let name = page.artist.as_ref().map_or("默认画风", |r| r.name.as_str());
                ui.tooltip(
                    &spec_button,
                    format!(
                        "{name}  ·  {current}\n{} × {}  ·  {} 步  ·  CFG {:.1}",
                        g.width, g.height, g.steps, g.scale
                    ),
                );
            }
            if spec_button.clicked() {
                self.section = Section::Styles;
            }
            ui.text("").w_fill();
            ui.segmented(&mut self.count).small().children(|g| {
                for i in 1..=4 {
                    g.item(i, format!("{i} 张"));
                }
            });
        });
        let mut label = if ed.page().whole {
            "生成整页".to_owned()
        } else {
            "生成本格".to_owned()
        };
        if !self.quota.is_null()
            && let Some(f) = ed.panel()
            && let Ok(spec) = spec::preview(ed.page(), f)
        {
            if spec::free(
                &spec,
                &self.quota,
                ed.page().whole && ed.page().guide.unwrap_or_default() > 0.,
            ) {
                label.push_str(" · 免费");
            } else if !ed.page().whole || ed.page().guide.unwrap_or_default() == 0. {
                label += &format!(
                    " · 约 {} 点",
                    spec::estimate(&spec, &self.quota) as usize * self.count
                );
            }
        }
        ui.row().w_fill().gap(6).children(|ui| {
            if ui
                .button(label)
                .icon(Icon::Play)
                .primary()
                .w_fill()
                .large()
                .clicked()
            {
                self.submit(ed, "manual")
            }
            let waiting = self.waiting();
            let failed = self.log.iter().filter(|r| r.error.is_some()).count();
            let queue_label = if waiting > 0 {
                format!("队列  {waiting}")
            } else if failed > 0 {
                format!("失败  {failed}")
            } else {
                "队列".to_owned()
            };
            if ui
                .button(queue_label)
                .icon(Icon::Checklist)
                .outline()
                .large()
                .clicked()
            {
                self.queue_filter = if waiting == 0 && failed > 0 { 3 } else { 0 };
                self.section = Section::Queue
            }
        });
        ui.row().w_fill().gap(4).children(|ui| {
            if ui
                .button("整话补缺")
                .icon(Icon::Layers)
                .small()
                .ghost()
                .w_fill()
                .clicked()
            {
                self.submit(ed, "missing")
            }
            if ui
                .button("选页重绘")
                .icon(Icon::Film)
                .small()
                .ghost()
                .w_fill()
                .clicked()
            {
                self.section = Section::Batch
            }
            if super::mini(ui, "分镜模板", Icon::Files, false) {
                self.section = Section::Templates
            }
        });
    }
    fn preference_files(&mut self, ui: &mut Ui<'_>) {
        ui.row().gap(4).children(|ui| {
            if ui.button("导出偏好…").small().clicked() {
                ui.show_file_dialog(
                    "prefs-out",
                    cpui::FileDialog::save_file().file_name("atelier.json"),
                )
            }
            if ui.button("导入偏好…").small().clicked() {
                ui.show_file_dialog(
                    "prefs-in",
                    cpui::FileDialog::open_file().filter("工作台配置", &["json"]),
                )
            }
        });
        if let Some(path) = ui.file_dialog_result("prefs-out").and_then(|v| v.first()) {
            let pref = Preferences {
                artists: self.prefs.artists.clone(),
                covers: self.prefs.covers.clone(),
                layouts: self.prefs.layouts.clone(),
                roles: self.prefs.roles.clone(),
                default_artist: self.prefs.default_artist.clone(),
                default_style: self.prefs.default_style.clone(),
                sidebar: self.prefs.sidebar,
                picks: self.prefs.picks,
                tile: self.prefs.tile,
                rail: self.prefs.rail,
                columns: self.prefs.columns,
                rows: self.prefs.rows,
                layer_size: self.prefs.layer_size,
                layer_pos: self.prefs.layer_pos,
                spaces: self.prefs.spaces.clone(),
                snap: self.prefs.snap,
                autosave: self.prefs.autosave,
                favorites: self.prefs.favorites.clone(),
                bindings: self.prefs.bindings.clone(),
                system_theme: self.prefs.system_theme,
                prefetch: self.prefs.prefetch,
                dark: self.prefs.dark,
                ..Default::default()
            };
            self.message = match std::fs::write(path, serde_json::to_vec_pretty(&pref).unwrap()) {
                Ok(()) => "已导出偏好".into(),
                Err(e) => e.to_string(),
            }
        }
        if let Some(path) = ui.file_dialog_result("prefs-in").and_then(|v| v.first()) {
            if let Some(v) = std::fs::read(path)
                .ok()
                .and_then(|b| serde_json::from_slice::<Preferences>(&b).ok())
            {
                self.prefs.apply_layout(v.layout());
                self.prefs.spaces = v.spaces;
                self.prefs.artists = v.artists;
                self.prefs.covers = v.covers;
                self.cover_cache = Default::default();
                self.prefs.layouts = v.layouts;
                self.prefs.roles = v.roles;
                self.prefs.default_artist = v.default_artist;
                self.prefs.default_style = v.default_style;

                self.prefs.snap = v.snap;
                self.prefs.autosave = v.autosave;
                self.prefs.favorites = v.favorites;
                self.prefs.bindings = v.bindings;
                self.prefs.dark = v.dark;
                self.prefs.system_theme = v.system_theme;
                self.prefs.prefetch = v.prefetch;
                self.save_settings()
            } else {
                self.message = "偏好文件格式错误".into()
            }
        }
    }
    #[cfg(test)]
    pub fn preview_queue(&mut self, ed: &Editor) {
        let j = Job::new(ed.view.index, ed.page(), ed.panel().unwrap(), true).unwrap();
        self.started = Instant::now() - Duration::from_secs(7);
        self.record(
            &j,
            Ok("station.png".into()),
            atelier_native_lab::media::queue_thumb(&ed.root.join("assets/station.png")),
        );
        self.record(&j, Err("请求超时，扣点状态未知".into()), None);
        self.confirm = vec![j];
        self.section = Section::Queue;
    }
    #[cfg(test)]
    pub fn clear_preview(&mut self) {
        self.log.clear();
        self.message.clear();
        self.confirm.clear();
        self.section = Section::Main;
    }
    #[cfg(test)]
    pub fn mock(&mut self, ed: &Editor) {
        use std::{
            io::{Read, Write},
            net::TcpListener,
        };
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        self.prefs.route = Some(format!("http://{}/nai", server.local_addr().unwrap()));
        let bytes = std::fs::read(ed.root.join("assets/station.png")).unwrap();
        let handle = std::thread::spawn(move || {
            for i in 0..3 {
                let (mut conn, _) = server.accept().unwrap();
                let mut headers = vec![];
                while !headers.ends_with(b"\r\n\r\n") {
                    let mut byte = [0];
                    conn.read_exact(&mut byte).unwrap();
                    headers.push(byte[0])
                }
                let headers = String::from_utf8(headers).unwrap().to_lowercase();
                assert!(headers.contains("authorization: bearer demo"));
                let data = if i == 1 {
                    assert!(headers.starts_with("post /nai/ai/generate-image"));
                    let len = headers
                        .lines()
                        .find_map(|l| l.strip_prefix("content-length: "))
                        .unwrap()
                        .parse::<usize>()
                        .unwrap();
                    let mut body = vec![0; len];
                    conn.read_exact(&mut body).unwrap();
                    let v: Value = serde_json::from_slice(&body).unwrap();
                    assert_eq!(v["parameters"]["n_samples"], 1);
                    assert_eq!(v["action"], "generate");
                    bytes.clone()
                } else {
                    assert!(headers.starts_with("get /nai/user/subscription"));
                    serde_json::json!({"tier":3,"active":true,"usage":{"percent":50,"isNegative":false}}).to_string().into_bytes()
                };
                write!(
                    conn,
                    "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
                    data.len()
                )
                .unwrap();
                conn.write_all(&data).unwrap()
            }
        });
        let job = Job::new(ed.view.index, ed.page(), ed.panel().unwrap(), true).unwrap();
        self.dispatch(Some(job), ed.root.clone(), "demo".into());
        let reply = self
            .rx
            .take()
            .unwrap()
            .recv_timeout(Duration::from_secs(15))
            .unwrap();
        assert!(reply.result.unwrap().is_some());
        assert!(reply.thumb.is_some());
        handle.join().unwrap();
        self.running = None;
        self.prefs.route = None;
    }
    fn approvals(&mut self, ed: &Editor, ui: &mut Ui<'_>) {
        if !self.confirm.is_empty() {
            let free = self.confirm.iter().filter(|j| j.free(&self.quota)).count();
            let total = self.confirm.len();
            let unquoted = self.quota.is_null();
            let guide = self.confirm.iter().any(|j| j.guide.is_some());
            let cost: u32 = self
                .confirm
                .iter()
                .map(|j| spec::estimate(&j.spec, &self.quota))
                .sum();
            let surface = ui.theme().surface;
            ui.column()
                .p(12)
                .w_fill()
                .gap(8)
                .bg(surface)
                .rounded_lg()
                .children(|ui| {
                    ui.row().w_fill().items_center().children(|ui| {
                        ui.text(format!("待确认   {total} 张"))
                            .font_semibold()
                            .w_fill();
                        if ui.button("放弃").small().ghost().clicked() {
                            self.confirm.clear()
                        }
                    });
                    ui.scroll()
                        .w_fill()
                        .h((total.min(4) * 28) as f32)
                        .gap(4)
                        .children(|ui| {
                            for j in &self.confirm {
                                ui.row()
                                    .w_fill()
                                    .items_center()
                                    .h(24)
                                    .gap(4)
                                    .children(|ui| {
                                        ui.text(&j.label).w_fill();
                                        ui.text(format!("{} × {}", j.spec.width, j.spec.height))
                                            .muted()
                                            .text_size(12);
                                        let price = if unquoted || j.guide.is_some() {
                                            "待核对".to_string()
                                        } else if j.free(&self.quota) {
                                            "免费".to_string()
                                        } else {
                                            format!("{} 点", spec::estimate(&j.spec, &self.quota))
                                        };
                                        ui.text(price).text_size(12);
                                    });
                            }
                        });
                    if unquoted {
                        if ui
                            .button("连接渠道并查询额度")
                            .icon(Icon::Link)
                            .primary()
                            .w_fill()
                            .clicked()
                        {
                            self.options = 0;
                            ui.open_dialog("preferences")
                        }
                    } else {
                        if guide {
                            ui.text("引导图费用未知").muted();
                        }
                        if ui
                            .button(if guide {
                                "含未知费用，确认全部生成".to_string()
                            } else {
                                format!("全部生成 · 预计 {cost} Anlas")
                            })
                            .primary()
                            .w_fill()
                            .clicked()
                        {
                            self.queue_jobs(ed, true)
                        }
                        if free > 0
                            && free < total
                            && ui
                                .button(format!("只跑免费部分 · {free} 张"))
                                .outline()
                                .w_fill()
                                .clicked()
                        {
                            self.queue_jobs(ed, false)
                        }
                    }
                });
        }
        if !self.requests.is_empty() && ui.button("读取 Agent 任务").clicked() {
            self.submit(ed, "agent")
        }
    }
}
