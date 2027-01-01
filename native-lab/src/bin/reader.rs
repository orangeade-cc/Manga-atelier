#![windows_subsystem = "windows"]
use atelier_native_lab::{Source, scene::*, stream::Stream};
use cpui::{App, Color, Font, Frame, Key, Options, Rect, Sizing, Ui};

struct Viewer {
    source: Source,
    v: View,
    cache: Stream,
    walk: Option<Walk>,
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
            if self.walk.is_none() {
                for (key, cmd) in [
                    (Key::Left, Action::Move(-1)),
                    (Key::Right, Action::Move(1)),
                    (Key::Up, Action::Zoom(1.15)),
                    (Key::Down, Action::Zoom(1. / 1.15)),
                    (Key::Enter, Action::Grid),
                    (Key::PageUp, Action::Move(-1)),
                    (Key::PageDown, Action::Move(1)),
                    (Key::Home, Action::Goto(0)),
                    (Key::End, Action::Goto(n - 1)),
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
        if self.walk.is_none()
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
        self.v.layout(&self.source, w, h, "CPUI · 只读");
        let pending = self.cache.poll(&self.source, &mut self.v);
        if let Some(walk) = &mut self.walk
            && walk.tick(&mut self.v, &self.cache, n)
        {
            ui.quit();
            return;
        }
        if pending || self.walk.is_some() {
            ui.request_repaint_after(std::time::Duration::from_millis(8));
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
                    if let Some(img) = self.cache.get(*i, *small) {
                        f.pixels_scaled(
                            rect(*b),
                            img.width(),
                            img.height(),
                            img.data(),
                            rect(*clip),
                        );
                    } else {
                        f.rect_clipped(rect(*b), 0., Color::hex(0xf2f4f6), rect(*clip));
                    }
                    if self.cache.missing(*i) {
                        f.text(
                            Font::ui(12.),
                            (b.0 + 6., b.1 + 26.),
                            "素材缺失",
                            Color::hex(0xab3023),
                            rect(*clip),
                        );
                    }
                }
            }
        }
    }
}

use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
struct Walk {
    start: Instant,
    pause: Duration,
    ready: Option<Instant>,
    step: usize,
    hit: bool,
    rows: Vec<String>,
    output: PathBuf,
}
impl Walk {
    fn tick(&mut self, v: &mut View, cache: &Stream, count: usize) -> bool {
        let i = v.index;
        if self.ready.is_none() && cache.ready(i) {
            self.ready = Some(Instant::now());
            self.rows.push(format!(
                "{},{},{},{:.3},{},{},{},{}",
                self.step,
                i + 1,
                self.hit,
                self.start.elapsed().as_secs_f64() * 1000.,
                cache.cached_bytes(),
                cache.decodes,
                cache.discarded,
                cache.missing(i)
            ));
        }
        if self.ready.is_some_and(|t| t.elapsed() >= self.pause) {
            self.step += 1;
            let jump = [0, count - 1, count / 2, 1, count - 1, 0];
            if self.step >= count + jump.len() {
                use std::io::Write;
                let mut out = std::fs::File::create_new(&self.output).unwrap();
                writeln!(
                    out,
                    "step,page,warm,ready_ms,cache_bytes,decodes,discarded,missing"
                )
                .unwrap();
                writeln!(out, "{}", self.rows.join("\n")).unwrap();
                return true;
            }
            let k = if self.step < count {
                self.step
            } else {
                jump[self.step - count]
            };
            self.start = Instant::now();
            self.ready = None;
            self.hit = cache.ready(k);
            v.apply(Action::Goto(k), count);
        }
        false
    }
}
fn main() -> Result<(), cpui::Error> {
    let mut args = std::env::args_os().skip(1);
    let mut dir = args.next().map(PathBuf::from).unwrap_or_else(|| {
        let next = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("sample");
        if next.exists() {
            next
        } else {
            PathBuf::from("sample")
        }
    });
    if dir.is_file() {
        dir.pop();
    }
    let walk = args
        .next()
        .filter(|arg| arg == "--walk")
        .and_then(|_| args.next())
        .map(|out| Walk {
            pause: Duration::from_millis(
                std::env::var("LAB_PAUSE_MS")
                    .ok()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(190),
            ),
            start: Instant::now(),
            ready: None,
            step: 0,
            hit: false,
            rows: vec![],
            output: out.into(),
        });
    let source = Source::open_stream(&dir).expect("打开只读工程失败");
    let mut v = View::default();
    v.apply(Action::Goto(0), source.book.pages.len());
    cpui::run(
        Options::new("Manga Atelier  /  CPUI Reader").size(1200, 760),
        Viewer {
            source,
            v,
            cache: Stream::new(&dir),
            walk,
            last: None,
        },
    )
}
