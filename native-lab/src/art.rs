use crate::{draw_frame, stream::decode};
use manga_core::Page;
use std::path::Path;
use tiny_skia::{Color, FilterQuality, Pixmap, PixmapPaint, Transform};
pub fn guide(page: &Page, w: u32, h: u32) -> Result<Vec<u8>, String> {
    let mut layer = Pixmap::new(w, h).ok_or("引导图大小无效")?;
    layer.fill(Color::WHITE);
    for frame in &page.panels {
        draw_frame(&mut layer, frame, None)
    }
    layer.encode_png().map_err(|e| e.to_string())
}
pub fn reference(
    dir: &Path,
    name: &str,
    v4: bool,
    bucket: fn(f64, f64) -> [u32; 2],
) -> Result<Vec<u8>, String> {
    let base = dir
        .join("assets")
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let img = decode(&base, name).ok_or("参考图加载失败")?;
    let (w, h) = (img.width() as f64, img.height() as f64);
    let [tw, th] = if v4 {
        if w / h < (2f64 / 3.).sqrt() {
            [1024, 1536]
        } else if w / h > 1.5f64.sqrt() {
            [1536, 1024]
        } else {
            [1472, 1472]
        }
    } else {
        bucket(w, h)
    };
    let mut target = Pixmap::new(tw, th).ok_or("参考图尺寸无效")?;
    if v4 {
        target.fill(Color::BLACK)
    }
    let (a, b) = (tw as f64 / w, th as f64 / h);
    let scale = if v4 { a.min(b) } else { a.max(b) };
    let matrix = Transform::from_row(
        scale as f32,
        0.,
        0.,
        scale as f32,
        ((tw as f64 - w * scale) / 2.) as f32,
        ((th as f64 - h * scale) / 2.) as f32,
    );
    target.draw_pixmap(
        0,
        0,
        img.as_ref(),
        &PixmapPaint {
            quality: FilterQuality::Bicubic,
            ..Default::default()
        },
        matrix,
        None,
    );
    target.encode_png().map_err(|e| e.to_string())
}
