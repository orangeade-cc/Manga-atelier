#![windows_subsystem = "windows"]
use atelier_native_lab::{editor::Editor, letters::default_style, scene::*, stream::Stream};
use cpui::{App, Color, Font, Frame, Key, Options, Rect, Shortcut, Sizing, Ui};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
const WIDTH: f32 = 304.;
struct Window {
    ed: Editor,
    cache: Stream,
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
        if ed.view.overview {
            ui.text("全书总览").muted();
            self.input = false;
            return;
        }
        ui.row().w_fill().items_center().gap(6).children(|ui| {
            ui.text("对白与文字").w_fill();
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
        for group in list.chunks(6).take(3) {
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
        let key = |k| ui.key_pressed(k);
        let save = ui.shortcut_pressed(Shortcut::command('s'));
        if !self.input {
            let n = self.ed.source.book.pages.len();
            for (k, act) in [
                (Key::Left, Action::Move(-1)),
                (Key::Right, Action::Move(1)),
                (Key::PageUp, Action::Move(-1)),
                (Key::PageDown, Action::Move(1)),
                (Key::Home, Action::Goto(0)),
                (Key::End, Action::Goto(n - 1)),
                (Key::Up, Action::Zoom(1.15)),
                (Key::Down, Action::Zoom(1. / 1.15)),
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
            if let Some((x, y)) = ui.pointer() {
                if hit.pressed() {
                    if !self.ed.held() {
                        self.ed.grab(x, y);
                    }
                    self.ed.motion(x, y);
                } else if self.ed.held() {
                    self.ed.motion(x, y);
                    self.ed.end_drag();
                } else if hit.clicked() {
                    if !self.ed.grab(x, y) {
                        self.ed.select_at(x, y);
                    }
                    self.ed.end_drag();
                }
            } else if self.ed.held() {
                self.ed.end_drag()
            }
            ui.column()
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
        let pending = self.cache.poll(&self.ed.source, &mut self.ed.view);
        self.ed.publish(activate);
        if self.ed.generation != epoch {
            self.discard = false;
            ui.request_repaint()
        }
        if pending {
            ui.request_repaint_after(Duration::from_millis(8))
        }
        if self.ed.dirty() {
            ui.request_repaint_after(Duration::from_secs(1))
        }
    }
    fn close_requested(&mut self, _: cpui::Window) -> bool {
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
                        if let Some(img) = self.cache.get(*i, *small) {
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
    let options = Options::new("Manga Atelier  /  CPUI · 嵌字")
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
        ctx.input.pointer = Some((968., 236.));
        ctx.input.down = true;
        ctx.input.pressed = true;
        ctx.frame(&mut screen, &mut app);
        ctx.input.down = false;
        ctx.input.released = true;
        ctx.frame(&mut screen, &mut app);
        ctx.input.text.push_str("雪");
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
