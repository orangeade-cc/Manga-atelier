#![windows_subsystem = "windows"]
use atelier_native_lab::{
    RgbaImage, Source,
    bench::{Bench, args},
    scene::*,
};
use cpui::{App, Color, Font, Frame, Key, Options, Rect, Sizing, Ui};

struct Viewer {
    source: Source,
    v: View,
    cache: Cache<RgbaImage>,
    bench: Bench,
    last: Option<std::time::Duration>,
}
fn rect(b: Box2) -> Rect {
    Rect::new(b.0, b.1, b.2, b.3)
}
impl App for Viewer {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let (w, h) = ui.window_size();
        let n = self.source.book.pages.len();
        if self.last != Some(ui.elapsed()) {
            self.last = Some(ui.elapsed());
            self.bench
                .advance(&mut self.v, &mut self.source, w, h, ui.scale_factor());
            if self.bench.done {
                ui.quit();
                return;
            }
            if !self.bench.active() {
                for (key, cmd) in [
                    (Key::Left, Action::Move(-1)),
                    (Key::Right, Action::Move(1)),
                    (Key::Up, Action::Zoom(1.15)),
                    (Key::Down, Action::Zoom(1. / 1.15)),
                    (Key::Enter, Action::Grid),
                ] {
                    if ui.key_pressed(key) {
                        self.v.apply(cmd, n)
                    }
                }
            }
        }
        let hit = ui
            .custom_area(0, Sizing::FILL, Sizing::FILL)
            .opaque()
            .response();
        if !self.bench.active()
            && let Some((x, y)) = ui.pointer()
        {
            if hit.pressed() {
                if !self.v.held() {
                    self.v.begin(&self.source, x, y)
                }
                self.v.move_to(&mut self.source, x, y);
            } else if self.v.held() {
                self.v.move_to(&mut self.source, x, y);
                self.v.release();
            } else if hit.clicked() {
                self.v.click(x, y, n);
                ui.request_repaint()
            }
        }
        self.v.layout(&self.source, w, h, "CPUI");
        self.cache.prepare(&self.source, &mut self.v, |im| im, drop);
        if self.bench.active() {
            ui.request_repaint()
        }
    }
    fn paint(&mut self, _tag: u32, f: &mut Frame<'_>, r: Rect) {
        f.rect(r, Color::hex(0xffffff));
        for op in &self.v.ops {
            match op {
                Op::Rect(b, c, k) => f.rounded(rect(*b), *k, Color::hex(*c)),
                Op::Text(x, y, s, c, t) => {
                    f.text(Font::ui(*s), (*x, *y + *s), t, Color::hex(*c), r);
                }
                Op::Pic(i, small, b, clip) => {
                    let img = &self.cache.map[&(*i, *small)];
                    f.pixels_scaled(rect(*b), img.width(), img.height(), img, rect(*clip));
                }
            }
        }
    }
}
fn main() -> Result<(), cpui::Error> {
    let (path, bench) = args();
    let source = Source::open(&path);
    if let Ok(path) = std::env::var("ATELIER_LAB_SNAPSHOT") {
        let mut ctx = cpui::Context::new(cpui::Theme::light());
        let mut screen = cpui::Offscreen::new(1200., 760., 1.5)?;
        let mut view = Viewer {
            source,
            bench,
            v: View::default(),
            cache: Cache::default(),
            last: None,
        };
        ctx.frame(&mut screen, &mut view);
        let snap = screen.snapshot();
        let pixels = snap
            .pixels
            .iter()
            .flat_map(|v| [(*v >> 16) as u8, (*v >> 8) as u8, *v as u8, 255])
            .collect();
        RgbaImage::from_raw(snap.width, snap.height, pixels)
            .unwrap()
            .save(path)
            .unwrap();
        return Ok(());
    }
    cpui::run(
        Options::new("Manga Atelier  /  CPUI").size(1200, 760),
        Viewer {
            source,
            bench,
            v: View::default(),
            cache: Cache::default(),
            last: None,
        },
    )
}
