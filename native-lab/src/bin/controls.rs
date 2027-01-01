use super::*;
use atelier_native_lab::{Source, paint};
use manga_core::{ReviewState, Stroke};
use std::sync::mpsc::{Receiver, channel};
#[derive(Clone, Copy, PartialEq, Default, Hash)]
pub(super) enum Mode {
    Frames,
    #[default]
    Edit,
    Draw,
    Mask,
    Export,
}
pub(super) struct Tools {
    pub mode: Mode,
    frame_drag: Option<(usize, usize, f32, f32, [f64; 4], bool)>,
    thumbs: std::collections::HashMap<String, cpui::Bitmap>,
    offset: usize,
    pub query: String,
    page_drag: Option<usize>,
    pan: Option<(f32, f32)>,
    pub open: Option<PathBuf>,
    size: u16,
    erase: bool,
    color: usize,
    line: Option<Stroke>,
    pub preview: Option<atelier_native_lab::Preview>,
    last: Option<(usize, u64, Mode)>,
    progress: Option<Receiver<String>>,
    pending: Option<(PathBuf, Vec<usize>)>,
    pub notice: String,
    all: bool,
    pub cursor: Option<(f32, f32)>,
}
const COLORS: [&str; 4] = ["#17191d", "#ffffff", "#d43a36", "#2466d4"];
impl Default for Tools {
    fn default() -> Self {
        Self {
            mode: Mode::Edit,
            frame_drag: None,
            thumbs: Default::default(),
            offset: 0,
            query: String::new(),
            page_drag: None,
            pan: None,
            open: None,
            size: 42,
            erase: false,
            color: 0,
            line: None,
            preview: None,
            last: None,
            progress: None,
            pending: None,
            notice: String::new(),
            all: false,
            cursor: None,
        }
    }
}
impl Tools {
    pub fn tick(&mut self, ui: &mut Ui<'_>) {
        if let Some(rx) = &self.progress {
            let done = loop {
                match rx.try_recv() {
                    Ok(s) => self.notice = s,
                    Err(std::sync::mpsc::TryRecvError::Empty) => break false,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => break true,
                }
            };
            if done {
                self.progress = None
            } else {
                ui.request_repaint_after(Duration::from_millis(100))
            }
        }
    }
    pub fn busy(&self) -> bool {
        self.progress.is_some()
    }
    pub fn overview(&mut self, ui: &mut Ui<'_>, ed: &mut Editor, input: &mut bool) {
        ui.row().gap(4).w_fill().children(|ui| {
            if ui.button("新页").small().clicked() {
                ed.insert(false)
            }
            if ui.button("复制页").small().clicked() {
                ed.insert(true)
            }
            let i = ed.view.index;
            if ui.button("上移").small().clicked() {
                ed.move_page(i, i.saturating_sub(1))
            }
            if ui.button("下移").small().clicked() {
                ed.move_page(i, i + 1)
            }
        });
        if ui
            .button("留版并删除当前页")
            .disabled(ed.source.book.pages.len() < 2)
            .small()
            .clicked()
        {
            ed.remove_page()
        }
        let mut title = ed.page().title.clone();
        *input = ui
            .key(("title", ed.view.index), |ui| {
                ui.text_input(&mut title).w_fill().response()
            })
            .focused();
        if title != ed.page().title {
            ed.change(|p| p.title = title)
        }
        *input |= ui
            .text_input(&mut self.query)
            .placeholder("页码、标题或台词")
            .w_fill()
            .response()
            .focused();
        let query = self.query.trim();
        let mut action = None;
        for (i, p) in ed.source.book.pages.iter().enumerate() {
            if !query.is_empty()
                && query.parse::<usize>().ok() != Some(i + 1)
                && !p.title.contains(query)
                && !p.bubbles.iter().any(|b| b.text.contains(query))
            {
                continue;
            }
            if ui
                .button(format!("{:02}   {}", i + 1, p.title))
                .w_fill()
                .clicked()
            {
                action = Some(Action::Goto(i))
            }
        }
        if let Some(a) = action {
            ed.navigate(a)
        }
    }
    pub fn frame_bounds(&self, ed: &Editor) -> Option<Box2> {
        if self.mode != Mode::Frames || ed.page().whole {
            return None;
        }
        let (b, _) = ed.view.paper()?;
        let [x, y, w, h] = self
            .frame_drag
            .map_or(ed.panel()?.rect, |d| d.4)
            .map(|v| v as f32);
        Some(Box2(b.0 + x * b.2, b.1 + y * b.3, w * b.2, h * b.3))
    }
    fn move_frame(&mut self, ed: &mut Editor, ui: &Ui<'_>, down: bool) -> bool {
        let (Some((x, y)), Some((paper, clip))) = (ui.pointer(), ed.view.paper()) else {
            self.frame_drag = None;
            return false;
        };
        if down && self.frame_drag.is_none() && clip.has(x, y) && !ed.page().whole {
            let corner = self
                .frame_bounds(ed)
                .is_some_and(|r| (r.0 + r.2 - x).hypot(r.1 + r.3 - y) < 10.);
            if !corner {
                if let Some(Action::Panel(k)) = ed.view.action_at(x, y) {
                    ed.view.active = k
                } else {
                    return false;
                }
            }
            if let Some(f) = ed.panel() {
                self.frame_drag = Some((ed.view.index, ed.view.active, x, y, f.rect, corner))
            }
        }
        let Some((i, k, x0, y0, _, corner)) = self.frame_drag else {
            return false;
        };
        if i != ed.view.index || k != ed.view.active {
            self.frame_drag = None;
            return false;
        }
        let mut r = ed.panel().unwrap().rect;
        let dx = ((x - x0) / paper.2) as f64;
        let dy = ((y - y0) / paper.3) as f64;
        if corner {
            r[2] = (r[2] + dx).max(0.02).min(1. - r[0]);
            r[3] = (r[3] + dy).max(0.02).min(1. - r[1]);
        } else {
            r[0] = (r[0] + dx).max(0.).min(1. - r[2]);
            r[1] = (r[1] + dy).max(0.).min(1. - r[3]);
        }
        if down {
            self.frame_drag = Some((i, k, x0, y0, r, corner))
        } else {
            self.frame_drag = None;
            ed.frame_edit(|f| f.rect = r)
        }
        true
    }
    pub fn brush(&self) -> bool {
        matches!(self.mode, Mode::Draw | Mode::Mask)
    }
    pub fn pointer(&mut self, ed: &mut Editor, ui: &Ui<'_>, down: bool) -> bool {
        self.cursor = None;
        if ui.input().middle_down
            && let Some(pt) = ui.pointer()
            && let Some((_, clip)) = ed.view.paper()
            && clip.has(pt.0, pt.1)
        {
            if let Some((x, y)) = self.pan.replace(pt) {
                ed.view.pan.0 += pt.0 - x;
                ed.view.pan.1 += pt.1 - y
            }
            return true;
        } else {
            self.pan = None
        }
        if let Some((x, y)) = ui.pointer() {
            if down
                && self.page_drag.is_none()
                && self.line.is_none()
                && self.frame_drag.is_none()
                && !ed.held()
                && let Some(Action::Goto(i)) = ed.view.action_at(x, y)
            {
                self.page_drag = Some(i)
            }
            if let Some(i) = self.page_drag {
                if !down {
                    self.page_drag = None;
                    if let Some(Action::Goto(j)) = ed.view.action_at(x, y) {
                        if i == j {
                            ed.navigate(Action::Goto(i))
                        } else {
                            ed.move_page(i, j)
                        }
                    }
                }
                return true;
            }
        } else {
            self.page_drag = None
        }
        if self.mode == Mode::Frames {
            return self.move_frame(ed, ui, down);
        }
        if !self.brush() {
            return false;
        }
        if let Some((x, y)) = ui.pointer()
            && let Some((b, clip)) = ed.view.paper()
            && b.has(x, y)
            && clip.has(x, y)
        {
            self.cursor = Some((x, y));
            if ui.input().scroll != 0. && !ui.input().command {
                self.size = self
                    .size
                    .saturating_add_signed(if ui.input().scroll > 0. { 4 } else { -4 })
                    .clamp(2, 300)
            }
            if down {
                let s = self.line.get_or_insert_with(|| Stroke {
                    size: self.size as f64,
                    points: vec![],
                    erase: self.erase,
                    color: (!ed.mask_mode).then(|| COLORS[self.color].into()),
                });
                let pt = [((x - b.0) / b.2) as f64, ((y - b.1) / b.3) as f64];
                if s.points.last() != Some(&pt) {
                    s.points.push(pt);
                    self.last = None
                }
                return true;
            }
        }
        if let Some(s) = self.line.take() {
            ed.stroke(s);
            self.last = None;
            return true;
        }
        down
    }
    pub fn refresh(&mut self, ed: &Editor, cache: &Stream) {
        let i = ed.view.index;
        let key = (i, ed.generation, self.mode);
        if ed.view.overview
            || !self.brush()
            || !cache.ready(i)
            || (self.line.is_none() && (!ed.mask_mode || ed.page().mask.is_empty()))
        {
            self.preview = None;
            self.last = None;
            return;
        }
        if self.last == Some(key) {
            return;
        }
        if let Some(base) = cache.get(i, false) {
            let mut img = base.clone();
            if ed.mask_mode {
                let mut p = ed.page().clone();
                if let Some(line) = &self.line {
                    p.mask.push(line.clone())
                }
                paint::mosaic(&mut img, &p)
            } else if let Some(line) = &self.line {
                let mut p = ed.page().clone();
                p.ink = vec![line.clone()];
                paint::draw_ink(&mut img, &p)
            }
            self.preview = Some(img);
            self.last = Some(key)
        }
    }
    pub fn radius(&self, ed: &Editor) -> f32 {
        ed.view.paper().map_or(1., |(p, _)| {
            self.size as f32 * p.2 / ed.page().width as f32 * 0.5
        })
    }
    fn start(&mut self, ed: &Editor, out: PathBuf, indices: Vec<usize>) {
        let (tx, rx) = channel();
        self.progress = Some(rx);
        let mut book = manga_core::Book {
            title: ed.source.book.title.clone(),
            pages: Vec::new(),
        };
        book.pages = indices.iter().map(|i| ed.source.page(*i).clone()).collect();
        let root = ed.root.clone();
        self.notice = "正在导出…".into();
        std::thread::spawn(move || {
            let run = || -> Result<(), String> {
                let src = Source::from_book(book)?.with_assets(&root);
                for (k, i) in indices.iter().enumerate() {
                    paint::export(&src, k, *i, &root, &out)?;
                    let _ = tx.send(format!("已导出 {} / {} 页", k + 1, indices.len()));
                }
                Ok(())
            };
            let result =
                run().map_or_else(|e| e, |_| format!("已导出 {} 页 · 两套 PNG", indices.len()));
            let _ = tx.send(result);
        });
    }
    fn output(&mut self, ed: &mut Editor, ui: &mut Ui<'_>, studio: &mut Studio) {
        ui.text("原稿  /  打码稿").muted();
        ui.text(paint::filename(ed.view.index, ed.page()));
        for (all, label) in [(false, "导出当前页…"), (true, "导出全书…")] {
            if ui
                .button(label)
                .w_fill()
                .disabled(self.progress.is_some())
                .clicked()
            {
                self.all = all;
                self.pending = None;
                ui.show_file_dialog("out", cpui::FileDialog::open_folder().title("选择输出目录"));
            }
        }
        if let Some(path) = ui.file_dialog_result("out").and_then(|r| r.first()) {
            let ids: Vec<_> = if self.all {
                (0..ed.source.book.pages.len()).collect()
            } else {
                vec![ed.view.index]
            };
            match paint::preflight(&ed.source, &ids, &ed.root) {
                Ok(()) => {
                    self.pending = Some((path.clone(), ids));
                    self.notice.clear()
                }
                Err(e) => self.notice = e,
            }
        }
        if let Some((path, ids)) = &self.pending {
            ui.text(path.display().to_string());
            let mut count = 0;
            for i in ids {
                for sub in ["原稿", "打码稿"] {
                    let dest = path.join(sub).join(paint::filename(*i, ed.source.page(*i)));
                    if dest.exists() {
                        count += 1;
                        if count <= 2 {
                            ui.text(dest.display().to_string()).muted();
                        }
                    }
                }
            }
            if ui
                .button(if count == 0 {
                    "开始导出".to_owned()
                } else {
                    format!("替换 {count} 个同名文件并导出")
                })
                .primary()
                .clicked()
            {
                let (out, ids) = self.pending.take().unwrap();
                self.start(ed, out, ids)
            } else if ui.button("取消").clicked() {
                self.pending = None
            }
        }
        if ui
            .button(if studio.prefs.notes {
                "✓ 归档保留生成记录"
            } else {
                "归档保留生成记录"
            })
            .small()
            .clicked()
        {
            studio.prefs.notes = !studio.prefs.notes;
            studio.save_settings()
        }
        if ui
            .button("精简归档…")
            .disabled(self.busy())
            .w_fill()
            .clicked()
        {
            ui.show_file_dialog("archive", cpui::FileDialog::open_folder())
        }
        if let Some(dir) = ui.file_dialog_result("archive").and_then(|v| v.first())
            && ed.save()
        {
            let out = dir.join(format!("Archive-r{}", ed.revision));
            self.notice = match manga_core::archive(&ed.root, &out, ed.revision, studio.prefs.notes)
            {
                Ok(_) => format!("已归档到 {}", out.display()),
                Err(e) => e.to_string(),
            }
        }
        if ui.button("保存手动版本").w_fill().clicked() && ed.checkpoint() {
            self.notice = format!("已保留 r{}", ed.revision)
        }
    }
    pub fn tabs(
        &mut self,
        ui: &mut Ui<'_>,
        ed: &mut Editor,
        input: &mut bool,
        epoch: u64,
        studio: &mut Studio,
    ) -> bool {
        ui.row().w_fill().gap(4).children(|ui| {
            for (m, title) in [
                (Mode::Frames, "分镜"),
                (Mode::Edit, "嵌字"),
                (Mode::Draw, "手绘"),
                (Mode::Mask, "打码"),
                (Mode::Export, "导出"),
            ] {
                let btn = ui.button(title).small().w_fill();
                if (if self.mode == m { btn.primary() } else { btn }).clicked() {
                    ed.end_drag();
                    self.mode = m;
                    ed.mask_mode = m == Mode::Mask;
                    if m != Mode::Edit {
                        ed.selected = None
                    }
                    self.pending = None;
                }
            }
        });
        if !self.notice.is_empty() {
            ui.text(&self.notice).muted();
        }
        *input = false;
        match self.mode {
            Mode::Edit => return false,
            Mode::Frames => frames(ui, ed, input, epoch, self, studio),
            Mode::Export => self.output(ed, ui, studio),
            Mode::Draw | Mode::Mask => {
                ui.row().gap(6).w_fill().children(|ui| {
                    for (label, on) in [("画笔", false), ("橡皮", true)] {
                        let b = ui.button(label).w_fill();
                        if (if self.erase == on { b.primary() } else { b }).clicked() {
                            self.erase = on
                        }
                    }
                });
                ui.text(format!("笔径    {} px", self.size));
                ui.slider(&mut self.size, 2..=300).w_fill();
                if ed.mask_mode {
                    let mut grid = ed.page().grid.unwrap_or(14);
                    ui.text(format!("格宽    {grid} px"));
                    ui.slider(&mut grid, 2..=256).w_fill();
                    if grid != ed.page().grid.unwrap_or(14) {
                        ed.change(|p| p.grid = Some(grid))
                    }
                    ui.text(match paint::status(ed.page()) {
                        Some(ReviewState::Passed) => "已通过",
                        Some(ReviewState::Rework) => "待返修",
                        None => "未检查",
                    })
                    .muted();
                    if ui.button("通过，下一张").primary().w_fill().clicked() {
                        ed.review(ReviewState::Passed)
                    }
                    if ui.button("标记返修").w_fill().clicked() {
                        ed.review(ReviewState::Rework)
                    }
                } else {
                    ui.row().w_fill().gap(5).children(|ui| {
                        for (i, label) in ["黑", "白", "红", "蓝"].iter().enumerate() {
                            let b = ui.button(*label).w_fill();
                            if (if i == self.color { b.primary() } else { b }).clicked() {
                                self.color = i
                            }
                        }
                    });
                }
            }
        }
        true
    }
}
fn frames(
    ui: &mut Ui<'_>,
    ed: &mut Editor,
    input: &mut bool,
    epoch: u64,
    tools: &mut Tools,
    studio: &mut Studio,
) {
    let i = ed.view.index;
    if ed.page().whole {
        if ui.button("整页画稿 · 切换逐格").clicked() {
            ed.change(|p| p.whole = false);
            ed.view.active = 0
        }
        let mut guide = ed.page().guide.unwrap_or_default();
        ui.text(format!("构图引导 {:.2}", guide));
        ui.slider(&mut guide, 0.0..=1.0).w_fill();
        if guide != ed.page().guide.unwrap_or_default() {
            ed.change(|p| p.guide = (guide > 0.).then_some(guide))
        }
    } else {
        for group in (0..ed.page().panels.len()).collect::<Vec<_>>().chunks(6) {
            ui.row().gap(4).children(|ui| {
                for &k in group {
                    let b = ui.button(k + 1).w(36).small();
                    if (if ed.view.active == k { b.primary() } else { b }).clicked() {
                        ed.view.active = k
                    }
                }
            });
        }
    }
    studio.actions(ed, ui);
    if !ed.page().whole {
        ui.row().gap(4).w_fill().children(|ui| {
            if ui.button("整页").small().clicked() {
                ed.change(|p| {
                    if p.full.is_none() {
                        let id = (1..)
                            .map(|i| format!("whole-{i}"))
                            .find(|id| {
                                !p.panels.iter().any(|f| f.id == *id)
                                    && !p.bubbles.iter().any(|b| b.id == *id)
                            })
                            .unwrap();
                        p.full = Some(atelier_native_lab::editor::blank_panel(
                            id,
                            [0., 0., 1., 1.],
                        ))
                    }
                    p.whole = true
                })
            }
            if ui.button("加格").small().clicked() {
                ed.add_frame(false)
            }
            if ui
                .button("复制格")
                .small()
                .disabled(ed.panel().is_none())
                .clicked()
            {
                ed.add_frame(true)
            }
            if ui
                .button("删除格")
                .small()
                .disabled(ed.panel().is_none())
                .clicked()
            {
                ed.delete_frame()
            }
        });
    }
    let mut scene = ed.page().scene.clone();
    ui.text("本页场景").muted();
    *input |= ui
        .key((i, "scene", epoch), |ui| {
            ui.textarea(&mut scene).h(54).response()
        })
        .focused();
    studio.hints[0].show(ui, &mut scene, studio.prefs.translate);
    if scene != ed.page().scene {
        ed.change(|p| p.scene = scene);
        studio.changed(ed, true)
    }
    let Some(f) = ed.panel().cloned() else { return };
    for (n, label, mut text) in [
        (0, "画面描述", f.prompt.clone()),
        (1, "负面词", f.negative.clone()),
    ] {
        ui.text(label).muted();
        *input |= ui
            .key((i, &f.id, n, epoch), |ui| {
                ui.textarea(&mut text)
                    .h(if n == 0 { 86 } else { 48 })
                    .response()
            })
            .focused();
        if n == 0 {
            studio.hints[1].show(ui, &mut text, studio.prefs.translate)
        }
        if text != if n == 0 { &f.prompt } else { &f.negative }.as_str() {
            ed.frame_edit(|t| {
                if n == 0 {
                    t.prompt = text
                } else {
                    t.negative = text
                }
            });
            studio.changed(ed, false)
        }
    }
    if ui.button("导入图片…").w_fill().clicked() {
        ui.show_file_dialog(
            "pic",
            cpui::FileDialog::open_file().filter("图片", &["png", "jpg", "jpeg", "webp"]),
        )
    }
    if let Some(path) = ui.file_dialog_result("pic").and_then(|p| p.first())
        && let Err(e) = ed.import(path)
    {
        ed.error = e
    }
    if f.image.is_some() {
        let mut pos = f.framing.unwrap_or([1., 0.5, 0.5]);
        for (j, label) in ["缩放", "水平", "垂直"].iter().enumerate() {
            ui.row().w_fill().items_center().gap(8).children(|ui| {
                ui.text(*label);
                ui.slider(&mut pos[j], if j == 0 { 1.0..=5.0 } else { 0.0..=1.0 })
                    .w_fill();
            });
        }
        if pos != f.framing.unwrap_or([1., 0.5, 0.5]) {
            ed.frame_edit(|t| t.framing = Some(pos))
        }
        if !f.candidates.is_empty() {
            let count = f.candidates.len() + 1;
            tools.offset = tools.offset.min((count - 1) / 4 * 4);
            ui.row().w_fill().items_center().gap(5).children(|ui| {
                ui.text(format!("候选 · {count}")).w_fill();
                if ui.button("‹").small().disabled(tools.offset == 0).clicked() {
                    tools.offset = tools.offset.saturating_sub(4)
                }
                if ui
                    .button("›")
                    .small()
                    .disabled(tools.offset + 4 >= count)
                    .clicked()
                {
                    tools.offset += 4
                }
            });
            ui.row().w_fill().gap(5).children(|ui| {
                for k in tools.offset..(tools.offset + 4).min(count) {
                    let name = if k == 0 {
                        f.image.as_ref().unwrap()
                    } else {
                        &f.candidates[k - 1].image
                    };
                    let crop = if k == 0 {
                        f.crop
                    } else {
                        f.candidates[k - 1].crop
                    };
                    let key = format!("{name}:{crop:?}");
                    if !tools.thumbs.contains_key(&key)
                        && let Some(raw) = atelier_native_lab::thumbnail(&ed.root, name, crop)
                        && let Some(img) =
                            cpui::Bitmap::from_rgba(raw.width(), raw.height(), raw.into_raw())
                    {
                        if tools.thumbs.len() >= 16 {
                            tools.thumbs.clear()
                        }
                        tools.thumbs.insert(key.clone(), img);
                    }
                    ui.column()
                        .p(2)
                        .bg(Color::hex(if k == 0 { 0x1468dc } else { 0xe2e6ec }))
                        .children(|ui| {
                            if let Some(img) = tools.thumbs.get(&key) {
                                if ui.image(img).size(55, 72).response().clicked() && k > 0 {
                                    ed.choose(k - 1)
                                }
                            } else if ui.button(k + 1).clicked() && k > 0 {
                                ed.choose(k - 1)
                            }
                        });
                }
            });
        }
    }
    for (k, a) in f.anchors.iter().enumerate() {
        ui.text(&a.role.name).muted();
        let mut text = a.role.prompt.clone();
        *input |= ui
            .key((i, &f.id, &a.id, epoch), |ui| {
                ui.textarea(&mut text).h(66).response()
            })
            .focused();
        if k == studio.role {
            studio.hints[2].show(ui, &mut text, studio.prefs.translate)
        }
        if text != a.role.prompt {
            ed.frame_edit(|t| t.anchors[k].role.prompt = text);
            studio.changed(ed, false)
        }
    }
    let mut scene_negative = ed.page().scene_negative.clone();
    ui.text("本页负面词").muted();
    *input |= ui
        .key((i, "negative", epoch), |ui| {
            ui.textarea(&mut scene_negative).h(52).response()
        })
        .focused();
    if scene_negative != ed.page().scene_negative {
        ed.change(|p| p.scene_negative = scene_negative);
        studio.changed(ed, true)
    }
    if let Some(g) = &f.generation {
        ui.text(format!("{} · Seed {} · {} 步", g.model, g.seed, g.steps))
            .muted();
        if ui.button("恢复这张图的提示词").clicked() {
            ed.frame_edit(|t| {
                t.prompt = g.local_prompt.clone();
                t.negative = g.local_negative.clone()
            });
            studio.changed(ed, false)
        }
    }
    if ui.button("角色与精准参考").w_fill().clicked() {
        studio.section = Section::Roles
    }
}
