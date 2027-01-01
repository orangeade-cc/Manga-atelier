use super::*;
use manga_core::{Operation, Patch, Project};
use reader_view::Reader;
struct Cover {
    title: String,
    count: usize,
    resume: usize,
    chapter: String,
    previews: Vec<(String, String, cpui::Bitmap)>,
    image: Option<cpui::Bitmap>,
}
#[derive(Default)]
pub struct Shelf {
    window: Option<Window>,
    gallery: gallery::Gallery,
    reader: Option<Reader>,
    prefs: studio::Preferences,
    art_covers: library::Covers,
    covers: std::collections::HashMap<PathBuf, Cover>,
    error: String,
    title: String,
    filter: String,
    create: bool,
    tab: usize,
    example: PathBuf,
}
pub fn create(
    root: &Path,
    title: &str,
    artist: Option<manga_core::Recipe>,
) -> Result<PathBuf, String> {
    let title = title.trim();
    if title.is_empty()
        || title.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        || title.ends_with(['.', ' '])
    {
        return Err("请输入有效工程名".into());
    }
    let dir = root.join(title);
    let mut db = Project::create(&dir, title.to_owned()).map_err(|e| e.to_string())?;
    let mut page: manga_core::Page = serde_json::from_value(
        serde_json::json!({"id":"page-1","title":"封面","width":832,"height":1216,"panels":[]}),
    )
    .unwrap();
    page.panels.push(atelier_native_lab::editor::blank_panel(
        "frame-1".into(),
        [0., 0., 1., 1.],
    ));
    page.artist = artist;
    db.save_draft(Patch {
        base_revision: db.current_revision().map_err(|e| e.to_string())?,
        message: "创建封面".into(),
        operations: vec![Operation::InsertPage { before: None, page }],
    })
    .map_err(|e| e.to_string())?;
    Ok(dir)
}
impl Shelf {
    pub fn start(args: Option<PathBuf>, example: PathBuf) -> Self {
        let mut s = Self {
            prefs: studio::Preferences::read(),
            example,
            ..Self::default()
        };
        if let Some(path) = args {
            s.open(path)
        }
        s
    }
    fn open(&mut self, mut path: PathBuf) {
        if path.is_file() {
            path.pop();
        }
        match Window::new(&path) {
            Ok(mut win) => {
                win.tools.mode = super::Mode::Frames;
                if let Some(i) = self
                    .prefs
                    .last_page
                    .get(&path)
                    .and_then(|id| win.ed.source.book.pages.iter().position(|p| &p.id == id))
                {
                    win.ed.navigate(Action::Goto(i));
                } else if path != self.example {
                    win.ed.navigate(Action::Goto(0))
                }
                self.prefs.recent.retain(|p| p != &path);
                self.prefs.recent.insert(0, path);
                self.prefs.recent.truncate(40);
                self.prefs
                    .last_page
                    .retain(|dir, _| self.prefs.recent.contains(dir));
                win.studio.prefs.last_page.clone_from(&self.prefs.last_page);
                if let Err(e) = self.prefs.persist() {
                    win.ed.error = e
                }
                win.studio.prefs.recent.clone_from(&self.prefs.recent);
                self.window = Some(win);
                self.error.clear();
                self.covers.clear()
            }
            Err(e) => self.error = e,
        }
    }
    fn remember(win: &mut Window) {
        let id = win.ed.page().id.clone();
        win.studio.prefs.last_page.insert(win.ed.root.clone(), id);
        win.studio.save_settings();
    }
    fn cover(path: &Path, last: Option<&String>, featured: bool, example: bool) -> Cover {
        let mut cover = Cover {
            title: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            count: 0,
            resume: 0,
            chapter: String::new(),
            previews: vec![],
            image: None,
        };
        if let Ok(src) = atelier_native_lab::Source::open_stream(path) {
            cover.title = src.book.title.clone();
            cover.count = src.book.pages.len();
            cover.resume = src
                .book
                .pages
                .iter()
                .position(|p| Some(&p.id) == last)
                .unwrap_or(usize::from(example && cover.count > 1));

            cover.chapter = src.page(cover.resume).title.clone();
            let preview = |index| {
                let p = src.page(index);
                let scale = (300. / p.width as f32).min(420. / p.height as f32);
                let pix = src.draft_preview(
                    p,
                    (p.width as f32 * scale).round().max(1.) as u32,
                    (p.height as f32 * scale).round().max(1.) as u32,
                )?;
                cpui::Bitmap::from_rgba(pix.width(), pix.height(), pix.take())
            };
            cover.image = if featured {
                preview(0)
            } else {
                let p = src.page(0);
                p.full
                    .iter()
                    .filter(|_| p.whole)
                    .chain(p.panels.iter())
                    .find_map(|f| atelier_native_lab::thumbnail(path, f.image.as_ref()?, f.crop))
                    .and_then(|img| {
                        cpui::Bitmap::from_rgba(img.width(), img.height(), img.into_raw())
                    })
            };
            if featured {
                let first = (cover.resume + 1).min(cover.count.saturating_sub(4)).max(1);
                for i in first..(first + 4).min(cover.count) {
                    if let Some(bitmap) = preview(i) {
                        cover.previews.push((
                            src.page(i).id.clone(),
                            format!("P{:02}   {}", i + 1, src.page(i).title),
                            bitmap,
                        ));
                    }
                }
            }
        }
        cover
    }
    fn home(&mut self, ui: &mut Ui<'_>) {
        super::appearance::theme(ui, &self.prefs);
        let rail = ui.theme().muted;
        let cols = ((ui.window_size().0 - 264.) / 174.).floor().max(1.) as usize;
        let mut next = None;
        let mut target = None;
        ui.row().fill().gap(0).children(|ui| {
            ui.column()
                .w(210)
                .h_fill()
                .gap(7)
                .p(16)
                .bg(rail)
                .children(|ui| {
                    ui.row().items_center().h(46).gap(9).children(|ui| {
                        ui.text("Manga Atelier").font_semibold().text_size(18);
                    });
                    for (i, title) in ["工程书架", "本地图片", "收藏画风"].iter().enumerate()
                    {
                        let b = ui
                            .button(*title)
                            .icon([Icon::Home, Icon::Folders, Icon::Palette][i])
                            .w_fill();
                        if (if i == self.tab {
                            b.primary()
                        } else {
                            b.ghost()
                        })
                        .clicked()
                        {
                            self.tab = i;
                            self.filter.clear();
                            self.create = false
                        }
                    }
                    if ui
                        .button("个人素材")
                        .icon(Icon::Image)
                        .ghost()
                        .w_fill()
                        .clicked()
                    {
                        self.gallery.personal();
                        ui.request_repaint()
                    }
                    ui.column().h_fill().children(|_| {});
                    if ui
                        .button("打开工程…")
                        .icon(Icon::FolderOpen)
                        .outline()
                        .w_fill()
                        .clicked()
                    {
                        ui.show_file_dialog(
                            "open",
                            cpui::FileDialog::open_file().filter("漫画工程", &["manga"]),
                        )
                    }
                    if ui
                        .button("新建工程")
                        .icon(Icon::Plus)
                        .primary()
                        .w_fill()
                        .clicked()
                    {
                        self.create = true;
                        self.tab = 0
                    }
                    if let Some(p) = ui.file_dialog_result("open").and_then(|v| v.first()) {
                        next = Some(p.clone())
                    }
                    if !self.error.is_empty() {
                        ui.text(&self.error).text_color(Color::hex(0xba332c));
                    }
                });
            ui.scroll().fill().p(24).gap(18).children(|ui| {
                if self.tab == 1 {
                    ui.heading("本地图片");
                    if ui.button("打开图片文件夹…").clicked() {
                        ui.show_file_dialog("folder", cpui::FileDialog::open_folder())
                    }
                    let mut folder = ui
                        .file_dialog_result("folder")
                        .and_then(|v| v.first())
                        .cloned();
                    for dir in &self.prefs.folders {
                        if ui.button(dir.display().to_string()).clicked() {
                            folder = Some(dir.clone())
                        }
                    }
                    if let Some(path) = folder {
                        match Reader::folder(&path) {
                            Ok(r) => {
                                self.reader = Some(r);
                                self.prefs.folders.retain(|p| p != &path);
                                self.prefs.folders.insert(0, path);
                                if let Err(e) = self.prefs.persist() {
                                    self.error = e
                                }
                            }
                            Err(e) => self.error = e,
                        }
                    }
                    return;
                }
                if self.tab == 2 {
                    ui.heading("收藏画风");
                    if self.prefs.artists.is_empty() {
                        ui.text("暂无收藏").muted();
                    }
                    ui.text_input(&mut self.filter)
                        .placeholder("搜索收藏")
                        .w_fill();
                    for a in self.prefs.artists.clone() {
                        if !a.name.to_lowercase().contains(&self.filter.to_lowercase()) {
                            continue;
                        }
                        ui.row().w_fill().items_center().gap(12).children(|ui| {
                            self.art_covers.tile(ui, &self.prefs, &a.name, 60);
                            ui.text(&a.name).font_semibold().w_fill();
                            if let Some(params) = &a.params {
                                ui.text(format!(
                                    "{} · {} 步 · CFG {:.1}",
                                    library::model_name(&params.model),
                                    params.steps,
                                    params.scale
                                ))
                                .muted();
                            }
                            if ui
                                .button(if self.prefs.default_artist.as_ref() == Some(&a.name) {
                                    "默认"
                                } else {
                                    "设为默认"
                                })
                                .clicked()
                            {
                                self.prefs.default_artist = Some(a.name.clone());
                                if let Err(e) = self.prefs.persist() {
                                    self.error = e
                                }
                            }
                        });
                    }
                    return;
                }
                ui.row().w_fill().items_center().gap(16).children(|ui| {
                    ui.heading("工程书架").w_fill();
                    ui.text_input(&mut self.filter)
                        .placeholder("搜索作品")
                        .w(260);
                });
                if self.create {
                    ui.row().gap(8).children(|ui| {
                        ui.text_input(&mut self.title)
                            .placeholder("作品名称")
                            .w(288);
                        if ui.button("选择位置并创建…").primary().clicked() {
                            ui.show_file_dialog("new", cpui::FileDialog::open_folder())
                        }
                        if ui.button("取消").clicked() {
                            self.create = false
                        }
                    });
                    if let Some(dir) = ui.file_dialog_result("new").and_then(|v| v.first()) {
                        let artist = self
                            .prefs
                            .artists
                            .iter()
                            .find(|r| Some(&r.name) == self.prefs.default_artist.as_ref())
                            .cloned();
                        match create(dir, &self.title, artist) {
                            Ok(p) => {
                                next = Some(p);
                                self.create = false;
                                self.title.clear()
                            }
                            Err(e) => self.error = e,
                        }
                    }
                }
                let mut dirs = self.prefs.recent.clone();
                if self.example.join("project.manga").is_file() && !dirs.contains(&self.example) {
                    dirs.push(self.example.clone())
                }
                let q = self.filter.trim().to_lowercase();
                for (i, path) in dirs.iter().enumerate() {
                    self.covers.entry(path.clone()).or_insert_with(|| {
                        Self::cover(
                            path,
                            self.prefs.last_page.get(path),
                            i == 0,
                            path == &self.example,
                        )
                    });
                }
                dirs.retain(|p| self.covers[p].title.to_lowercase().contains(&q));
                if dirs.is_empty() {
                    ui.text("没有匹配的工程").muted();
                }
                let surface = ui.theme().surface;
                if q.is_empty()
                    && !self.create
                    && let Some(path) = dirs.first()
                    && self.covers[path].count > 0
                {
                    let c = &self.covers[path];
                    let room = ui.window_size().0;
                    ui.row()
                        .w_fill()
                        .gap(24)
                        .p(19)
                        .bg(surface)
                        .rounded_lg()
                        .items_center()
                        .children(|ui| {
                            if let Some(img) = &c.image
                                && book_image(ui, img, 156., 216., &c.title)
                            {
                                next = Some(path.clone());
                            }
                            ui.column().w_fill().gap(12).children(|ui| {
                                ui.text(if self.prefs.last_page.contains_key(path) {
                                    "继续编辑"
                                } else {
                                    "最近打开"
                                })
                                .muted()
                                .text_size(12);
                                ui.text(&c.title).font_semibold().text_size(20);
                                ui.text(format!(
                                    "P{:02} / {}    {}",
                                    c.resume + 1,
                                    c.count,
                                    c.chapter
                                ))
                                .muted();
                                ui.row().gap(8).children(|ui| {
                                    if ui
                                        .button("进入工程")
                                        .icon(Icon::PenTool)
                                        .primary()
                                        .clicked()
                                    {
                                        next = Some(path.clone());
                                    }
                                    if ui.button("总览").icon(Icon::Files).outline().clicked() {
                                        next = Some(path.clone());
                                        target = Some(String::new());
                                    }
                                });
                            });
                            if !c.previews.is_empty() {
                                ui.row().gap(10).children(|ui| {
                                    let n = if room >= 1300. {
                                        4
                                    } else if room >= 1150. {
                                        3
                                    } else {
                                        2
                                    };
                                    for (id, title, img) in c.previews.iter().take(n) {
                                        ui.column().gap(7).w(99).children(|ui| {
                                            if book_image(ui, img, 99., 145., title) {
                                                target = Some(id.clone());
                                                next = Some(path.clone());
                                            }
                                            ui.text(title.chars().take(10).collect::<String>())
                                                .muted()
                                                .text_size(12);
                                        });
                                    }
                                });
                            }
                        });
                    dirs.remove(0);
                }
                if !dirs.is_empty() {
                    ui.text(format!(
                        "{}   ·   {}",
                        if q.is_empty() {
                            "其他工程"
                        } else {
                            "搜索结果"
                        },
                        dirs.len()
                    ))
                    .font_semibold();
                }
                for group in dirs.chunks(cols) {
                    ui.row().w_fill().gap(20).children(|ui| {
                        for path in group {
                            let c = &self.covers[path];
                            ui.column().w(150).gap(5).children(|ui| {
                                if let Some(img) = &c.image
                                    && book_image(ui, img, 150., 210., &c.title)
                                {
                                    next = Some(path.clone());
                                }
                                if ui.button(&c.title).ghost().w_fill().clicked() {
                                    next = Some(path.clone());
                                }
                                ui.text(if c.count > 0 {
                                    format!("P{:02} / {}", c.resume + 1, c.count)
                                } else {
                                    "无法读取".into()
                                })
                                .muted();
                            });
                        }
                    });
                }
            });
        });
        if let Some(path) = next {
            self.open(path);
            if let (Some(id), Some(win)) = (target, &mut self.window) {
                if id.is_empty() {
                    win.show_overview()
                } else if let Some(i) = win.ed.source.book.pages.iter().position(|p| p.id == id) {
                    win.ed.navigate(Action::Goto(i));
                }
            }
            ui.request_repaint()
        }
    }
}
fn book_image(ui: &mut Ui<'_>, img: &cpui::Bitmap, w: f32, h: f32, title: &str) -> bool {
    let (iw, ih) = img.size();
    let k = ((w - 4.) / iw as f32).min((h - 4.) / ih as f32);
    let edge = ui.theme().border;
    let (_, r) = ui
        .column()
        .w(w)
        .h(h)
        .items_center()
        .justify_center()
        .bg(edge)
        .rounded_sm()
        .children_with_response(|ui| {
            ui.image(img).size(iw as f32 * k, ih as f32 * k);
        });
    ui.tooltip(&r, title);
    if r.hovered() {
        ui.set_cursor(cpui::CursorIcon::Pointer);
    }
    r.clicked()
}
impl App for Shelf {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if self.gallery.open {
            self.gallery.ui(ui, None);
            if !self.gallery.open {
                ui.request_repaint()
            }
            return;
        }
        if let Some(reader) = &mut self.reader {
            reader.ui(ui);
            if let Some(i) = reader.exit {
                if let Some(win) = &mut self.window {
                    win.ed.navigate(Action::Goto(i));
                    win.ed.publish(true)
                }
                self.reader = None;
                ui.request_repaint()
            }
        } else if let Some(win) = &mut self.window {
            win.ui(ui);
            if win.bookcase {
                win.bookcase = false;
                if !win.studio.busy() && !win.tools.busy() && win.ed.save() {
                    Self::remember(win);
                    self.prefs = studio::Preferences::read();
                    self.covers.clear();
                    self.art_covers = Default::default();
                    self.window = None;
                    ui.request_repaint()
                }
            } else if win.reading {
                win.reading = false;
                self.reader = Some(Reader::book(&win.ed));
                ui.request_repaint()
            }
        } else {
            self.home(ui)
        }
    }
    fn paint(&mut self, tag: u32, frame: &mut Frame<'_>, r: Rect) {
        if tag == 77 {
            if let Some(reader) = &self.reader {
                reader.paint(frame, r)
            }
        } else if let Some(win) = &mut self.window {
            win.paint(tag, frame, r)
        }
    }
    fn close_requested(&mut self, w: cpui::Window) -> bool {
        if let Some(reader) = &mut self.reader
            && !reader.clean()
        {
            return false;
        }
        self.window.as_mut().is_none_or(|win| {
            let ok = win.close_requested(w);
            if ok {
                Self::remember(win);
            }
            ok
        })
    }
}

#[cfg(test)]
impl Shelf {
    pub(super) fn test_resume(&mut self, dir: &Path) {
        let id = atelier_native_lab::Source::open_stream(dir)
            .unwrap()
            .page(27)
            .id
            .clone();
        self.prefs.last_page.insert(dir.to_owned(), id.clone());
        let cover = Self::cover(dir, Some(&id), true, false);
        assert_eq!(cover.resume, 27);
        assert!(cover.image.is_some() && cover.previews.len() == 4);
        self.open(dir.to_owned());
        assert_eq!(self.window.as_ref().unwrap().ed.page().id, id);
        self.window = None;
    }
}
