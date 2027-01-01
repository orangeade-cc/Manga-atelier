#![windows_subsystem = "windows"]
mod controls;
use atelier_native_lab::{editor::Editor, letters::default_style, scene::*, stream::Stream};
use controls::{Mode, Tools};
use cpui::{App, Color, Font, Frame, Key, Options, Rect, Shortcut, Sizing, Ui};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
const WIDTH: f32 = 304.;
struct Window {
    ed: Editor,
    cache: Stream,
    tools: Tools,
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
            if ui
                .button("打开")
                .small()
                .disabled(self.tools.busy())
                .clicked()
            {
                ui.show_file_dialog(
                    "project",
                    cpui::FileDialog::open_file().filter("漫画工程", &["manga"]),
                )
            }
            if let Some(path) = ui
                .file_dialog_result("project")
                .and_then(|r| r.first())
                .and_then(|file| file.parent())
            {
                self.tools.open = Some(path.to_owned());
                ui.request_repaint()
            }
            ui.text(format!("r{}", ed.revision)).muted().w_fill();
            if ui
                .button(if ed.dirty() {
                    "保存修改"
                } else {
                    "已保存"
                })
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
        let i = ed.view.index;
        ui.text(format!(
            "第 {} 页    /    {}",
            i + 1,
            ed.source.book.pages.len()
        ))
        .muted();
        ui.heading(&ed.page().title);
        if !ed.view.overview && self.tools.tabs(ui, ed, &mut self.input, self.field_epoch) {
            return;
        }
        if ed.view.overview {
            ui.text("全书总览").muted();
            self.tools.overview(ui, ed, &mut self.input);
            return;
        }
        ui.row().w_fill().items_center().gap(6).children(|ui| {
            ui.text("对白与文字").w_fill();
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
                self.field_epoch += 1
            }
        });
        let list: Vec<_> = ed
            .page()
            .bubbles
            .iter()
            .enumerate()
            .filter(|(_, b)| !b.hidden && !b.locked && b.sticker.is_none())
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
        } else if let Some(panel) = ed.page().panels.get(ed.view.active) {
            ui.text(format!("画格 {} · 画面描述", ed.view.active + 1))
                .muted();
            ui.text(panel.prompt.chars().take(190).collect::<String>());
        }
    }
}
impl App for Window {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let (w, h) = ui.window_size();
        let focused = ui.window_focused();
        let activate = focused && !self.focused;
        self.focused = focused;
        self.tools.tick(ui);
        if let Some(path) = self.tools.open.take()
            && self.ed.save()
        {
            match Window::new(&path) {
                Ok(new) => *self = new,
                Err(e) => self.ed.error = e,
            }
        }
        if let Some(path) = ui.dropped_files().first() {
            self.tools.mode = Mode::Frames;
            self.ed.mask_mode = false;
            self.ed.selected = None;
            if let Err(e) = self.ed.import(path) {
                self.ed.error = e
            }
        }
        if ui.input().command
            && ui.input().scroll != 0.
            && ui.pointer().is_some_and(|(x, _)| x < w - WIDTH)
        {
            self.ed.navigate(Action::Zoom(if ui.input().scroll > 0. {
                1.1
            } else {
                1. / 1.1
            }))
        }
        let key = |k| ui.key_pressed(k);
        let save = ui.shortcut_pressed(Shortcut::command('s'));
        if !self.input {
            if ui.shortcut_pressed(Shortcut::command('d')) {
                self.ed.duplicate();
                self.field_epoch += 1
            }
            if key(Key::Delete) {
                self.ed.remove_bubble()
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
                if key(k) {
                    self.ed.navigate(act)
                }
            }
            if key(Key::Undo) || ui.shortcut_pressed(Shortcut::command('z')) {
                self.ed.undo(false);
                self.field_epoch += 1
            }
            if key(Key::Redo) || ui.shortcut_pressed(Shortcut::command('y')) {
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
                .w(WIDTH)
                .h_fill()
                .p(16)
                .gap(12)
                .bg(Color::hex(0xf6f8fb))
                .children(|ui| self.inspector(ui));
        });
        if save || self.ed.due() {
            self.ed.save();
            self.discard = false
        }
        self.ed.view.canvas(&self.ed.source, w - WIDTH, h);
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
    let mut dir = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::current_exe()
                .unwrap()
                .parent()
                .unwrap()
                .join("sample")
        });
    if dir.is_file() {
        dir.pop();
    }
    let options = Options::new("Manga Atelier  /  CPUI · 02")
        .size(1200, 760)
        .min_size(1020, 670)
        .appearance(cpui::Appearance::Light);
    match Window::new(&dir) {
        Ok(app) => cpui::run(options, app),
        Err(error) => {
            struct Failed(String);
            impl App for Failed {
                fn ui(&mut self, ui: &mut Ui<'_>) {
                    ui.text(&self.0);
                }
            }
            cpui::run(options, Failed(error))
        }
    }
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
    assert!(ed.launch_desktop(&ed.root.join("missing.exe")).is_err());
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
        let mut app = Window::new(dir).unwrap();
        assert!(app.ed.error.is_empty(), "{}", app.ed.error);
        let mut ctx = cpui::Context::new(cpui::Theme::light());
        let mut screen = cpui::Offscreen::new(1200., 760., 1.).unwrap();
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
        ctx.input.pointer = Some((968., 262.));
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
        ctx.input.pointer = Some((1005., 747.));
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
