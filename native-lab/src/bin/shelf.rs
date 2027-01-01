use super::*;
use manga_core::{Operation, Patch, Project};
use reader_view::Reader;
struct Cover {
    title: String,
    count: usize,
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
                if path != self.example {
                    win.ed.navigate(Action::Goto(0))
                }
                self.prefs.recent.retain(|p| p != &path);
                self.prefs.recent.insert(0, path);
                self.prefs.recent.truncate(40);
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
    fn cover(path: &Path) -> Cover {
        let mut cover = Cover {
            title: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            count: 0,
            image: None,
        };
        if let Ok(src) = atelier_native_lab::Source::open_stream(path) {
            let p = src.page(0);
            cover.title = src.book.title.clone();
            cover.count = src.book.pages.len();
            if let Some(f) = p
                .full
                .iter()
                .filter(|_| p.whole)
                .chain(p.panels.iter())
                .find(|f| f.image.is_some())
                && let Some(raw) =
                    atelier_native_lab::thumbnail(path, f.image.as_ref().unwrap(), f.crop)
            {
                cover.image = cpui::Bitmap::from_rgba(raw.width(), raw.height(), raw.into_raw());
            }
        }
        cover
    }
    fn home(&mut self, ui: &mut Ui<'_>) {
        super::appearance::theme(ui, self.prefs.dark);
        let rail = ui.theme().muted;
        let cols = ((ui.window_size().0 - 264.) / 174.).floor().max(1.) as usize;
        let mut next = None;
        ui.row().fill().gap(0).children(|ui| {
            ui.column()
                .w(210)
                .h_fill()
                .gap(12)
                .p(20)
                .bg(rail)
                .children(|ui| {
                    ui.heading("Manga Atelier");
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
                        .outline()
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
                    ui.heading("工程书架");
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
                for group in dirs.chunks(cols) {
                    ui.row().w_fill().gap(20).children(|ui| {
                        for path in group {
                            let c = self
                                .covers
                                .entry(path.clone())
                                .or_insert_with(|| Self::cover(path));
                            if !c.title.contains(&self.filter) {
                                continue;
                            }
                            ui.column().w(150).gap(6).children(|ui| {
                                if let Some(img) = &c.image {
                                    if ui.image(img).size(150, 210).response().clicked() {
                                        next = Some(path.clone())
                                    }
                                } else if ui.button("打开").w(150).clicked() {
                                    next = Some(path.clone())
                                }
                                if ui.button(&c.title).w_fill().clicked() {
                                    next = Some(path.clone())
                                }
                                ui.text(format!("{} 页", c.count)).muted();
                            });
                        }
                    });
                }
            });
        });
        if let Some(path) = next {
            self.open(path);
            ui.request_repaint()
        }
    }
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
        self.window
            .as_mut()
            .is_none_or(|win| win.close_requested(w))
    }
}
