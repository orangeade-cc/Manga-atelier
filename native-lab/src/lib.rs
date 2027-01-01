pub use image::{Frame, RgbaImage};
use manga_core::{Book, Page, Panel, Project, Shape};
use std::{collections::HashMap, path::Path};
use tiny_skia::{
    Color, FillRule, FilterQuality, Paint, PathBuilder, Pattern, Pixmap, Rect, SpreadMode, Stroke,
    Transform,
};

pub struct Source {
    pub book: Book,
    files: HashMap<String, Pixmap>,
    glyphs: std::cell::RefCell<stream::Lru<(char, u32)>>,
    font: std::sync::OnceLock<ab_glyph::FontVec>,
}
fn ink(color: Color) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color(color);
    paint
}
fn draw_frame(dst: &mut Pixmap, p: &Panel, image: Option<&Pixmap>) {
    let [x, y, w, h] = p.rect.map(|n| n as f32);
    let (x, w) = (x * dst.width() as f32, w * dst.width() as f32);
    let (y, h) = (y * dst.height() as f32, h * dst.height() as f32);
    let path = if p.polygon.is_empty() {
        PathBuilder::from_rect(Rect::from_xywh(x, y, w, h).unwrap())
    } else {
        let mut pb = PathBuilder::new();
        for (i, &[a, b]) in p.polygon.iter().enumerate() {
            let (u, v) = (x + w * a as f32, y + h * b as f32);
            if i == 0 {
                pb.move_to(u, v)
            } else {
                pb.line_to(u, v)
            }
        }
        pb.close();
        pb.finish().unwrap()
    };
    let mut paint = ink(Color::from_rgba8(232, 236, 242, 255));
    if let Some(src) = image {
        let [a, b, c, d] = p.crop.unwrap_or([0., 0., 1., 1.]).map(|n| n as f32);
        let [z, u, v] = p.framing.unwrap_or([1., 0.5, 0.5]).map(|n| n as f32);
        let (sw, sh) = (src.width() as f32, src.height() as f32);
        let k = z * (w / (sw * c)).max(h / (sh * d));
        let matrix = Transform::from_row(
            k,
            0.,
            0.,
            k,
            x - k * sw * a + (w - k * sw * c) * u,
            y - k * sh * b + (h - k * sh * d) * v,
        );
        paint.shader = Pattern::new(
            src.as_ref(),
            SpreadMode::Pad,
            FilterQuality::Bilinear,
            1.,
            matrix,
        );
    }
    dst.fill_path(
        &path,
        &paint,
        FillRule::Winding,
        Transform::identity(),
        None,
    );
    if p.border != Some(0) {
        dst.stroke_path(
            &path,
            &ink(Color::BLACK),
            &Stroke {
                width: p.border.unwrap_or(3) as f32 * dst.width() as f32 / 832.,
                ..Default::default()
            },
            Transform::identity(),
            None,
        );
    }
}
impl Source {
    pub fn open(dir: &Path) -> Self {
        let book = Project::open(dir, false)
            .unwrap()
            .snapshot(None)
            .unwrap()
            .book;
        book.validate().unwrap();
        assert!(!book.pages.is_empty());
        let mut files = HashMap::new();
        for p in &book.pages {
            for name in p
                .panels
                .iter()
                .chain(p.full.iter())
                .filter_map(|f| f.image.as_ref())
            {
                if files.contains_key(name) {
                    continue;
                }
                assert!(
                    files.len() < 12,
                    "This lab uses the supplied 60-page fixture only"
                );
                let img = image::open(dir.join("assets").join(name))
                    .unwrap()
                    .into_rgba8();
                let size = tiny_skia::IntSize::from_wh(img.width(), img.height()).unwrap();
                files.insert(
                    name.clone(),
                    Pixmap::from_vec(img.into_raw(), size).unwrap(),
                );
            }
        }
        Self {
            book,
            files,
            glyphs: std::cell::RefCell::new(stream::Lru::new(2 * 1024 * 1024)),
            font: Default::default(),
        }
    }
    pub fn open_stream(dir: &Path) -> Result<Self, String> {
        let book = Project::open(dir, false)
            .and_then(|db| db.snapshot(None))
            .map_err(|e| e.to_string())?
            .book;
        book.validate().map_err(|e| e.to_string())?;
        if book.pages.is_empty() {
            return Err("工程还没有页面".into());
        }
        Ok(Self {
            book,
            files: Default::default(),
            glyphs: std::cell::RefCell::new(stream::Lru::new(2 * 1024 * 1024)),
            font: Default::default(),
        })
    }
    fn font(&self) -> &ab_glyph::FontVec {
        self.font.get_or_init(|| {
            let root = Path::new(&std::env::var("WINDIR").unwrap()).join("Fonts");
            ["msyh.ttc", "msyh.ttf", "simsun.ttc"]
                .iter()
                .find_map(|name| {
                    ab_glyph::FontVec::try_from_vec(std::fs::read(root.join(name)).ok()?).ok()
                })
                .expect("Microsoft YaHei or SimSun required")
        })
    }
    pub fn page(&self, i: usize) -> &Page {
        &self.book.pages[i]
    }
    pub fn render(&self, i: usize, small: bool) -> RgbaImage {
        let p = self.page(i);
        let w = if small { 160 } else { p.width };
        let s = w as f32 / p.width as f32;
        let h = (p.height as f32 * s).round() as u32;
        let mut pix = Pixmap::new(w, h).unwrap();
        pix.fill(Color::WHITE);
        if let Some(full) = p.full.as_ref().filter(|_| p.whole) {
            draw_frame(
                &mut pix,
                full,
                full.image.as_ref().and_then(|n| self.files.get(n)),
            )
        } else {
            for f in &p.panels {
                draw_frame(
                    &mut pix,
                    f,
                    f.image.as_ref().and_then(|n| self.files.get(n)),
                )
            }
        }
        self.lettering(i, &mut pix);
        RgbaImage::from_raw(w, h, pix.take()).unwrap()
    }
    fn lettering(&self, i: usize, pix: &mut Pixmap) {
        let p = self.page(i);
        let (w, h) = (pix.width(), pix.height());
        let s = w as f32 / p.width as f32;
        for b in p.bubbles.iter().filter(|b| !b.hidden) {
            let Some(st) = b.style.as_ref() else { continue };
            let (cx, cy) = (b.center[0] as f32 * w as f32, b.center[1] as f32 * h as f32);
            let fs = st.size as f32 * s;
            let n = b.text.chars().count() as f32;
            let long = (n * 0.58 + 0.9) * fs;
            let (rx, ry) = if st.horizontal {
                (long, 1.34 * fs)
            } else {
                (1.34 * fs, long)
            };
            if !matches!(st.shape, Shape::Text) {
                let stroke = Stroke {
                    width: 1.6 * s,
                    ..Default::default()
                };
                if st.tail {
                    let mut path = PathBuilder::new();
                    path.move_to(cx - 0.4 * fs, cy);
                    path.line_to(b.tail[0] as f32 * w as f32, b.tail[1] as f32 * h as f32);
                    path.line_to(cx + 0.4 * fs, cy);
                    path.close();
                    let path = path.finish().unwrap();
                    pix.fill_path(
                        &path,
                        &ink(Color::WHITE),
                        FillRule::Winding,
                        Transform::identity(),
                        None,
                    );
                    pix.stroke_path(
                        &path,
                        &ink(Color::BLACK),
                        &stroke,
                        Transform::identity(),
                        None,
                    );
                }
                let ellipse = PathBuilder::from_oval(
                    Rect::from_xywh(cx - rx, cy - ry, 2. * rx, 2. * ry).unwrap(),
                )
                .unwrap();
                pix.fill_path(
                    &ellipse,
                    &ink(Color::WHITE),
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
                pix.stroke_path(
                    &ellipse,
                    &ink(Color::BLACK),
                    &stroke,
                    Transform::identity(),
                    None,
                );
            }
            for (j, ch) in b.text.chars().enumerate() {
                use ab_glyph::Font;
                let key = (ch, fs.to_bits());
                let mut cache = self.glyphs.borrow_mut();
                if !cache.touch(&key) {
                    let Some(glyph) = self
                        .font()
                        .outline_glyph(self.font().glyph_id(ch).with_scale((fs * 1.3).min(600.)))
                    else {
                        continue;
                    };
                    let bounds = glyph.px_bounds();
                    let Some(mut mask) = Pixmap::new(bounds.width() as u32, bounds.height() as u32)
                    else {
                        continue;
                    };
                    let stride = mask.width() as usize;
                    glyph.draw(|x, y, c| {
                        mask.data_mut()[(y as usize * stride + x as usize) * 4 + 3] =
                            (c * 255.) as u8
                    });
                    cache.put(key, mask);
                }
                let Some(m) = cache.pixels.get(&key) else {
                    continue;
                };
                let step = (j as f32 - (n - 1.) * 0.5) * fs * 1.07;
                let x = (cx - m.width() as f32 * 0.5 + if st.horizontal { step } else { 0. })
                    .round() as i32;
                let y = (cy - m.height() as f32 * 0.5 + if st.horizontal { 0. } else { step })
                    .round() as i32;
                for (at, pixel) in m.data().as_chunks::<4>().0.iter().enumerate() {
                    let a = pixel[3];
                    if a == 0 {
                        continue;
                    }
                    let dx = at % m.width() as usize;
                    let dy = at / m.width() as usize;
                    let (u, v) = (x + dx as i32, y + dy as i32);
                    if u >= 0 && v >= 0 && u < w as i32 && v < h as i32 {
                        let off = (v as usize * w as usize + u as usize) * 4;
                        for c in &mut pix.data_mut()[off..off + 3] {
                            *c = ((*c as u16 * (255 - a) as u16) / 255) as u8;
                        }
                    }
                }
            }
        }
    }
}
pub mod bench;
pub mod scene;
pub mod stream;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{Action, Cache, View};

    #[test]
    fn preview_demo_edit_is_transient() {
        let Some(path) = std::env::var_os("LAB_DEMO") else {
            return;
        };
        let path = Path::new(&path);
        let mut src = Source::open(path);
        assert_eq!(src.book.pages.len(), 60);
        let mut v = View::default();
        v.layout(&src, 1200., 760., "test");
        let old = src.page(1).bubbles[0].center;
        let x = 543. + (old[0] as f32 - 0.5) * 676. * 832. / 1216.;
        let y = 68. + old[1] as f32 * 676.;
        v.begin(&src, x, y);
        assert!(v.held());
        v.move_to(&mut src, x + 21., y + 11.);
        v.release();
        assert_ne!(src.page(1).bubbles[0].center, old);
        assert_eq!(
            Project::open(path, false)
                .unwrap()
                .snapshot(None)
                .unwrap()
                .book
                .pages[1]
                .bubbles[0]
                .center,
            old
        );
        assert_eq!(v.dirty, Some(1));
        assert_eq!(src.render(1, false).dimensions(), (832, 1216));
        assert_eq!(src.render(6, true).width(), 160);
    }

    #[test]
    fn navigating() {
        let mut v = View::default();
        v.apply(Action::Move(-20), 60);
        assert_eq!(v.index, 0);
        v.apply(Action::Grid, 60);
        v.apply(Action::Move(1), 60);
        assert_eq!(v.grid_start, 12);
        v.apply(Action::Goto(24), 60);
        assert!(!v.overview);
        v.apply(Action::Zoom(2.), 60);
        assert_eq!(v.zoom, 2.);
        v.apply(Action::Fit, 60);
        assert_eq!(v.zoom, 1.);
        assert!(Cache::<RgbaImage>::default().map.is_empty());
    }
}
