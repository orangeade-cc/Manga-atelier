use super::*;
use atelier_native_lab::media;
use manga_core::Take;
use std::{collections::HashMap, fs};
const EXT: &[&str] = &["png", "webp", "jpeg", "jpg", "svg"];
#[derive(Clone)]
struct Item {
    file: PathBuf,
    label: String,
    page: Option<usize>,
    take: Option<Take>,
}
#[derive(Default)]
pub struct Gallery {
    pub open: bool,
    personal: bool,
    expanded: bool,
    filter: String,
    first: usize,
    selected: Option<Item>,
    files: Vec<PathBuf>,
    thumbs: HashMap<String, cpui::Bitmap>,
    pending: Option<std::sync::mpsc::Receiver<(String, Option<atelier_native_lab::RgbaImage>)>>,
    failed: std::collections::HashSet<String>,
    message: String,
}
fn personal_dir() -> Result<PathBuf, String> {
    let root = media::local_root()?.join("Materials");
    fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    Ok(root)
}
fn copy_in(file: &Path, root: &Path, crop: Option<[f64; 4]>) -> Result<(), String> {
    let (bytes, _) = media::crop_data(file, crop)?;
    if !EXT.contains(&manga_core::photo::ext(file).as_str()) {
        return Err("文件格式不支持".into());
    }
    let stem = file.file_stem().ok_or("文件名无效")?.to_string_lossy();
    let ext = if media::is_svg(file) || crop.is_some() {
        "png".into()
    } else {
        manga_core::photo::ext(file)
    };
    use std::io::Write;
    for i in 0..10000 {
        let dest = root.join(if i == 0 {
            format!("{stem}.{ext}")
        } else {
            format!("{stem} ({i}).{ext}")
        });
        match fs::File::create_new(dest) {
            Ok(mut f) => return f.write_all(&bytes).map_err(|e| e.to_string()),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("同名文件过多".into())
}
impl Gallery {
    fn refresh(&mut self) {
        self.files.clear();
        self.first = 0;
        self.selected = None;
        if let Ok(path) = personal_dir()
            && let Ok(entries) = fs::read_dir(path)
        {
            self.files = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.is_file()
                        && !p.is_symlink()
                        && EXT.contains(&manga_core::photo::ext(p).as_str())
                })
                .collect();
            self.files.sort();
        }
    }
    pub fn personal(&mut self) {
        self.personal = true;
        self.open = true;
        self.refresh()
    }
    pub fn project(&mut self) {
        self.personal = false;
        self.open = true;
        self.first = 0;
        self.selected = None;
        self.filter.clear();
        self.message.clear()
    }
    fn items(&self, ed: Option<&Editor>) -> Vec<Item> {
        let mut list = vec![];
        if self.personal {
            for file in &self.files {
                let label = file
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string();
                if label.contains(&self.filter) {
                    list.push(Item {
                        label,
                        file: file.clone(),
                        page: None,
                        take: None,
                    })
                }
            }
        } else if let Some(ed) = ed {
            for (i, p) in ed.source.book.pages.iter().enumerate() {
                if !self.filter.is_empty()
                    && !p.title.contains(&self.filter)
                    && self.filter.parse::<usize>().ok() != Some(i + 1)
                {
                    continue;
                }
                for (k, f) in (if p.whole {
                    p.full.as_slice()
                } else {
                    p.panels.as_slice()
                })
                .iter()
                .enumerate()
                {
                    let Some(image) = &f.image else { continue };
                    let chosen = Take {
                        image: image.clone(),
                        crop: f.crop,
                        framing: f.framing,
                        generation: f.generation.clone(),
                    };
                    for (j, t) in std::iter::once(&chosen)
                        .chain(
                            f.candidates
                                .iter()
                                .take(if self.expanded { usize::MAX } else { 0 }),
                        )
                        .enumerate()
                    {
                        let label = format!(
                            "P{:02}  ·  格 {}  ·  {}",
                            i + 1,
                            k + 1,
                            if j == 0 {
                                "采用".into()
                            } else {
                                format!("候选 {j}")
                            }
                        );
                        list.push(Item {
                            file: ed.root.join("assets").join(&t.image),
                            page: Some(i),
                            label,
                            take: Some(t.clone()),
                        });
                    }
                }
            }
        }
        list
    }
    #[cfg(test)]
    pub fn loaded(&self) -> bool {
        self.pending.is_none() && !self.thumbs.is_empty()
    }
    fn thumb(&mut self, item: &Item) -> Option<cpui::Bitmap> {
        let crop = item.take.as_ref().and_then(|t| t.crop);
        let key = format!("{}{:?}", item.file.display(), crop);
        if let Some(img) = self.thumbs.get(&key) {
            return Some(img.clone());
        }
        if self.pending.is_none() && !self.failed.contains(&key) {
            let path = item.file.clone();
            let (tx, rx) = std::sync::mpsc::channel();
            self.pending = Some(rx);
            std::thread::spawn(move || {
                let _ = tx.send((key, media::thumbnail(&path, crop)));
            });
        }
        None
    }
    fn use_item(ed: &mut Editor, item: &Item, action: usize) -> Result<(), String> {
        if action == 3 {
            if let Some(i) = item.page {
                ed.navigate(Action::Goto(i))
            }
            return Ok(());
        }
        let (bytes, size) = media::crop_data(&item.file, item.take.as_ref().and_then(|t| t.crop))?;
        match action {
            0 => {
                if let Some(take) = &item.take {
                    ed.use_take(take.clone())
                } else {
                    ed.import_bytes(&bytes)?
                }
            }
            1 => {
                ed.mask_mode = false;
                ed.sticker_bytes(&bytes, size)?
            }
            _ => {
                let name = manga_core::import_image(&ed.root, &bytes).map_err(|e| e.to_string())?;
                ed.frame_edit(|f| {
                    f.no_reference = false;
                    f.reference = Some(name)
                })
            }
        }
        Ok(())
    }
    pub fn ui(&mut self, ui: &mut Ui<'_>, mut ed: Option<&mut Editor>) -> bool {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok((key, img)) => {
                    if let Some(v) = img.and_then(|raw| {
                        cpui::Bitmap::from_rgba(raw.width(), raw.height(), raw.into_raw())
                    }) {
                        self.thumbs.insert(key, v);
                    } else {
                        self.failed.insert(key);
                    }
                    self.pending = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(_) => self.pending = None,
            }
        }
        let mut sticker = false;
        if ui.key_pressed(Key::Escape) {
            self.open = false
        }
        let (width, height) = ui.window_size();
        let cols = ((width - 344.) / 185.).floor().clamp(3., 8.) as usize;
        let cell = ((width - 350.) / cols as f32 - 12.).min(270.);
        let ph = (cell * 0.8).min(188.);
        let count = cols * ((height - 124.) / (ph + 50.)).floor().clamp(2., 6.) as usize;
        let dark = ui.theme().is_dark();
        ui.row().fill().gap(0).children(|ui| {
            ui.scroll().w_fill().h_fill().p(24).gap(14).children(|ui| {
                ui.row().w_fill().gap(8).items_center().children(|ui| {
                    if ui.button("‹  返回").clicked() {
                        self.open = false
                    }
                    if ed.is_some() && ui.button("工程素材").clicked() {
                        self.project()
                    }
                    if ui.button("个人素材").clicked() {
                        self.personal()
                    }
                    let before = self.filter.clone();
                    ui.text_input(&mut self.filter)
                        .placeholder(if self.personal {
                            "文件名"
                        } else {
                            "页码或页面标题"
                        })
                        .w(175);
                    if self.filter != before {
                        self.first = 0
                    }
                    if !self.personal
                        && ui
                            .button(if self.expanded {
                                "仅采用稿"
                            } else {
                                "展开候选"
                            })
                            .clicked()
                    {
                        self.expanded = !self.expanded;
                        self.first = 0
                    }
                    if self.personal && ui.button("＋ 导入").primary().clicked() {
                        ui.show_file_dialog(
                            "collect",
                            cpui::FileDialog::open_files().filter("图片", EXT),
                        )
                    }
                });
                if let Some(files) = ui.file_dialog_result("collect") {
                    self.message.clear();
                    for path in files {
                        if let Err(e) = personal_dir().and_then(|root| copy_in(path, &root, None)) {
                            self.message = e;
                            break;
                        }
                    }
                    self.refresh()
                }
                let list = self.items(ed.as_deref());
                self.first = self.first.min(list.len().saturating_sub(1) / count * count);
                ui.row().gap(10).items_center().children(|ui| {
                    ui.heading(if self.personal {
                        "个人素材"
                    } else {
                        "工程素材"
                    });
                    ui.text(format!("{} 张", list.len())).muted();
                    if ui
                        .button("上一组")
                        .small()
                        .disabled(self.first == 0)
                        .clicked()
                    {
                        self.first = self.first.saturating_sub(count)
                    }
                    if ui
                        .button("下一组")
                        .small()
                        .disabled(self.first + count >= list.len())
                        .clicked()
                    {
                        self.first += count
                    }
                });
                if self.thumbs.len() > (count * 2).min(80) {
                    self.thumbs.clear()
                }
                if !self.selected.as_ref().is_some_and(|sel| {
                    list.iter()
                        .skip(self.first)
                        .take(count)
                        .any(|v| v.file == sel.file && v.label == sel.label)
                }) {
                    self.selected = list.get(self.first).cloned()
                }
                for group in list[self.first..(self.first + count).min(list.len())].chunks(cols) {
                    ui.row().gap(12).children(|ui| {
                        for item in group {
                            let on = self
                                .selected
                                .as_ref()
                                .is_some_and(|v| v.label == item.label && v.file == item.file);
                            let bg = if on {
                                0x216bdc
                            } else if dark {
                                0x34383f
                            } else {
                                0xe9edf2
                            };
                            ui.column().w(cell).gap(5).items_center().children(|ui| {
                                ui.column()
                                    .w(cell)
                                    .h(ph)
                                    .items_center()
                                    .rounded_md()
                                    .bg(Color::hex(bg))
                                    .p(2)
                                    .children(|ui| {
                                        ui.row()
                                            .fill()
                                            .items_center()
                                            .bg(Color::hex(if dark { 0x22252a } else { 0xf1f3f6 }))
                                            .children(|ui| {
                                                if let Some(img) = self.thumb(item) {
                                                    let (w, h) = img.size();
                                                    let scale = ((cell - 6.) / w as f32)
                                                        .min((ph - 6.) / h as f32);
                                                    let pad = ((cell - 4. - w as f32 * scale)
                                                        * 0.5)
                                                        .max(0.);
                                                    ui.column().w(pad).children(|_| {});
                                                    if ui
                                                        .image(&img)
                                                        .size(w as f32 * scale, h as f32 * scale)
                                                        .response()
                                                        .clicked()
                                                    {
                                                        self.selected = Some(item.clone())
                                                    }
                                                }
                                            });
                                    });
                                let b = ui.button(&item.label).small().w_fill();
                                if (if on { b.primary() } else { b }).clicked() {
                                    self.selected = Some(item.clone())
                                }
                            });
                        }
                    });
                }
            });
            ui.scroll()
                .w(288)
                .h_fill()
                .p(18)
                .gap(12)
                .bg(Color::hex(if dark { 0x1d2127 } else { 0xf1f3f7 }))
                .children(|ui| {
                    if let Some(win) = ed.as_deref() {
                        ui.heading(format!(
                            "目标  P{:02} · 格 {}",
                            win.view.index + 1,
                            win.view.active + 1
                        ));
                    }
                    if let Some(item) = self.selected.clone() {
                        if let Some(img) = self.thumb(&item) {
                            let (w, h) = img.size();
                            let scale = (244. / w as f32).min(286. / h as f32);
                            ui.image(&img).size(w as f32 * scale, h as f32 * scale);
                        }
                        ui.text(&item.label);
                        if let Some(g) = item.take.as_ref().and_then(|v| v.generation.as_ref()) {
                            ui.text(format!("{} × {}  ·  Seed {}", g.width, g.height, g.seed))
                                .muted();
                        }
                        if let Some(i) = item.page
                            && let Some(win) = ed.as_ref()
                            && let Some(p) = win.source.book.pages.get(i)
                        {
                            ui.text(&p.title).muted();
                        }
                        if let Some(ed) = ed.as_mut() {
                            for (i, title) in ["用作底图", "添加贴图", "用作精准参考", "前往来源页"]
                                .iter()
                                .enumerate()
                            {
                                if i == 3 && item.page.is_none() {
                                    continue;
                                }
                                if ui
                                    .button(*title)
                                    .w_fill()
                                    .disabled((i == 0 || i == 2) && ed.panel().is_none())
                                    .clicked()
                                {
                                    match Self::use_item(ed, &item, i) {
                                        Ok(()) => {
                                            self.open = false;
                                            sticker = i == 1
                                        }
                                        Err(e) => self.message = e,
                                    }
                                }
                            }
                        }
                        if !self.personal && ui.button("复制到个人素材").w_fill().clicked() {
                            self.message = match personal_dir().and_then(|root| {
                                copy_in(&item.file, &root, item.take.as_ref().and_then(|t| t.crop))
                            }) {
                                Ok(()) => "已复制".into(),
                                Err(e) => e,
                            }
                        }
                        if ui.button("打开所在位置").w_fill().clicked() {
                            let _ = std::process::Command::new("explorer.exe")
                                .arg("/select,")
                                .arg(&item.file)
                                .spawn();
                        }
                    }
                    ui.text(&self.message).muted();
                });
        });
        if self.pending.is_some() {
            ui.request_repaint_after(Duration::from_millis(12))
        }
        sticker
    }
}

#[cfg(test)]
pub fn verify(root: &Path, ed: &Editor) {
    let mut gallery = Gallery::default();
    let chosen = gallery.items(Some(ed));
    gallery.expanded = true;
    assert!(gallery.items(Some(ed)).len() >= chosen.len());
    let item = chosen
        .iter()
        .find(|i| i.take.as_ref().unwrap().crop.is_some())
        .unwrap();
    let target = super::shelf::create(root, "素材测试", None).unwrap();
    let mut target = Editor::open(&target).unwrap();
    let data = media::crop_data(&item.file, item.take.as_ref().unwrap().crop).unwrap();
    let image = target
        .root
        .join("assets")
        .join(manga_core::import_image(&target.root, &data.0).unwrap());
    assert_eq!(media::dimensions(&image).unwrap(), data.1);
    Gallery::use_item(&mut target, item, 1).unwrap();
    assert_eq!(
        target.page().bubbles[0].ratio,
        Some(data.1.0 as f64 / data.1.1 as f64)
    );
    Gallery::use_item(&mut target, item, 2).unwrap();
    assert_eq!(
        target.panel().unwrap().reference,
        target.page().bubbles[0].sticker
    );
    let out = root.join("personal");
    fs::create_dir(&out).unwrap();
    copy_in(&item.file, &out, item.take.as_ref().unwrap().crop).unwrap();
    assert_eq!(
        media::dimensions(&out.read_dir().unwrap().next().unwrap().unwrap().path()).unwrap(),
        data.1
    );
    let badge = root.join("badge.svg");
    fs::write(&badge,r#"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="40"><circle cx="20" cy="20" r="12" fill="red"/></svg>"#).unwrap();
    target.sticker(&badge).unwrap();
    assert_eq!(target.page().bubbles.last().unwrap().ratio, Some(2.));
    assert!(target.save());
}
