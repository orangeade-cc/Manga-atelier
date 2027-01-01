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
    settings: Option<Studio>,
    draft: Option<(Option<String>, manga_core::Recipe, Option<String>)>,
    folders: std::collections::HashMap<PathBuf, Option<cpui::Bitmap>>,
    icon: Option<cpui::Bitmap>,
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
        if !cfg!(test) {
            let path = s.example.with_file_name("寄往明天的信");
            if path.join("project.manga").is_file() && !s.prefs.recent.contains(&path) {
                s.prefs.recent.insert(0, path);
            }
        }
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
                        ui.image(self.icon.get_or_insert_with(app_icon))
                            .size(27, 27);
                        ui.text("Manga Atelier").font_semibold().text_size(16);
                    });
                    for (i, title) in ["书架", "看图器", "画师串", "设置"].iter().enumerate()
                    {
                        let b = ui
                            .button(*title)
                            .icon([Icon::Home, Icon::Image, Icon::Palette, Icon::Gear][i])
                            .w_fill();
                        if (if i == self.tab {
                            b.primary()
                        } else {
                            b.ghost()
                        })
                        .clicked()
                        {
                            if i == 3 {
                                self.settings = Some(Studio::default());
                                ui.open_dialog("preferences");
                            } else {
                                self.tab = i;
                            }
                            self.filter.clear();
                            self.create = false
                        }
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
                    ui.heading("看图器");
                    if ui
                        .button("打开图片文件夹…")
                        .icon(Icon::FolderOpen)
                        .clicked()
                    {
                        ui.show_file_dialog("folder", cpui::FileDialog::open_folder())
                    }
                    let mut folder = ui
                        .file_dialog_result("folder")
                        .and_then(|v| v.first())
                        .cloned();
                    if !self.prefs.folders.is_empty() {
                        ui.text("最近打开").font_semibold();
                    }
                    ui.flow().w_fill().gap(18).children(|ui| {
                        for dir in &self.prefs.folders {
                            let image = self
                                .folders
                                .entry(dir.clone())
                                .or_insert_with(|| reader_view::folder_cover(dir));
                            let name = dir.file_name().unwrap_or_default().to_string_lossy();
                            ui.column().w(154).gap(5).children(|ui| {
                                if let Some(img) = image
                                    && book_image(ui, img, 150., 136., &name)
                                {
                                    folder = Some(dir.clone())
                                }
                                let b = ui
                                    .button(name.chars().take(11).collect::<String>())
                                    .icon(Icon::FolderOpen)
                                    .ghost()
                                    .w_fill()
                                    .response();
                                ui.tooltip(&b, dir.to_string_lossy());
                                if b.clicked() {
                                    folder = Some(dir.clone())
                                }
                            });
                        }
                    });
                    ui.text("书架").font_semibold();
                    let mut dirs = self.prefs.recent.clone();
                    if !dirs.contains(&self.example) && self.example.join("project.manga").is_file()
                    {
                        dirs.push(self.example.clone())
                    }
                    ui.flow().w_fill().gap(18).children(|ui| {
                        for path in dirs {
                            let c = self.covers.entry(path.clone()).or_insert_with(|| {
                                Self::cover(
                                    &path,
                                    self.prefs.last_page.get(&path),
                                    false,
                                    path == self.example,
                                )
                            });
                            ui.column().w(150).gap(5).children(|ui| {
                                if c.image
                                    .as_ref()
                                    .is_some_and(|img| book_image(ui, img, 150., 210., &c.title))
                                    || ui.button(&c.title).ghost().w_fill().clicked()
                                {
                                    next = Some(path.clone());
                                }
                                ui.text(format!("{} 页", c.count)).muted();
                            });
                        }
                    });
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
                    self.artists(ui);
                    return;
                }
                ui.row().w_fill().items_center().gap(16).children(|ui| {
                    ui.heading("书架").w_fill();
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
        if let Some(settings) = &mut self.settings {
            settings.poll_home(ui);
            settings.preferences_dialog(ui, 380., 0);
            if !ui.is_dialog_open("preferences") && !settings.busy() {
                self.prefs = studio::Preferences::read();
                self.settings = None;
            }
        }
        self.edit_artist(ui);
        if let Some(path) = next {
            self.open(path);
            if self.tab == 1
                && let Some(win) = &self.window
            {
                self.reader = Some(Reader::book(&win.ed));
            }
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
impl Shelf {
    fn artists(&mut self, ui: &mut Ui<'_>) {
        ui.row().w_fill().items_center().gap(12).children(|ui| {
            ui.heading("画师串").w_fill();
            ui.text_input(&mut self.filter)
                .placeholder("搜索画师串")
                .w(240);
            if ui.button("添加画师串").primary().icon(Icon::Plus).clicked() {
                self.draft = Some((
                    None,
                    manga_core::Recipe {
                        name: String::new(),
                        params: Some(spec::defaults()),
                        ..spec::recipe()
                    },
                    None,
                ));
                ui.open_dialog("edit-artist");
            }
        });
        let query = self.filter.to_lowercase();
        ui.flow().w_fill().gap(22).children(|ui| {
            for a in self.prefs.artists.clone() {
                if !a.name.to_lowercase().contains(&query)
                    && !a.prompt.to_lowercase().contains(&query)
                {
                    continue;
                }
                ui.column().w(166).gap(7).children(|ui| {
                    let click = self.art_covers.tile(ui, &self.prefs, &a.name, 166);
                    ui.row().items_center().w_fill().gap(4).children(|ui| {
                        let edit = ui.button(&a.name).ghost().w_fill().response();
                        ui.tooltip(&edit, "编辑画师串");
                        if click || edit.clicked() {
                            self.draft = Some((
                                Some(a.name.clone()),
                                a.clone(),
                                self.prefs.covers.get(&a.name).cloned(),
                            ));
                            ui.open_dialog("edit-artist");
                        }
                        let active = self.prefs.default_artist.as_ref() == Some(&a.name);
                        let star = ui
                            .button(if active { "★" } else { "☆" })
                            .ghost()
                            .small()
                            .response();
                        ui.tooltip(
                            &star,
                            if active {
                                "默认画师串"
                            } else {
                                "设为默认"
                            },
                        );
                        if star.clicked() {
                            self.prefs.default_artist = Some(a.name.clone());
                            if let Err(e) = self.prefs.persist() {
                                self.error = e;
                            }
                        }
                    });
                });
            }
        });
    }
    fn edit_artist(&mut self, ui: &mut Ui<'_>) {
        use base64::{Engine, engine::general_purpose::STANDARD};
        let Some((old, r, cover)) = &mut self.draft else {
            return;
        };
        let mut save = false;
        ui.dialog("edit-artist").w(632).children(|ui| {
            ui.row().w_fill().items_center().children(|ui| {
                ui.heading(if old.is_some() {
                    "编辑画师串"
                } else {
                    "添加画师串"
                })
                .w_fill();
                if mini(ui, "取消", Icon::Close, false) {
                    ui.close_dialog("edit-artist");
                }
            });
            if let Some(img) = ui
                .file_dialog_result("art-cover")
                .and_then(|p| p.first())
                .and_then(|p| atelier_native_lab::media::cover(p))
            {
                *cover = Some(STANDARD.encode(img));
            }
            ui.row().w_fill().gap(16).children(|ui| {
                ui.column().w(122).gap(6).children(|ui| {
                    let img = cover
                        .as_ref()
                        .and_then(|s| STANDARD.decode(s).ok())
                        .and_then(|b| cpui::Bitmap::from_png(&b).ok());
                    let hit = if let Some(img) = img {
                        ui.image(&img).size(122, 122).response().clicked()
                    } else {
                        false
                    };
                    if ui.button("选择配图").icon(Icon::Image).w_fill().clicked() || hit {
                        ui.show_file_dialog(
                            "art-cover",
                            cpui::FileDialog::open_file()
                                .filter("图片", &["jpg", "jpeg", "png", "webp"]),
                        );
                    }
                });
                ui.column().w_fill().gap(8).children(|ui| {
                    ui.text_input(&mut r.name)
                        .placeholder("画师串名称")
                        .w_fill();
                    let a = r.params.get_or_insert_with(spec::defaults);
                    let mut models = spec::MODELS
                        .map(|(n, id)| (id.to_string(), n.to_string()))
                        .to_vec();
                    if !models.iter().any(|(id, _)| *id == a.model) {
                        models.push((a.model.clone(), a.model.clone()));
                    }
                    ui.row().items_center().w_fill().children(|ui| {
                        ui.text("模型");
                        ui.select(&mut a.model, &models).w_fill();
                    });
                    ui.row().items_center().w_fill().children(|ui| {
                        ui.text("采样器");
                        ui.text_input(&mut a.sampler).w_fill();
                    });
                    ui.row().items_center().w_fill().children(|ui| {
                        ui.text("步数");
                        ui.number_input(&mut a.steps, 1..=50).w_fill();
                        ui.text("CFG");
                        ui.number_input(&mut a.scale, 1.0..=10.0).w_fill();
                    });
                });
            });
            ui.text("正词").font_semibold();
            ui.textarea(&mut r.prompt).h(100).w_fill();
            ui.text("负词").font_semibold();
            ui.textarea(&mut r.negative).h(70).w_fill();
            let duplicate = old.as_ref() != Some(&r.name)
                && self.prefs.artists.iter().any(|a| a.name == r.name);
            ui.row().w_fill().items_center().children(|ui| {
                ui.text(if duplicate { "名称已存在" } else { "" }).w_fill();
                if ui.button("取消").ghost().clicked() {
                    ui.close_dialog("edit-artist");
                }
                save = ui
                    .button("保存")
                    .primary()
                    .disabled(
                        duplicate
                            || r.name.trim().is_empty()
                            || r.params
                                .as_ref()
                                .is_none_or(|a| a.sampler.trim().is_empty()),
                    )
                    .clicked();
            });
        });
        if save {
            if let Some(name) = old {
                self.prefs.artists.retain(|a| a.name != *name);
                self.prefs.covers.remove(name);
                if self.prefs.default_artist.as_ref() == Some(name) {
                    self.prefs.default_artist = Some(r.name.clone());
                }
            }
            if let Some(img) = cover.take() {
                self.prefs.covers.insert(r.name.clone(), img);
            }
            self.prefs.artists.insert(0, r.clone());
            self.art_covers = Default::default();
            if let Err(e) = self.prefs.persist() {
                self.error = e;
            }
            ui.close_dialog("edit-artist");
            ui.request_repaint();
        }
        if !ui.is_dialog_open("edit-artist") {
            self.draft = None;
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
        if let Some(reader) = &mut self.reader {
            reader.ui(ui);
            if let Some(win) = &mut self.window {
                reader.sync_masks(&mut win.ed);
                if win.ed.due() || ui.shortcut_pressed(Shortcut::command('s')) {
                    win.ed.save();
                }
                if let Some(t) = win.ed.save_in() {
                    ui.request_repaint_after(t);
                }
            }
            if let Some(i) = reader.exit {
                if let Some(win) = &mut self.window {
                    win.ed.navigate(Action::Goto(i));
                    win.tools.switch(&mut win.ed, Mode::Edit);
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
        if matches!(tag, 77 | 78) {
            if let Some(reader) = &self.reader {
                reader.paint(tag, frame, r)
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
