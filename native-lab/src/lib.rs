pub use image::{Frame, RgbaImage, open as read_png};
use manga_core::{Book, Page, Panel, Project};
use std::{collections::HashMap, path::Path};
use tiny_skia::{
    Color, FillRule, FilterQuality, Paint, PathBuilder, Pattern, Pixmap, Rect, SpreadMode, Stroke,
    Transform,
};

pub struct Source {
    pub book: Book,
    files: HashMap<String, Pixmap>,
    asset_root: Option<std::path::PathBuf>,
    decals: std::cell::RefCell<stream::Lru<String>>,
    other_font: std::cell::RefCell<Option<(String, ab_glyph::FontVec)>>,
    glyphs: std::cell::RefCell<stream::Lru<(char, u32, String)>>,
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
            asset_root: None,
            decals: std::cell::RefCell::new(stream::Lru::new(12 * 1024 * 1024)),
            other_font: Default::default(),
        }
    }
    pub fn open_stream(dir: &Path) -> Result<Self, String> {
        let book = Project::open(dir, false)
            .and_then(|db| db.snapshot(None))
            .map_err(|e| e.to_string())?
            .book;
        Self::from_book(book).map(|s| s.with_assets(dir))
    }
    pub fn with_assets(mut self, dir: &Path) -> Self {
        self.asset_root = dir.join("assets").canonicalize().ok();
        self
    }
    pub fn from_book(book: Book) -> Result<Self, String> {
        book.validate().map_err(|e| e.to_string())?;
        if book.pages.is_empty() {
            return Err("工程还没有页面".into());
        }
        Ok(Self {
            book,
            files: Default::default(),
            glyphs: std::cell::RefCell::new(stream::Lru::new(2 * 1024 * 1024)),
            font: Default::default(),
            asset_root: None,
            decals: std::cell::RefCell::new(stream::Lru::new(12 * 1024 * 1024)),
            other_font: Default::default(),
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
}
pub mod bench;
pub mod letters;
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

pub mod editor;

pub mod paint;

pub use tiny_skia::Pixmap as Preview;

pub fn thumbnail(dir: &Path, name: &str, crop: Option<[f64; 4]>) -> Option<RgbaImage> {
    let base = dir.join("assets").canonicalize().ok()?;
    let image = stream::decode(&base, name)?;
    let raw = RgbaImage::from_raw(image.width(), image.height(), image.take())?;
    let mut img = image::DynamicImage::ImageRgba8(raw);
    if let Some([x, y, w, h]) = crop {
        let (sw, sh) = (img.width() as f64, img.height() as f64);
        img = img.crop_imm(
            (x * sw) as u32,
            (y * sh) as u32,
            ((w * sw) as u32).max(1),
            ((h * sh) as u32).max(1),
        );
    }
    Some(img.thumbnail(112, 144).to_rgba8())
}
mod art;
pub use art::{guide, reference};

pub mod media;
pub use media::dimensions as image_dimensions;
pub mod shapes;

pub fn original_png(dir: &Path, name: &str) -> Option<Vec<u8>> {
    let assets = dir.join("assets").canonicalize().ok()?;
    stream::decode(&assets, name)?.encode_png().ok()
}
