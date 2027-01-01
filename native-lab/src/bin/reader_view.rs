use super::*;
use atelier_native_lab::{Preview, Source, paint};
use manga_core::{Page, Stroke, photo};
use std::{
    collections::{HashMap, HashSet},
    sync::mpsc::{Receiver, channel},
};

struct Photo {
    path: PathBuf,
    version: String,
}
pub struct Reader {
    pages: Vec<Page>,
    local: Vec<Photo>,
    project: Option<PathBuf>,
    images: HashMap<usize, Preview>,
    requests: Option<(usize, Receiver<Result<Preview, String>>)>,
    visible: Vec<(usize, Box2)>,
    single: bool,
    offset: f32,
    width: f32,
    first: Option<usize>,
    active: usize,
    dirty: HashSet<usize>,
    stroke: Option<usize>,
    erase: bool,
    brush: u16,
    notice: String,
    pub exit: Option<usize>,
    failed: HashSet<usize>,
}
fn scan(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for ent in entries.flatten() {
            let p = ent.path();
            if p.is_symlink() {
                continue;
            }
            if p.is_dir() {
                if !p.ends_with(".atelier-backups") && !p.join("project.manga").exists() {
                    scan(&p, out)
                }
            } else if matches!(
                photo::ext(&p).as_str(),
                "png" | "jpg" | "jpeg" | "webp" | "svg"
            ) {
                out.push(p)
            }
        }
    }
}
impl Reader {
    pub fn folder(path: &Path) -> Result<Self, String> {
        let mut files = vec![];
        scan(path, &mut files);
        files.sort();
        let mut local = vec![];
        let mut pages = vec![];
        for path in files {
            if let (Ok((w, h)), Ok(version)) = (
                atelier_native_lab::image_dimensions(&path),
                photo::version(&path),
            ) {
                if w == 0 || h == 0 {
                    continue;
                }
                let title = path.file_name().unwrap().to_string_lossy().into_owned();
                let p=serde_json::from_value(serde_json::json!({"width":w,"height":h,"id":format!("p{}",local.len()),"title":title,"panels":[]})).unwrap();
                local.push(Photo { path, version });
                pages.push(p)
            }
        }
        if local.is_empty() {
            return Err("文件夹没有可读取的图片".into());
        }
        Ok(Self::new(pages, local, None, 0))
    }
    pub fn book(ed: &Editor) -> Self {
        Self::new(
            ed.source.book.pages.clone(),
            vec![],
            Some(ed.root.clone()),
            ed.view.index,
        )
    }
    fn new(pages: Vec<Page>, local: Vec<Photo>, project: Option<PathBuf>, i: usize) -> Self {
        Self {
            pages,
            local,
            project,
            images: HashMap::new(),
            requests: None,
            visible: vec![],
            single: false,
            offset: 0.,
            width: 680.,
            first: Some(i),
            active: i,
            dirty: HashSet::new(),
            stroke: None,
            erase: false,
            brush: 40,
            notice: String::new(),
            exit: None,
            failed: HashSet::new(),
        }
    }
    pub fn clean(&self) -> bool {
        self.dirty.is_empty()
    }
    fn fetch(&mut self, ui: &mut Ui<'_>) {
        if let Some((i, rx)) = &self.requests {
            match rx.try_recv() {
                Ok(Ok(img)) => {
                    self.images.insert(*i, img);
                    self.requests = None
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ui.request_repaint_after(Duration::from_millis(12));
                    return;
                }
                _ => {
                    self.failed.insert(*i);
                    self.requests = None
                }
            }
        }
        self.images
            .retain(|i, _| self.visible.iter().any(|(j, _)| j == i));
        if let Some(&(i, _)) = self
            .visible
            .iter()
            .find(|(j, _)| !self.images.contains_key(j) && !self.failed.contains(j))
        {
            let (tx, rx) = channel();
            self.requests = Some((i, rx));
            let local = self.local.get(i).map(|f| f.path.clone());
            let root = self.project.clone();
            let mut page = self.pages[i].clone();
            page.mask.clear();
            std::thread::spawn(move || {
                let result = if let Some(path) = local {
                    paint::loose(&path, &page, 1440)
                } else {
                    let dir = root.unwrap();
                    let scale = 1f64
                        .min(1440. / page.width as f64)
                        .min(2160. / page.height as f64);
                    page.width = (page.width as f64 * scale).round().max(1.) as u32;
                    page.height = (page.height as f64 * scale).round().max(1.) as u32;
                    if scale < 1. {
                        for b in &mut page.bubbles {
                            let st = b.style.get_or_insert_with(default_style);
                            st.size = (st.size as f64 * scale).round().max(6.) as u16;
                        }
                        for line in &mut page.ink {
                            line.size = (line.size * scale).max(0.5)
                        }
                    }
                    Source::from_book(manga_core::Book {
                        title: "阅读".into(),
                        pages: vec![page],
                    })
                    .and_then(|src| paint::render(&src.with_assets(&dir), 0, i, &dir))
                };
                let _ = tx.send(result);
            });
            ui.request_repaint_after(Duration::from_millis(12))
        }
    }
    fn save(&mut self, dest: Option<&Path>) -> Result<(), String> {
        let mut targets: Vec<_> = self
            .dirty
            .iter()
            .copied()
            .filter(|i| dest.is_some() || self.active == *i)
            .collect();
        targets.sort_unstable();
        let count = targets.len();
        for i in targets {
            let f = &mut self.local[i];
            let saved = paint::save_local(&f.path, &self.pages[i], &f.version, dest)?;
            if dest.is_none() {
                f.version = saved;
                self.images.remove(&i);
                self.pages[i].mask.clear();
            }
            self.dirty.remove(&i);
        }
        self.notice = format!("已保存 {count} 张");
        Ok(())
    }
    pub fn ui(&mut self, ui: &mut Ui<'_>) {
        let (width, h) = ui.window_size();
        let w = width - 240.;
        let loose = !self.local.is_empty();
        let mut j = self.active;
        let mut jump = self.first.is_some();
        if ui.key_pressed(Key::Down) || ui.key_pressed(Key::PageDown) {
            self.first = Some((j + 1).min(self.pages.len() - 1))
        }
        if ui.key_pressed(Key::Up) || ui.key_pressed(Key::PageUp) {
            self.first = Some(j.saturating_sub(1))
        }
        if ui.pointer().is_some_and(|(x, _)| x < w) {
            if ui.input().command && ui.input().scroll != 0. {
                self.width = (self.width + ui.input().scroll.signum() * 50.).clamp(300., w);
                self.first = Some(j)
            } else {
                self.offset -= ui.input().scroll
            }
        }
        jump |= self.first.is_some();
        let single_page = self.first.unwrap_or(j);
        let page = &self.pages[single_page];
        let width = if self.single {
            self.width
                .min(w - 24.)
                .min((h - 24.) * page.width as f32 / page.height as f32)
        } else {
            self.width.min(w - 24.)
        };
        let mut total = 0.;
        self.visible.clear();
        for (i, p) in self.pages.iter().enumerate() {
            if self.single && i != single_page {
                continue;
            }
            let height = width * p.height as f32 / p.width as f32;
            if self.single {
                total = (h - height) * 0.5;
                j = i;
            }
            if self.first == Some(i) {
                self.offset = total
            }
            self.visible
                .push((i, Box2((w - width) * 0.5, total, width, height)));
            total += height + 5.;
        }
        self.first = None;
        self.offset = self.offset.clamp(0., (total - h).max(0.));
        for (_, r) in &mut self.visible {
            r.1 -= self.offset
        }
        self.visible.retain(|(_, r)| r.1 < h && r.1 + r.3 > 0.);
        if let Some(&(i, _)) = self.visible.iter().find(|(_, r)| r.has(w / 2., h * 0.4)) {
            j = i
        }
        self.fetch(ui);
        ui.row().fill().gap(0).children(|ui| {
            let hit = ui
                .custom_area(77, Sizing::FILL, Sizing::FILL)
                .opaque()
                .response();
            if let Some((x, y)) = ui.pointer()
                && let Some(&(i, r)) = self.visible.iter().find(|(_, r)| r.has(x, y))
            {
                if loose && hit.pressed() && self.images.contains_key(&i) {
                    if self.stroke != Some(i) {
                        self.pages[i].mask.push(Stroke {
                            points: vec![],
                            size: self.brush as f64,
                            erase: self.erase,
                            color: None,
                        });
                        self.stroke = Some(i);
                    }
                    let pts = &mut self.pages[i].mask.last_mut().unwrap().points;
                    let point = [((x - r.0) / r.2) as f64, ((y - r.1) / r.3) as f64];
                    if pts.last() != Some(&point) {
                        pts.push(point)
                    }
                    self.dirty.insert(i);
                    j = i;
                } else if hit.clicked() {
                    j = i;
                    if !loose {
                        self.exit = Some(i)
                    }
                }
            }
            if !hit.pressed() {
                self.stroke = None
            }
            if jump
                || !loose
                || ui.input().scroll != 0.
                || self.stroke.is_some()
                || hit.clicked()
                || self.visible.iter().all(|(i, _)| *i != self.active)
            {
                self.active = j
            }
            let i = self.active;
            ui.scroll().w(240).h_fill().gap(12).p(14).children(|ui| {
                if ui
                    .button(if loose {
                        "返回书架"
                    } else {
                        "返回当前页编辑"
                    })
                    .w_fill()
                    .disabled(!self.clean())
                    .clicked()
                {
                    self.exit = Some(i)
                }
                if ui.segmented(&mut self.single).w_fill().children(|g| {
                    g.item(false, "连续阅读");
                    g.item(true, "单页");
                }) {
                    self.first = Some(i)
                }
                ui.row().items_center().w_fill().children(|ui| {
                    if mini(ui, "上一页", Icon::ChevronLeft, i == 0) {
                        self.first = Some(i - 1)
                    }
                    ui.text(format!("{:02} / {}", i + 1, self.pages.len()))
                        .w_fill()
                        .font_semibold();
                    if mini(ui, "下一页", Icon::ChevronRight, i + 1 >= self.pages.len()) {
                        self.first = Some(i + 1)
                    }
                });
                ui.text(&self.pages[i].title);
                if ui.slider(&mut self.width, 300.0..=w).w_fill().changed() {
                    self.first = Some(i)
                }
                if loose {
                    ui.text(format!("笔径  {} px", self.brush));
                    ui.slider(&mut self.brush, 2..=300).w_fill();
                    let mut grid = self.pages[i].grid.unwrap_or(14);
                    ui.text(format!("格宽  {grid} px"));
                    ui.slider(&mut grid, 2..=150).w_fill();
                    if grid != self.pages[i].grid.unwrap_or(14) {
                        self.pages[i].grid = Some(grid);
                        if !self.pages[i].mask.is_empty() {
                            self.dirty.insert(i);
                        }
                    }
                    if ui
                        .button(if self.erase {
                            "切换画笔"
                        } else {
                            "切换橡皮"
                        })
                        .clicked()
                    {
                        self.erase = !self.erase
                    }
                    if (ui.button("撤销").clicked()
                        || ui.shortcut_pressed(Shortcut::command('z'))
                        || ui.key_pressed(Key::Undo))
                        && self.pages[i].mask.pop().is_some()
                    {
                        if self.pages[i].mask.is_empty() {
                            self.dirty.remove(&i);
                        } else {
                            self.dirty.insert(i);
                        }
                    }
                    if (ui
                        .button("保存当前图片")
                        .primary()
                        .disabled(!self.dirty.contains(&i))
                        .clicked()
                        || ui.shortcut_pressed(Shortcut::command('s')))
                        && let Err(e) = self.save(None)
                    {
                        self.notice = e
                    }
                    if ui
                        .button(format!("保存全部修改…  {}", self.dirty.len()))
                        .disabled(self.clean())
                        .clicked()
                        || ui.shortcut_pressed(Shortcut::command('s').shift())
                    {
                        ui.show_file_dialog("all", cpui::FileDialog::open_folder())
                    }
                    if let Some(path) = ui.file_dialog_result("all").and_then(|s| s.first())
                        && let Err(e) = self.save(Some(path))
                    {
                        self.notice = e
                    }
                    if !self.clean() && ui.button("放弃未保存修改并返回").clicked() {
                        self.dirty.clear();
                        self.exit = Some(i)
                    }
                    ui.text(&self.notice);
                }
            });
        });
    }
    pub fn paint(&self, f: &mut Frame<'_>, r: Rect) {
        f.within(r, |f| {
            f.rect(r, Color::hex(0x25282c));
            for (i, b) in &self.visible {
                if let Some(base) = self.images.get(i) {
                    let mut scratch;
                    let img = if !self.local.is_empty() && !self.pages[*i].mask.is_empty() {
                        scratch = base.clone();
                        paint::mosaic(&mut scratch, &self.pages[*i]);
                        &scratch
                    } else {
                        base
                    };
                    f.pixels_scaled(rect(*b), img.width(), img.height(), img.data(), r)
                } else {
                    f.text(
                        Font::ui(14.),
                        (b.0 + 16., b.1.max(0.) + 33.),
                        if self.failed.contains(i) {
                            "图片缺失或读取失败"
                        } else {
                            "载入中…"
                        },
                        Color::hex(0xeeeeee),
                        r,
                    );
                }
            }
        })
    }
}

#[cfg(test)]
impl App for Reader {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        Reader::ui(self, ui)
    }
    fn paint(&mut self, _tag: u32, f: &mut Frame<'_>, r: Rect) {
        Reader::paint(self, f, r)
    }
}
#[cfg(test)]
pub fn test_local(dir: &std::path::Path, file: &std::path::Path) {
    let local = dir.join("photos");
    let dest = dir.join("copies");
    std::fs::create_dir(&local).unwrap();
    std::fs::create_dir(&dest).unwrap();
    let name = local.join("1.png");
    std::fs::copy(file, &name).unwrap();
    let mut r = Reader::folder(&local).unwrap();
    let mark = Stroke {
        points: vec![[0.5, 0.5]],
        size: 96.,
        erase: false,
        color: None,
    };
    r.pages[0].mask.push(mark.clone());
    r.dirty.insert(0);
    r.save(Some(&dest)).unwrap();
    assert_eq!(std::fs::read(file).unwrap(), std::fs::read(&name).unwrap());
    assert!(dest.join("1.png").is_file());
    r.dirty.insert(0);
    r.save(None).unwrap();
    assert_ne!(std::fs::read(file).unwrap(), std::fs::read(&name).unwrap());
    assert!(local.join(".atelier-backups/1.png").exists());
    let version = photo::version(file).unwrap();
    assert!(paint::save_local(file, &r.pages[0], &version, None).is_err());
}
