#![windows_subsystem = "windows"]
mod controls;
mod library;
mod reader_view;
mod shelf;
mod spec;
mod studio;
mod tags;
use atelier_native_lab::{editor::Editor, letters::default_style, scene::*, stream::Stream};
use controls::{Mode, Tools};
use cpui::{App, Color, Font, Frame, Key, Options, Rect, Shortcut, Sizing, Ui};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
use studio::{Section, Studio};
const WIDTH: f32 = 304.;
struct Window {
    ed: Editor,
    cache: Stream,
    tools: Tools,
    bookcase: bool,
    reading: bool,
    studio: Studio,
    shapes: Vec<(manga_core::Shape, cpui::Bitmap)>,
    copied: Option<(Option<manga_core::Bubble>, Option<manga_core::Panel>)>,
    focused: bool,
    input: bool,
    discard: bool,
    field_epoch: u64,
}
fn rect(b: Box2) -> Rect {
    Rect::new(b.0, b.1, b.2, b.3)
}
impl Window {
    fn new(path: &Path) -> Result<Self, String> {
        Ok(Self {
            ed: Editor::open(path)?,
            cache: Stream::new(path),
            tools: Tools::default(),
            bookcase: false,
            reading: false,
            studio: Studio::default(),
            shapes: atelier_native_lab::shapes::previews()
                .into_iter()
                .map(|(shape, img)| {
                    (
                        shape,
                        cpui::Bitmap::from_rgba(img.width(), img.height(), img.take()).unwrap(),
                    )
                })
                .collect(),
            copied: None,
            focused: false,
            input: false,
            discard: false,
            field_epoch: 0,
        })
    }
    fn inspector(&mut self, ui: &mut Ui<'_>) {
        let ed = &mut self.ed;
        ui.row().w_fill().items_center().gap(6).children(|ui| {
            if ui.button("撤销").small().clicked() {
                ed.undo(false);
                self.field_epoch += 1
            }
            if ui.button("重做").small().clicked() {
                ed.undo(true);
                self.field_epoch += 1
            }
            let busy = self.tools.busy() || self.studio.busy();
            if ui.button("书架").small().disabled(busy).clicked() {
                self.bookcase = true
            }
            if ui.button("阅读").small().disabled(busy).clicked() {
                self.reading = true
            }

            if ui
                .button(if ed.dirty() { "保存" } else { "已存" })
                .disabled(!ed.dirty())
                .clicked()
            {
                ed.save();
            }
        });
        if !ed.error.is_empty() {
            ui.text(&ed.error).text_color(Color::hex(0xb53f32));
            if ed.dirty()
                && ui
                    .button(if self.discard {
                        "确认放弃修改并退出"
                    } else {
                        "放弃修改…"
                    })
                    .danger()
                    .clicked()
            {
                if self.discard {
                    ui.quit()
                } else {
                    self.discard = true
                }
            }
        }
        self.studio.bar(ui);
        self.studio.decide(ed, ui);
        if self.studio.section != Section::Main {
            self.input = false;
            if ui.button("返回编辑").small().clicked() {
                self.studio.section = Section::Main
            }
            match self.studio.section {
                Section::Settings => self.studio.settings(ui, &mut self.input),
                Section::Queue => self.studio.queue_view(ed, ui),
                Section::Batch => self.studio.batch(ed, ui),
                Section::Main => {}
                _ => self.studio.library(ui, ed, &mut self.input),
            }
            return;
        }
        let i = ed.view.index;
        ui.text(format!(
            "第 {} 页    /    {}",
            i + 1,
            ed.source.book.pages.len()
        ))
        .muted();
        ui.heading(&ed.page().title);
        if !ed.view.overview
            && self
                .tools
                .tabs(ui, ed, &mut self.input, self.field_epoch, &mut self.studio)
        {
            return;
        }
        if ed.view.overview {
            ui.text("全书总览").muted();
            self.tools.overview(ui, ed, &mut self.input);
            return;
        }
        ui.row().w_fill().items_center().gap(6).children(|ui| {
            if ui.button("图层").small().clicked() {
                self.studio.section = Section::Layers
            }
            if ui.button("贴图").small().clicked() {
                ui.show_file_dialog(
                    "sticker",
                    cpui::FileDialog::open_file().filter("图片", &["png", "jpg", "webp", "jpeg"]),
                )
            }
            if let Some(path) = ui.file_dialog_result("sticker").and_then(|v| v.first())
                && let Err(e) = ed.sticker(path)
            {
                ed.error = e
            }
            if ui.button("文字").clicked() {
                ed.add();
                ed.edit(false, |b| {
                    let s = b.style.get_or_insert_with(default_style);
                    s.shape = manga_core::Shape::Text;
                    s.tail = false;
                    s.horizontal = true;
                });
                self.field_epoch += 1;
            }
            if ui.button("+  气泡").primary().clicked() {
                ed.add();
                if let Some(style) = self.studio.prefs.default_style.clone() {
                    ed.edit(false, |b| b.style = Some(style))
                }
                self.field_epoch += 1
            }
        });
        let list: Vec<_> = ed
            .page()
            .bubbles
            .iter()
            .enumerate()
            .filter(|(_, b)| !b.hidden && !b.locked)
            .map(|(i, b)| (i, b.text.chars().take(12).collect::<String>()))
            .collect();
        for group in list.chunks(6) {
            ui.row().w_fill().gap(5).children(|ui| {
                for (index, _) in group {
                    let button = ui.button(index + 1).small().w(34);
                    if (if ed.selected == Some(*index) {
                        button.primary()
                    } else {
                        button
                    })
                    .clicked()
                    {
                        ed.selected = Some(*index);
                        self.field_epoch += 1
                    }
                }
            });
        }
        self.input = false;
        if let Some(idx) = ed.selected {
            let b = ed.page().bubbles[idx].clone();
            let s = b.style.unwrap_or_else(default_style);
            if b.sticker.is_some() {
                let mut width = s.size;
                let mut angle = s.rotation;
                let mut opacity = b.opacity.unwrap_or(1.);
                ui.text(format!("贴图宽度 · {width} px"));
                ui.slider(
                    &mut width,
                    6..=ed.page().width.saturating_mul(2).clamp(7, 16384) as u16,
                )
                .w_fill();
                ui.text(format!("旋转 · {angle}°"));
                ui.slider(&mut angle, -180..=180).w_fill();
                ui.text("不透明度");
                ui.slider(&mut opacity, 0.0..=1.0).w_fill();
                if width != s.size || angle != s.rotation || opacity != b.opacity.unwrap_or(1.) {
                    ed.edit(false, |b| {
                        let st = b.style.get_or_insert_with(default_style);
                        st.size = width;
                        st.rotation = angle;
                        b.opacity = Some(opacity)
                    })
                }
                if ui.button("删除贴图").clicked() {
                    ed.remove_bubble()
                }
                return;
            }
            let mut text = b.text.clone();
            let response = ui.key((i, idx, self.field_epoch), |ui| {
                ui.textarea(&mut text).h(106).placeholder("台词").response()
            });
            self.input = response.focused();
            if text != b.text {
                ed.edit(true, |t| t.text = text)
            }
            ui.row().w_fill().gap(6).items_center().children(|ui| {
                ui.text(format!("{} px", s.size)).w_fill();
                for (label, delta) in [("A−", -1), ("A+", 1)] {
                    if ui.button(label).clicked() {
                        ed.edit(false, |t| {
                            t.style.get_or_insert_with(default_style).size =
                                s.size.saturating_add_signed(delta).clamp(6, 512)
                        })
                    }
                }
                if ui
                    .button(if s.horizontal { "横排" } else { "竖排" })
                    .clicked()
                {
                    ed.edit(false, |t| {
                        t.style.get_or_insert_with(default_style).horizontal = !s.horizontal
                    })
                }
            });
            let wrap = s.wrap.unwrap_or(9);
            ui.row().w_fill().gap(6).items_center().children(|ui| {
                ui.text(format!(
                    "{} {} 字",
                    if s.horizontal { "每行" } else { "每列" },
                    wrap
                ))
                .w_fill();
                for (label, delta) in [("−", -1), ("+", 1)] {
                    if ui.button(label).clicked() {
                        ed.edit(false, |t| {
                            t.style.get_or_insert_with(default_style).wrap =
                                Some(wrap.saturating_add_signed(delta).clamp(1, 200))
                        })
                    }
                }
                if !matches!(s.shape, manga_core::Shape::Text)
                    && ui
                        .button(if s.tail {
                            "隐藏尾巴"
                        } else {
                            "显示尾巴"
                        })
                        .clicked()
                {
                    ed.edit(false, |t| {
                        t.style.get_or_insert_with(default_style).tail = !s.tail
                    })
                }
            });
            ui.row().gap(5).children(|ui| {
                for (title, shape) in [
                    ("椭圆", manga_core::Shape::Oval),
                    ("旁白", manga_core::Shape::Caption),
                    ("文字", manga_core::Shape::Text),
                ] {
                    if ui.button(title).small().clicked() {
                        ed.edit(false, |b| {
                            b.style.get_or_insert_with(default_style).shape = shape
                        })
                    }
                }
                if ui.button("删除").small().clicked() {
                    ed.remove_bubble()
                }
            });
            if ed.selected.is_some() {
                let mut style = s.clone();
                for row in self.shapes.chunks(6) {
                    ui.row().gap(4).children(|ui| {
                        for (shape, img) in row {
                            ui.column()
                                .p(2)
                                .bg(Color::hex(if shape == &style.shape {
                                    0x1468dc
                                } else {
                                    0xe2e6ec
                                }))
                                .children(|ui| {
                                    if ui.image(img).size(37, 26).response().clicked() {
                                        style.shape = shape.clone()
                                    }
                                });
                        }
                    });
                }
                ui.row().gap(3).children(|ui| {
                    for name in ["微软雅黑", "宋体", "黑体", "楷体", "Arial"] {
                        let b = ui.button(name).small();
                        if (if style.font.as_deref().unwrap_or("微软雅黑") == name {
                            b.primary()
                        } else {
                            b
                        })
                        .clicked()
                        {
                            style.font = Some(name.into())
                        }
                    }
                });
                ui.row().gap(4).children(|ui| {
                    for (label, v) in [
                        ("B", &mut style.bold),
                        ("I", &mut style.italic),
                        ("U", &mut style.underline),
                    ] {
                        let b = ui.button(label).small();
                        if (if *v == Some(true) { b.primary() } else { b }).clicked() {
                            *v = Some(!v.unwrap_or(false))
                        }
                    }
                    for (name, color) in [("黑", "#111111"), ("白", "#ffffff"), ("红", "#be2433")]
                    {
                        if ui.button(name).small().clicked() {
                            style.color = color.into()
                        }
                    }
                });
                let mut edge = style.outline.unwrap_or(0);
                ui.row().w_fill().gap(4).children(|ui| {
                    ui.text(format!("描边 {edge}"));
                    ui.slider(&mut edge, 0..=10).w_fill();
                });
                if edge != s.outline.unwrap_or(0) {
                    style.outline = Some(edge)
                }
                ui.row().w_fill().gap(4).children(|ui| {
                    ui.text(format!("角度 {}", style.rotation));
                    ui.slider(&mut style.rotation, -180..=180).w_fill();
                });
                if ui.button("设为新气泡默认样式").clicked() {
                    self.studio.prefs.default_style = Some(style.clone());
                    self.studio.save_settings()
                }
                if style != s {
                    ed.edit(false, |b| b.style = Some(style))
                }
            }
        } else if let Some(panel) = ed.panel() {
            ui.text(format!("画格 {} · 画面描述", ed.view.active + 1))
                .muted();
            ui.text(panel.prompt.chars().take(190).collect::<String>());
        }
    }
}
impl App for Window {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let (w, h) = ui.window_size();
        let dark = self.studio.prefs.dark;
        if ui.theme().is_dark() != dark {
            ui.set_theme(if dark {
                cpui::Theme::dark()
            } else {
                cpui::Theme::light()
            });
        }
        self.ed.view.dark = dark;
        let side = self
            .studio
            .prefs
            .sidebar
            .unwrap_or(WIDTH)
            .clamp(304., (w - 620.).clamp(304., 520.));
        if ui.input().secondary
            && let Some((x, y)) = ui.pointer()
            && let Some(Action::Panel(i)) = self.ed.view.action_at(x, y)
        {
            self.ed.navigate(Action::Panel(i));
            self.studio.section = Section::Commands;
            self.studio.search.clear()
        }
        let focused = ui.window_focused();
        let activate = focused && !self.focused;
        self.focused = focused;
        self.tools.tick(ui);
        self.studio.poll(&mut self.ed, &mut self.cache, ui);
        if let Some(path) = self.tools.open.take()
            && self.ed.save()
        {
            match Window::new(&path) {
                Ok(new) => *self = new,
                Err(e) => self.ed.error = e,
            }
        }
        if let Some(path) = ui
            .dropped_files()
            .first()
            .or_else(|| ui.file_dialog_result("replace").and_then(|v| v.first()))
        {
            self.tools.mode = Mode::Frames;
            self.ed.mask_mode = false;
            self.ed.selected = None;
            if let Err(e) = self.ed.import(path) {
                self.ed.error = e
            }
        }
        if ui.input().command
            && ui.input().scroll != 0.
            && ui.pointer().is_some_and(|(x, _)| x < w - side)
        {
            self.ed.navigate(Action::Zoom(if ui.input().scroll > 0. {
                1.1
            } else {
                1. / 1.1
            }))
        }

        let save = ui.shortcut_pressed(Shortcut::command('s'));
        if ui.key_pressed(Key::Escape) {
            self.studio.section = Section::Main;
            self.ed.selected = None;
            self.input = false;
            ui.clear_focus()
        }
        if ui.shortcut_pressed(Shortcut::command('p').shift()) {
            self.studio.section = Section::Commands;
            self.studio.search.clear();
            ui.clear_focus()
        }
        if ui.shortcut_pressed(Shortcut::command(',')) {
            self.studio.section = Section::Settings
        }
        if !self.input
            && self.tools.mode == Mode::Mask
            && ui.input().command
            && ui.key_pressed(Key::Enter)
        {
            self.ed.review(manga_core::ReviewState::Passed);
            ui.request_repaint()
        }

        if !self.input {
            if ui.shortcut_pressed(Shortcut::command('c').shift()) {
                if let Some(name) = self.ed.panel().and_then(|f| f.image.as_ref())
                    && let Some(png) = atelier_native_lab::original_png(&self.ed.root, name)
                    && let Some(img) = cpui::ClipboardImage::from_png(png)
                {
                    ui.copy_image(img);
                    self.copied = None;
                }
            } else if ui.key_pressed(Key::Copy) || ui.key_pressed(Key::Cut) {
                let b = self
                    .ed
                    .selected
                    .map(|idx| self.ed.page().bubbles[idx].clone());
                let f = if self.tools.mode == Mode::Frames && !self.ed.page().whole {
                    self.ed.panel().cloned()
                } else {
                    None
                };
                if b.is_some() || f.is_some() {
                    self.copied = Some((b, f));
                    if ui.key_pressed(Key::Cut) {
                        if self.ed.selected.is_some() {
                            self.ed.remove_bubble()
                        } else {
                            self.ed.delete_frame()
                        }
                    }
                }
            }
            if ui.shortcut_pressed(Shortcut::command('v').shift())
                && let Some(image) = ui.clipboard_image()
            {
                if let Err(e) = self.ed.import_bytes(image.png()) {
                    self.ed.error = e
                }
            } else if ui.shortcut_pressed(Shortcut::command('v'))
                && self.copied.is_none()
                && let Some(image) = ui.clipboard_image()
            {
                self.ed.mask_mode = false;
                self.tools.mode = Mode::Edit;
                if let Err(e) = self.ed.sticker_bytes(image.png(), image.size()) {
                    self.ed.error = e
                }
            } else if ui.shortcut_pressed(Shortcut::command('v'))
                && let Some((bubble, panel)) = self.copied.clone()
            {
                if let Some(mut b) = bubble {
                    self.tools.mode = Mode::Edit;
                    self.ed.mask_mode = false;
                    self.ed.add();
                    self.ed.edit(false, |new| {
                        b.id = new.id.clone();
                        *new = b
                    });
                    self.field_epoch += 1;
                } else if let Some(mut f) = panel
                    && !self.ed.page().whole
                {
                    self.tools.mode = Mode::Frames;
                    self.ed.mask_mode = false;
                    self.ed.selected = None;
                    self.ed.add_frame(false);
                    self.ed.frame_edit(|new| {
                        f.id = new.id.clone();
                        f.candidates.clear();
                        *new = f
                    });
                }
            }
            if ui.shortcut_pressed(Shortcut::command('d')) {
                if self.tools.mode == Mode::Frames {
                    self.ed.add_frame(true)
                } else {
                    self.ed.duplicate()
                }
                self.field_epoch += 1
            }
            if ui.key_pressed(Key::Delete) {
                if self.tools.mode == Mode::Frames {
                    self.ed.delete_frame()
                } else {
                    self.ed.remove_bubble()
                }
            }
            let n = self.ed.source.book.pages.len();
            for (k, act) in [
                (Key::Left, Action::Move(-1)),
                (Key::Right, Action::Move(1)),
                (Key::PageUp, Action::Move(-1)),
                (Key::PageDown, Action::Move(1)),
                (Key::Home, Action::Goto(0)),
                (Key::End, Action::Goto(n - 1)),
                (Key::Up, Action::Move(-1)),
                (Key::Down, Action::Move(1)),
                (Key::Enter, Action::Grid),
            ] {
                if ui.key_pressed(k) && !(k == Key::Enter && ui.input().command) {
                    if matches!(k, Key::Left | Key::Right | Key::Up | Key::Down)
                        && self.ed.selected.is_some()
                    {
                        let d = if ui.input().shift { 10. } else { 1. };
                        let p = self.ed.page();
                        let (dx, dy) = (d / p.width as f64, d / p.height as f64);
                        self.ed.edit(false, |b| {
                            let (x, y) = match k {
                                Key::Left => (-dx, 0.),
                                Key::Right => (dx, 0.),
                                Key::Up => (0., -dy),
                                _ => (0., dy),
                            };
                            b.center = [
                                (b.center[0] + x).clamp(0., 1.),
                                (b.center[1] + y).clamp(0., 1.),
                            ]
                        })
                    } else if matches!(k, Key::Left | Key::Right)
                        && self.tools.mode == Mode::Frames
                        && !self.ed.view.overview
                        && let Some(n) = self
                            .ed
                            .panel()
                            .map(|f| f.candidates.len())
                            .filter(|n| *n > 0)
                    {
                        if k == Key::Left {
                            self.ed.choose(n - 1)
                        } else {
                            self.ed.frame_edit(|f| {
                                let t = f.candidates.remove(0);
                                let cur = manga_core::Take {
                                    image: f.image.replace(t.image).unwrap(),
                                    crop: f.crop,
                                    framing: f.framing,
                                    generation: f.generation.take(),
                                };
                                f.generation = t.generation;
                                f.crop = t.crop;
                                f.framing = t.framing;
                                f.candidates.push(cur)
                            })
                        }
                    } else {
                        self.ed.navigate(act)
                    }
                }
            }
            if ui.input().forward {
                self.ed.navigate(Action::Move(1))
            }
            if ui.input().back {
                self.ed.navigate(Action::Move(-1))
            }
            if ui.key_pressed(Key::Undo) || ui.shortcut_pressed(Shortcut::command('z')) {
                self.ed.undo(false);
                self.field_epoch += 1
            }
            if ui.key_pressed(Key::Redo) || ui.shortcut_pressed(Shortcut::command('y')) {
                self.ed.undo(true);
                self.field_epoch += 1
            }
        }
        let epoch = self.ed.generation;
        ui.row().fill().gap(0).children(|ui| {
            let hit = ui
                .custom_area(0, Sizing::FILL, Sizing::FILL)
                .opaque()
                .response();
            if self.tools.pointer(&mut self.ed, ui, hit.pressed()) {
                ui.request_repaint();
            } else if let Some((x, y)) = ui.pointer() {
                if hit.pressed() {
                    if self.tools.mode == Mode::Edit && !self.ed.held() {
                        self.ed.grab(x, y);
                    }
                    self.ed.motion(x, y);
                } else if self.ed.held() {
                    self.ed.motion(x, y);
                    self.ed.end_drag();
                } else if hit.clicked() {
                    if self.tools.mode != Mode::Edit || !self.ed.grab(x, y) {
                        self.ed.select_at(x, y);
                    }
                    self.ed.end_drag();
                }
            } else if self.ed.held() {
                self.ed.end_drag()
            }
            ui.scroll()
                .w(side)
                .h_fill()
                .p(16)
                .gap(12)
                .bg(Color::hex(if dark { 0x20232a } else { 0xf6f8fb }))
                .children(|ui| self.inspector(ui));
        });
        if save || self.ed.due() {
            self.ed.save();
            self.discard = false
        }
        self.ed.view.canvas(&self.ed.source, w - side, h);
        if std::mem::take(&mut self.ed.reordered) {
            self.cache = Stream::new(&self.ed.root);
            self.field_epoch += 1;
        }
        if let Some(j) = self.ed.rebuild.take() {
            self.cache.invalidate_page(j)
        }
        let pending = self.cache.poll(&self.ed.source, &mut self.ed.view);
        self.tools.refresh(&self.ed, &self.cache);
        self.ed.publish(activate);
        if self.ed.generation != epoch {
            self.discard = false;
            ui.request_repaint()
        }
        if pending {
            ui.request_repaint_after(Duration::from_millis(8))
        }
        if let Some(interval) = self.ed.save_in() {
            ui.request_repaint_after(interval)
        }
    }
    fn close_requested(&mut self, _: cpui::Window) -> bool {
        if self.studio.busy() {
            self.studio.message = "有任务未结束，可在队列停止后续任务".into();
            return false;
        }
        if self.tools.busy() {
            self.tools.notice = "导出中，完成后可退出".into();
            return false;
        }
        self.ed.save()
    }
    fn paint(&mut self, _tag: u32, f: &mut Frame<'_>, r: Rect) {
        f.within(r, |f| {
            for op in &self.ed.view.ops {
                match op {
                    Op::Rect(b, c, k) => f.rounded(rect(*b), *k, Color::hex(*c)),
                    Op::Text(x, y, s, c, t) => {
                        f.text(Font::ui(*s), (*x, *y + *s), t, Color::hex(*c), r);
                    }
                    Op::Pic(i, small, b, clip) => {
                        if let Some(img) = self
                            .tools
                            .preview
                            .as_ref()
                            .filter(|_| !*small)
                            .or_else(|| self.cache.get(*i, *small))
                        {
                            f.pixels_scaled(
                                rect(*b),
                                img.width(),
                                img.height(),
                                img.data(),
                                rect(*clip),
                            )
                        }
                        if self.cache.missing(*i) {
                            f.text(
                                Font::ui(12.),
                                (b.0 + 6., b.1 + 24.),
                                "素材缺失",
                                Color::hex(0xab3023),
                                rect(*clip),
                            );
                        }
                    }
                }
            }
            if let Some(Box2(x, y, w, h)) = self.tools.frame_bounds(&self.ed)
                && let Some((_, clip)) = self.ed.view.paper()
            {
                f.within(rect(clip), |f| {
                    for r in [
                        Box2(x, y, w, 2.),
                        Box2(x, y + h, w, 2.),
                        Box2(x, y, 2., h),
                        Box2(x + w, y, 2., h),
                        Box2(x + w - 4., y + h - 4., 10., 10.),
                    ] {
                        f.rect(rect(r), Color::hex(0x1468dc))
                    }
                })
            }
            if let Some((x, y)) = self.tools.cursor {
                let rad = self.tools.radius(&self.ed);
                for n in 0..48 {
                    let a = n as f32 * std::f32::consts::TAU / 48.;
                    f.rect(
                        Rect::new(x + rad * a.cos(), y + rad * a.sin(), 1.6, 1.6),
                        Color::hex(if n % 2 == 0 { 0xffffff } else { 0x162738 }),
                    );
                }
            }
            if let Some((body, tail)) = self.ed.handles()
                && let Some((_, clip)) = self.ed.view.paper()
            {
                f.within(rect(clip), |f| {
                    let Box2(x, y, w, h) = body.expand(2.);
                    let blue = Color::hex(0x1468dc);
                    for line in [
                        Box2(x, y, w, 1.),
                        Box2(x, y + h, w, 1.),
                        Box2(x, y, 1., h),
                        Box2(x + w, y, 1., h),
                    ] {
                        f.rect(rect(line), blue)
                    }
                    if let Some((x, y)) = tail {
                        f.rounded(
                            Rect::new(x - 7., y - 7., 14., 14.),
                            7.,
                            Color::hex(0xffffff),
                        );
                        f.rounded(Rect::new(x - 5., y - 5., 10., 10.), 5., blue);
                    }
                });
            }
        });
    }
}
fn main() -> Result<(), cpui::Error> {
    let args = std::env::args_os().nth(1).map(PathBuf::from);
    let example = std::env::current_exe().unwrap().with_file_name("sample");
    let options = Options::new("Manga Atelier  /  CPUI · 03")
        .size(1200, 760)
        .min_size(1020, 670)
        .appearance(cpui::Appearance::Light);
    cpui::run(options, shelf::Shelf::start(args, example))
}

#[cfg(test)]
fn exercise_workflow(ed: &mut Editor) {
    use atelier_native_lab::paint;
    use manga_core::{ReviewState, Stroke};
    let i = ed.view.index;
    let orig = ed.panel().unwrap().clone();
    let file = ed
        .root
        .join("assets")
        .join(ed.page().panels.last().unwrap().image.as_ref().unwrap());
    ed.import(&file).unwrap();
    assert_eq!(
        ed.panel().unwrap().candidates[0].image,
        orig.image.clone().unwrap()
    );
    ed.frame_edit(|f| f.prompt = "snow, train".into());
    ed.choose(0);
    assert_eq!(ed.panel().unwrap().image, orig.image);
    assert_eq!(ed.panel().unwrap().prompt, "snow, train");
    ed.mask_mode = true;
    let stroke = Stroke {
        size: 80.,
        points: vec![[0.35, 0.48], [0.82, 0.52]],
        color: None,
        erase: false,
    };
    ed.stroke(stroke.clone());
    ed.mask_mode = false;
    ed.stroke(stroke);
    ed.mask_mode = true;
    ed.undo(false);
    assert!(ed.page().mask.is_empty());
    assert_eq!(ed.page().ink.len(), 1);
    ed.undo(true);
    ed.mask_mode = false;
    ed.undo(false);
    assert!(ed.page().ink.is_empty());
    assert_eq!(ed.page().mask.len(), 1);
    ed.undo(true);
    assert_eq!(ed.page().ink.len(), 1);
    ed.undo(false);
    assert!(ed.page().ink.is_empty());
    ed.mask_mode = true;
    ed.review(ReviewState::Passed);
    assert_ne!(ed.view.index, i);
    ed.navigate(Action::Goto(i));
    assert_eq!(paint::status(ed.page()), Some(ReviewState::Passed));
    let out = ed.root.join("out");
    paint::export(&ed.source, i, i, &ed.root, &out).unwrap();
    let name = paint::filename(i, ed.page());
    let read = |sub: &str| {
        atelier_native_lab::read_png(out.join(sub).join(&name))
            .unwrap()
            .into_rgba8()
    };
    let a = read("原稿");
    let b = read("打码稿");
    assert_eq!(a.dimensions(), (ed.page().width, ed.page().height));
    assert!(a.enumerate_pixels().any(|(x, y, p)| p != b.get_pixel(x, y)));
    assert!(
        a.enumerate_pixels()
            .filter(|(_, y, _)| *y < a.height() / 3)
            .all(|(x, y, p)| p == b.get_pixel(x, y))
    );
    assert!(ed.checkpoint(), "{}", ed.error);
    assert_eq!(ed.enqueue(false).unwrap(), 1);
    assert_eq!(ed.enqueue(false).unwrap(), 0);
    assert!(Editor::open(&ed.root).is_err());

    assert!(Editor::open(&ed.root).is_err());
    ed.change(|p| p.grid = Some(16));
    assert!(paint::status(ed.page()).is_none());
    let before = ed.page().id.clone();
    ed.insert(false);
    assert_eq!(ed.page().panels.len(), 1);
    ed.add_frame(true);
    assert_eq!(ed.page().panels.len(), 2);
    ed.delete_frame();
    ed.move_page(i + 1, i);
    assert_eq!(ed.source.page(i + 1).id, before);
    ed.navigate(Action::Goto(i + 1));
    ed.mask_mode = false;
    ed.undo(false);
    assert!(ed.save());
}

#[cfg(test)]
mod tests {
    use super::*;
    fn snap(screen: &mut cpui::Offscreen, name: &str) {
        if let Ok(path) = std::env::var("ATELIER_LAB_SNAPSHOT") {
            let snap = screen.snapshot();
            let pixels = snap
                .pixels
                .iter()
                .flat_map(|v| [(*v >> 16) as u8, (*v >> 8) as u8, *v as u8, 255])
                .collect();
            atelier_native_lab::RgbaImage::from_raw(snap.width, snap.height, pixels)
                .unwrap()
                .save(Path::new(&path).with_file_name(name))
                .unwrap();
        }
    }
    #[test]
    fn sample_session() {
        let Ok(path) = std::env::var("LAB_EDIT_TEST") else {
            return;
        };
        let dir = Path::new(&path);
        assert!(
            dir.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("edit-")
        );
        assert!(std::env::var_os("MANGA_SESSION_DIR").is_some());
        let mut ctx0 = cpui::Context::new(cpui::Theme::light());
        let mut screen0 = cpui::Offscreen::new(1200., 760., 1.).unwrap();
        let mut home = shelf::Shelf::start(None, dir.to_owned());
        ctx0.frame(&mut screen0, &mut home);
        ctx0.frame(&mut screen0, &mut home);
        snap(&mut screen0, "shelf.png");
        let new = shelf::create(dir, "新书", None).unwrap();
        let mut empty = Editor::open(&new).unwrap();
        assert_eq!(empty.page().title, "封面");
        let file = dir.join("assets/station.png");
        empty.import(&file).unwrap();
        empty.sticker(&file).unwrap();
        empty.edit(false, |b| b.style.as_mut().unwrap().rotation = 33);
        assert!(empty.checkpoint());
        let target = empty.revision;
        empty.remove_bubble();
        empty.restore(target);
        assert_eq!(empty.page().bubbles.len(), 1);
        let mut reader = reader_view::Reader::book(&empty);
        for _ in 0..36 {
            ctx0.frame(&mut screen0, &mut reader);
            std::thread::sleep(Duration::from_millis(10));
        }
        snap(&mut screen0, "reading.png");
        reader_view::test_local(dir, &file);
        let mut app = Window::new(dir).unwrap();
        assert!(app.ed.error.is_empty(), "{}", app.ed.error);
        let mut ctx = cpui::Context::new(cpui::Theme::light());
        let mut screen = cpui::Offscreen::new(1200., 1040., 1.).unwrap();
        if std::env::var_os("LAB_FULL_EXPORT").is_some() {
            let out = dir.join("complete");
            let n = app.ed.source.book.pages.len();
            let ids = (0..n).collect::<Vec<_>>();
            let mut fixture = app.ed.source.book.clone();
            let err = atelier_native_lab::paint::preflight(&app.ed.source, &ids, dir).unwrap_err();
            assert!(err.contains("P12 缺图") && err.contains("P56 缺图"));
            for page in &mut fixture.pages {
                for f in &mut page.panels {
                    if f.image.is_none() {
                        f.image = Some("station.png".into())
                    }
                }
            }
            let ready = atelier_native_lab::Source::from_book(fixture).unwrap();
            atelier_native_lab::paint::preflight(&ready, &ids, dir).unwrap();
            let start = std::time::Instant::now();
            for k in 0..n {
                atelier_native_lab::paint::export(&ready, k, k, dir, &out).unwrap()
            }
            for sub in ["原稿", "打码稿"] {
                assert_eq!(out.join(sub).read_dir().unwrap().count(), n)
            }
            eprintln!("{} pairs in {:.2}s", n, start.elapsed().as_secs_f32());
        }
        let i = app.ed.view.index;
        app.studio.mock(&app.ed);
        {
            let art = app.ed.page().panels[0].clone();
            let mut draft = Editor::open(&shelf::create(dir, "返稿", None).unwrap()).unwrap();
            let result = manga_core::Take {
                image: art.image.clone().unwrap(),
                generation: None,
                framing: None,
                crop: None,
            };
            draft.insert(false);
            let active = draft.page().id.clone();
            draft.receive("page-1", "frame-1", result.clone()).unwrap();
            draft.receive("page-1", "frame-1", result).unwrap();
            assert_eq!(draft.page().id, active);
            assert_eq!(draft.source.page(0).panels[0].candidates.len(), 1);
            assert!(draft.save());
            let mut db = manga_core::Project::open(&draft.root, true).unwrap();
            let mut p = draft.page().clone();
            p.title = "外部改稿".into();
            db.apply(
                manga_core::Patch {
                    base_revision: draft.revision,
                    message: "update".into(),
                    operations: vec![manga_core::Operation::ReplacePage { page: p }],
                },
                false,
            )
            .unwrap();
            assert!(draft.refresh_external().unwrap());
            assert_eq!(draft.page().title, "外部改稿")
        }
        let rev = app.ed.revision;
        app.ed.add();
        for _ in 0..100 {
            ctx.frame(&mut screen, &mut app);
            if app.cache.ready(i) && (0..5).all(|j| app.cache.get(j, true).is_some()) {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(app.cache.get(i, false).is_some());
        let (b, _) = app.ed.handles().unwrap();
        let x = b.0 + b.2 / 2.;
        let y = b.1 + b.3 / 2.;
        let original = app.ed.page().bubbles.last().unwrap().center;
        ctx.input.pointer = Some((x, y));
        ctx.input.down = true;
        ctx.input.pressed = true;
        ctx.frame(&mut screen, &mut app);
        ctx.input.pointer = Some((x + 65., y + 25.));
        ctx.frame(&mut screen, &mut app);
        ctx.input.down = false;
        ctx.input.released = true;
        ctx.frame(&mut screen, &mut app);
        assert_ne!(app.ed.page().bubbles.last().unwrap().center, original);
        app.ed.undo(false);
        assert_eq!(app.ed.page().bubbles.last().unwrap().center, original);
        app.ed.undo(true);
        let (tx, ty) = app.ed.handles().unwrap().1.unwrap();
        let b = app.ed.page().bubbles.last().unwrap().clone();
        assert!(app.ed.grab(tx, ty));
        app.ed.motion(tx + 14., ty + 40.);
        app.ed.end_drag();
        assert_ne!(app.ed.page().bubbles.last().unwrap().tail, b.tail);
        assert_eq!(app.ed.page().bubbles.last().unwrap().center, b.center);
        ctx.input.pointer = Some((968., 296.));
        ctx.input.down = true;
        ctx.input.pressed = true;
        ctx.frame(&mut screen, &mut app);
        ctx.input.down = false;
        ctx.input.released = true;
        ctx.frame(&mut screen, &mut app);
        ctx.input.text.push('雪');
        ctx.frame(&mut screen, &mut app);
        assert!(app.ed.page().bubbles.last().unwrap().text.contains("雪"));
        app.field_epoch += 1;
        app.ed
            .edit(true, |b| b.text = "下雪了，\n一起走吧。".into());
        ctx.frame(&mut screen, &mut app);
        ctx.frame(&mut screen, &mut app);
        if let Ok(path) = std::env::var("ATELIER_LAB_SNAPSHOT") {
            let snap = screen.snapshot();
            let pixels = snap
                .pixels
                .iter()
                .flat_map(|v| [(*v >> 16) as u8, (*v >> 8) as u8, *v as u8, 255])
                .collect();
            atelier_native_lab::RgbaImage::from_raw(snap.width, snap.height, pixels)
                .unwrap()
                .save(path)
                .unwrap();
        }
        let cli = std::env::var("LAB_CLI").unwrap();
        let out = std::process::Command::new(cli)
            .arg("context")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{:?}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(String::from_utf8_lossy(&out.stdout).contains("一起走吧"));
        let live = manga_core::live::context(None, false).unwrap();
        assert_eq!(live["dirty"], true);
        assert_eq!(
            live["selected_id"],
            app.ed.page().bubbles.last().unwrap().id
        );
        assert_eq!(
            manga_core::Project::open(dir, false)
                .unwrap()
                .snapshot(None)
                .unwrap()
                .revision,
            rev
        );
        ctx.input.push_shortcut(Shortcut::command('s'));
        ctx.frame(&mut screen, &mut app);
        assert!(!app.ed.dirty(), "{}", app.ed.error);
        app.tools.mode = Mode::Frames;
        app.ed.selected = None;
        let file = dir
            .join("assets")
            .join(app.ed.page().panels.last().unwrap().image.as_ref().unwrap());
        app.ed.import(&file).unwrap();
        for _ in 0..24 {
            ctx.frame(&mut screen, &mut app);
            std::thread::sleep(Duration::from_millis(10));
        }
        if let Ok(path) = std::env::var("ATELIER_LAB_SNAPSHOT") {
            let snap = screen.snapshot();
            let pixels = snap
                .pixels
                .iter()
                .flat_map(|v| [(*v >> 16) as u8, (*v >> 8) as u8, *v as u8, 255])
                .collect();
            atelier_native_lab::RgbaImage::from_raw(snap.width, snap.height, pixels)
                .unwrap()
                .save(Path::new(&path).with_file_name("frames.png"))
                .unwrap();
        }
        let num = app.ed.generation;
        ctx.input.pointer = Some((1005., 890.));
        ctx.input.down = true;
        ctx.input.pressed = true;
        ctx.frame(&mut screen, &mut app);
        ctx.input.down = false;
        ctx.input.released = true;
        ctx.frame(&mut screen, &mut app);
        assert!(app.ed.generation > num, "candidate click");
        let r = app.tools.frame_bounds(&app.ed).unwrap();
        let old = app.ed.panel().unwrap().rect;
        ctx.input.pointer = Some((r.0 + 45., r.1 + 45.));
        ctx.input.down = true;
        ctx.input.pressed = true;
        ctx.frame(&mut screen, &mut app);
        ctx.input.pointer = Some((r.0 + 60., r.1 + 60.));
        ctx.frame(&mut screen, &mut app);
        ctx.input.down = false;
        ctx.input.released = true;
        ctx.frame(&mut screen, &mut app);
        assert_ne!(app.ed.panel().unwrap().rect, old);
        app.tools.mode = Mode::Mask;
        app.ed.mask_mode = true;
        ctx.input.pointer = Some((510., 360.));
        ctx.input.pressed = true;
        ctx.input.down = true;
        ctx.frame(&mut screen, &mut app);
        ctx.input.pointer = Some((580., 401.));
        ctx.frame(&mut screen, &mut app);
        ctx.input.down = false;
        ctx.input.released = true;
        ctx.frame(&mut screen, &mut app);
        assert_eq!(app.ed.page().mask.len(), 1);
        assert!(app.ed.page().mask[0].points.len() > 1);
        drop(app);
        let mut reopened = Editor::open(dir).unwrap();
        assert!(
            reopened
                .page()
                .bubbles
                .last()
                .unwrap()
                .text
                .contains("一起走吧")
        );
        reopened.add();
        reopened.navigate(Action::Move(1));
        reopened.add();
        reopened.undo(false);
        assert!(reopened.dirty());
        reopened.navigate(Action::Move(-1));
        reopened.undo(false);
        assert!(!reopened.dirty());
        exercise_workflow(&mut reopened);
        let mut page = reopened.page().clone();
        page.title.push_str(" 远端");
        manga_core::Project::open(dir, true)
            .unwrap()
            .save_draft(manga_core::Patch {
                base_revision: reopened.revision,
                message: "external".into(),
                operations: vec![manga_core::Operation::ReplacePage { page }],
            })
            .unwrap();
        reopened.add();
        assert!(!reopened.save());
        assert!(reopened.dirty());
    }
}
