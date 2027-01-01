use crate::Source;
use crate::scene::View;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
pub struct Bench {
    pub out: Option<PathBuf>,
    pub done: bool,
    start: Instant,
    last: Instant,
    n: usize,
    stamps: Vec<(String, f64, f64)>,
    pub caption: String,
}
pub fn args() -> (PathBuf, Bench) {
    let mut args = std::env::args_os().skip(1);
    let root = args.next().map(PathBuf::from).unwrap_or_else(|| {
        let bundled = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("sample");
        if bundled.exists() {
            bundled
        } else {
            PathBuf::from("sample")
        }
    });
    let out = args.next().map(PathBuf::from);
    let now = Instant::now();
    (
        root,
        Bench {
            out,
            done: false,
            start: now,
            last: now,
            n: 0,
            stamps: vec![],
            caption: "".into(),
        },
    )
}
impl Bench {
    pub fn active(&self) -> bool {
        self.out.is_some() && !self.done
    }
    // One update per display callback. The interval ends at the next callback,
    // so it covers drawing and any wait for the compositor, not GPU timestamps.
    pub fn advance(&mut self, v: &mut View, source: &mut Source, w: f32, h: f32, dpi: f32) {
        let Some(out) = &self.out else { return };
        if self.done {
            return;
        }
        let now = Instant::now();
        let elapsed = now.duration_since(self.start);
        if self.n == 0 && elapsed < Duration::from_millis(1800) {
            return;
        }
        if self.n != 0 {
            self.stamps.push((
                self.caption.clone(),
                elapsed.as_secs_f64() * 1000.,
                now.duration_since(self.last).as_secs_f64() * 1000.,
            ));
        }
        let total = source.book.pages.len();
        let i = self.n;
        self.caption = match i {
            0..=59 => {
                v.index = i % total;
                "turn"
            }
            60..=155 => {
                v.index = (54 + (i - 60) % 6) % total;
                "warm"
            }
            156..=335 => {
                v.index = 59 % total;
                v.zoom = 1. + 0.65 * ((i - 156) as f32 * std::f32::consts::PI / 60.).sin().abs();
                "zoom"
            }
            336..=455 => {
                v.zoom = 1.;
                v.overview = true;
                v.grid_start = ((i - 336) * 4) % (total.saturating_sub(12) + 1);
                "grid"
            }
            456..=575 => {
                v.overview = false;
                v.index = 1 % total;
                v.active = (i - 456) % 5;
                "select"
            }
            576..=623 => {
                let p = &mut source.book.pages[v.index];
                if let Some(b) = p.bubbles.first_mut() {
                    b.center[0] =
                        0.36 + 0.11 * ((i - 576) as f64 * std::f64::consts::PI / 24.).sin();
                    v.dirty = Some(v.index);
                }
                "bubble"
            }
            _ => {
                let mut csv = String::from("phase,elapsed_ms,interval_ms,width,height,scale\n");
                for (p, t, dt) in &self.stamps {
                    csv.push_str(&format!("{p},{t:.4},{dt:.4},{w},{h},{dpi}\n"));
                }
                use std::io::Write;
                std::fs::File::create_new(out)
                    .unwrap()
                    .write_all(csv.as_bytes())
                    .unwrap();
                self.done = true;
                return;
            }
        }
        .into();
        self.last = now;
        self.n += 1
    }
}
