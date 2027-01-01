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
pub(super) fn folder_cover(dir: &Path) -> Option<cpui::Bitmap> {
    let mut files = vec![];
    scan(dir, &mut files);
    files.sort();
    let img = files
        .iter()
        .find_map(|p| atelier_native_lab::media::thumbnail(p, None))?;
    cpui::Bitmap::from_rgba(img.width(), img.height(), img.into_raw())
}
pub struct Reader {
    mask_edit: bool,
    pure: bool,
    viewport: f32,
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
            mask_edit: false,
            pure: false,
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
            viewport: 0.,
            stroke: None,
            erase: false,
            brush: 40,
            notice: String::new(),
            exit: None,
            failed: HashSet::new(),
        }
    }
    pub(super) fn sync_masks(&mut self, ed: &mut Editor) {
        if self.project.is_none() || self.stroke.is_some() {
            return;
        }
        for &i in &self.dirty {
            let page = &self.pages[i];
            let original = ed.source.page(i);
            if page.id == original.id && (page.mask != original.mask || page.grid != original.grid)
            {
                ed.navigate(Action::Goto(i));
                ed.change(|p| {
                    p.mask.clone_from(&page.mask);
                    p.grid = page.grid;
                });
            }
        }
        self.dirty.clear();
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
        self.viewport = h;
        if ui.key_pressed(Key::Tab) || self.pure && ui.key_pressed(Key::Escape) {
            self.pure = !self.pure;
            self.first = Some(self.active);
        }
        let w = if self.pure { width } else { width - 240. };
        let mut anchor = None;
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
                if let Some((_, py)) = ui.pointer()
                    && let Some((i, b)) = self
                        .visible
                        .iter()
                        .find(|(_, b)| py >= b.1 && py < b.1 + b.3)
                {
                    anchor = Some((*i, (py - b.1) / b.3, py));
                }
                self.width = (self.width - ui.input().scroll.signum() * 50.).clamp(180., w - 24.);
                if anchor.is_none() {
                    self.first = Some(j)
                }
            } else {
                if self.single && ui.input().scroll != 0. {
                    self.first = Some(if ui.input().scroll > 0. {
                        (j + 1).min(self.pages.len() - 1)
                    } else {
                        j.saturating_sub(1)
                    })
                } else {
                    self.offset += ui.input().scroll;
                }
            }
        }
        jump |= self.first.is_some();
        let single_page = self.first.unwrap_or(j);

        let width = self.width.min(w - 24.);
        let mut total = 0.;
        self.visible.clear();
        for (i, p) in self.pages.iter().enumerate() {
            if self.single && i != single_page {
                continue;
            }
            let height = width * p.height as f32 / p.width as f32;
            if self.single {
                total = ((h - height) * 0.5).max(0.);
                j = i;
            }
            if self.first == Some(i) {
                self.offset = total.max(0.);
            }
            if let Some((k, fraction, y)) = anchor
                && i == k
            {
                self.offset = total + fraction * height - y;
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
                if !self.pure && self.mask_edit && hit.pressed() && self.images.contains_key(&i) {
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
                    if !loose && !self.mask_edit && !self.pure {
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
            if self.pure {
                return;
            }
            let surface = ui.theme().surface;
            ui.scroll()
                .w(240)
                .h_fill()
                .gap(10)
                .p(14)
                .bg(surface)
                .children(|ui| {
                    ui.row().w_fill().items_center().children(|ui| {
                        ui.heading("看图器").w_fill();
                        ui.text(format!(
                            "{} × {}",
                            self.pages[i].width, self.pages[i].height
                        ))
                        .muted()
                        .text_size(12);
                    });
                    let nav = ui
                        .custom_area(78, Sizing::FILL, if self.mask_edit { 112 } else { 204 })
                        .opaque()
                        .response();
                    if nav.pressed()
                        && let Some((_, py)) = ui.pointer()
                        && let Some((_, b)) = self.visible.iter().find(|(k, _)| *k == i)
                    {
                        let r = nav.rect();
                        let ph = r.h.min(r.w * b.3 / b.2);
                        let t = ((py - r.y - (r.h - ph) * 0.5) / ph).clamp(0., 1.);
                        self.offset = (self.offset + b.1 + t * b.3 - h / 2.).max(0.);
                        ui.request_repaint();
                    }
                    ui.text(self.pages[i].title.chars().take(18).collect::<String>())
                        .font_semibold();
                    if ui
                        .button(if loose {
                            "返回书架"
                        } else {
                            "编辑当前页"
                        })
                        .icon(if loose { Icon::Home } else { Icon::Type })
                        .primary()
                        .w_fill()
                        .disabled(loose && !self.clean())
                        .clicked()
                    {
                        self.exit = Some(i)
                    }
                    ui.segmented(&mut self.mask_edit).w_fill().children(|g| {
                        g.item(false, "浏览").icon(Icon::Eye);
                        g.item(true, "打码").icon(Icon::Brush);
                    });
                    if ui.button("纯净阅读    Tab").ghost().w_fill().clicked() {
                        self.pure = true;
                        self.first = Some(i);
                    }
                    ui.separator();
                    ui.text("视图").font_semibold();
                    if ui.segmented(&mut self.single).w_fill().children(|g| {
                        g.item(false, "连续阅读");
                        g.item(true, "单页");
                    }) {
                        if self.single {
                            self.width = ((h - 24.) * self.pages[i].width as f32
                                / self.pages[i].height as f32)
                                .clamp(180., w - 24.);
                        }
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
                    ui.row().items_center().w_fill().children(|ui| {
                        ui.text("缩放").w_fill();
                        ui.text(format!("{:.0}%", 100. * width / self.pages[i].width as f32))
                            .muted();
                        if mini(ui, "适宽", Icon::ZoomIn, false) {
                            self.width = w - 24.;
                            self.first = Some(i);
                        }
                    });
                    if ui
                        .slider(&mut self.width, 180.0..=w - 24.)
                        .w_fill()
                        .changed()
                    {
                        self.first = Some(i)
                    }
                    if self.mask_edit {
                        ui.separator();
                        ui.text("马赛克").font_semibold();
                        ui.segmented(&mut self.erase).w_fill().children(|g| {
                            g.item(false, "画笔").icon(Icon::Brush);
                            g.item(true, "橡皮").icon(Icon::Eraser);
                        });
                        ui.text(format!("笔径  {} px", self.brush));
                        ui.slider(&mut self.brush, 2..=300).w_fill();
                        let mut grid = self.pages[i].grid.unwrap_or(14);
                        ui.text(format!("格宽  {grid} px"));
                        ui.slider(&mut grid, 2..=150).w_fill();
                        if grid != self.pages[i].grid.unwrap_or(14) {
                            self.pages[i].grid = Some(grid);
                            if !loose || !self.pages[i].mask.is_empty() {
                                self.dirty.insert(i);
                            }
                        }

                        if (ui.button("撤销").clicked()
                            || ui.shortcut_pressed(Shortcut::command('z'))
                            || ui.key_pressed(Key::Undo))
                            && self.pages[i].mask.pop().is_some()
                        {
                            if loose && self.pages[i].mask.is_empty() {
                                self.dirty.remove(&i);
                            } else {
                                self.dirty.insert(i);
                            }
                        }
                    }
                    if loose {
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
    pub fn paint(&self, tag: u32, f: &mut Frame<'_>, r: Rect) {
        if tag == 78 {
            f.rounded(r, 6., Color::hex(0x24262c));
            if let Some(img) = self.images.get(&self.active)
                && let Some((_, b)) = self.visible.iter().find(|(i, _)| *i == self.active)
            {
                let scale = (r.w / b.2).min(r.h / b.3);
                let x = r.x + (r.w - b.2 * scale) * 0.5;
                let y = r.y + (r.h - b.3 * scale) * 0.5;
                let mut copy;
                let page = &self.pages[self.active];
                let img = if page.mask.is_empty() {
                    img
                } else {
                    copy = img.clone();
                    paint::mosaic(&mut copy, page);
                    &copy
                };
                f.pixels_scaled(
                    Rect::new(x, y, b.2 * scale, b.3 * scale),
                    img.width(),
                    img.height(),
                    img.data(),
                    r,
                );
                let top = y + (-b.1).max(0.) * scale;
                let bottom = y + (self.viewport - b.1).min(b.3) * scale;
                let w = b.2 * scale;
                for edge in [
                    Rect::new(x, top, w, 2.),
                    Rect::new(x, bottom - 2., w, 2.),
                    Rect::new(x, top, 2., bottom - top),
                    Rect::new(x + w - 2., top, 2., bottom - top),
                ] {
                    f.rect(edge, Color::hex(0x2994ff));
                }
            }
            return;
        }
        f.within(r, |f| {
            f.rect(r, Color::hex(0x25282c));
            for (i, b) in &self.visible {
                if let Some(base) = self.images.get(i) {
                    let mut scratch;
                    let img = if !self.pages[*i].mask.is_empty() {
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
        Reader::paint(self, _tag, f, r)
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
