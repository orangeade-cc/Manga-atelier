use resvg::{tiny_skia as svg_pixels, usvg};
use std::{
    fs,
    path::{Path, PathBuf},
};
use tiny_skia::Pixmap;
pub fn font_sample(name: &str, light: bool) -> Option<image::RgbaImage> {
    use ab_glyph::{Font, FontVec};
    let file = match name {
        "微软雅黑" => "msyh.ttc",
        "黑体" => "simhei.ttf",
        "楷体" => "simkai.ttf",
        "宋体" => "simsun.ttc",
        "Arial" => "arial.ttf",
        _ => "",
    };
    let path = if file.is_empty() {
        font_path(name)?
    } else {
        PathBuf::from(std::env::var_os("WINDIR")?)
            .join("Fonts")
            .join(file)
    };
    let font = FontVec::try_from_vec(fs::read(path).ok()?).ok()?;
    let mut img = image::RgbaImage::new(156, 48);
    let gray = if light { 243 } else { 31 };
    let fallback = if font.glyph_id('文').0 == 0 {
        std::env::var_os("WINDIR")
            .and_then(|root| fs::read(PathBuf::from(root).join("Fonts/msyh.ttc")).ok())
            .and_then(|bytes| FontVec::try_from_vec(bytes).ok())
    } else {
        None
    };
    for (i, ch) in "文字Aa".chars().enumerate() {
        let face = if font.glyph_id(ch).0 == 0 {
            fallback.as_ref().unwrap_or(&font)
        } else {
            &font
        };
        if let Some(g) = face.outline_glyph(face.glyph_id(ch).with_scale(42.)) {
            let bounds = g.px_bounds();
            g.draw(|x, y, a| {
                let px = x as i32 + (i * 38) as i32 + ((38. - bounds.width()) / 2.) as i32;
                let py = y as i32 + 39 + bounds.min.y as i32;
                if let Some(p) = img.get_pixel_mut_checked(px as u32, py as u32) {
                    *p = image::Rgba([gray, gray, gray, (a * 255.) as u8]);
                }
            });
        }
    }
    Some(img)
}
pub fn is_svg(p: &Path) -> bool {
    p.extension().is_some_and(|s| s.eq_ignore_ascii_case("svg"))
}
fn vector(file: &Path) -> Result<usvg::Tree, String> {
    let data = fs::read(file).map_err(|e| e.to_string())?;
    if data.len() > 16 * 1024 * 1024 {
        return Err("SVG 超过 16 MiB".into());
    }
    let mut options = usvg::Options::default();
    options.image_href_resolver.resolve_string = Box::new(|_, _| None);
    if data.windows(5).any(|s| s == b"<text")
        && let Some(root) = std::env::var_os("WINDIR")
    {
        let fonts = Path::new(&root).join("Fonts");
        options.font_family = "Microsoft YaHei".into();
        for file in ["msyh.ttc", "arial.ttf"] {
            if let Ok(data) = fs::read(fonts.join(file)) {
                options.fontdb_mut().load_font_data(data)
            }
        }
    }
    usvg::Tree::from_data(&data, &options).map_err(|e| e.to_string())
}
fn svg(file: &Path) -> Result<svg_pixels::Pixmap, String> {
    let tree = vector(file)?;
    let size = tree.size();
    let ratio = (2048. / size.width().max(size.height())).min(3.);
    let mut pix = svg_pixels::Pixmap::new(
        (ratio * size.width()).round().max(1.) as u32,
        (ratio * size.height()).round().max(1.) as u32,
    )
    .ok_or("SVG 尺寸无效")?;
    resvg::render(
        &tree,
        svg_pixels::Transform::from_scale(ratio, ratio),
        &mut pix.as_mut(),
    );
    Ok(pix)
}
pub fn dimensions(path: &Path) -> Result<(u32, u32), String> {
    if is_svg(path) {
        let s = vector(path)?.size().to_int_size();
        Ok((s.width(), s.height()))
    } else {
        image::image_dimensions(path).map_err(|e| e.to_string())
    }
}
pub fn image_data(path: &Path) -> Result<Vec<u8>, String> {
    if is_svg(path) {
        let img = svg(path)?;
        let size = tiny_skia::IntSize::from_wh(img.width(), img.height()).ok_or("尺寸无效")?;
        Pixmap::from_vec(img.take(), size)
            .ok_or("SVG 转换失败")?
            .encode_png()
            .map_err(|e| e.to_string())
    } else {
        fs::read(path).map_err(|e| e.to_string())
    }
}
pub(crate) fn raster(path: &Path) -> Option<Pixmap> {
    let img = svg(path).ok()?;
    let size = tiny_skia::IntSize::from_wh(img.width(), img.height())?;
    Pixmap::from_vec(img.take(), size)
}
pub fn local_root() -> Result<PathBuf, String> {
    std::env::var_os("LOCALAPPDATA")
        .map(|v| PathBuf::from(v).join("Manga Atelier"))
        .ok_or_else(|| "没有本地用户目录".into())
}
pub fn font_names() -> Vec<String> {
    let mut names = vec![];
    if let Ok(root) = local_root()
        && let Ok(dir) = fs::read_dir(root.join("Fonts"))
    {
        for f in dir.flatten() {
            let p = f.path();
            if p.extension().is_some_and(|e| e == "font")
                && let Some(name) = p.file_stem().and_then(|s| s.to_str())
            {
                names.push(name.to_string())
            }
        }
    }
    names.sort();
    names
}
pub fn font_path(name: &str) -> Option<PathBuf> {
    if name.is_empty()
        || name.contains(['/', '\\', ':', '?', '*', '<', '>', '|', '"'])
        || name.len() > 170
    {
        return None;
    }
    Some(
        local_root()
            .ok()?
            .join("Fonts")
            .join(format!("{name}.font")),
    )
}
pub fn install_font(name: &str, bytes: Vec<u8>) -> Result<(), String> {
    if bytes.len() > 32 * 1024 * 1024 || ab_glyph::FontRef::try_from_slice(&bytes).is_err() {
        return Err("仅支持可读取的 TTF / OTF 字体，最大 32 MiB".into());
    }
    let path = font_path(name).ok_or("字体名称无效")?;
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    if path.exists() && fs::read(&path).ok().as_ref() != Some(&bytes) {
        return Err("已有同名字体，请修改文件名".into());
    }
    fs::write(path, bytes).map_err(|e| e.to_string())
}
fn crop_image(path: &Path, crop: Option<[f64; 4]>) -> Option<image::DynamicImage> {
    let base = path.parent()?.canonicalize().ok()?;
    let pix = crate::stream::decode(&base, path.file_name()?.to_str()?)?;
    let mut raw = image::RgbaImage::from_raw(pix.width(), pix.height(), pix.take())?;
    for px in raw.pixels_mut() {
        if px[3] != 0 && px[3] != 255 {
            for k in 0..3 {
                px[k] = ((px[k] as u32 * 255) / px[3] as u32).min(255) as u8
            }
        }
    }
    let mut img = image::DynamicImage::ImageRgba8(raw);
    if let Some([x, y, w, h]) = crop {
        let (a, b) = (img.width() as f64, img.height() as f64);
        img = img.crop_imm(
            (a * x) as u32,
            (b * y) as u32,
            ((a * w) as u32).max(1),
            ((b * h) as u32).max(1),
        )
    }
    Some(img)
}
pub fn thumbnail(path: &Path, crop: Option<[f64; 4]>) -> Option<image::RgbaImage> {
    Some(crop_image(path, crop)?.thumbnail(280, 360).to_rgba8())
}
pub fn crop_data(path: &Path, crop: Option<[f64; 4]>) -> Result<(Vec<u8>, (u32, u32)), String> {
    if crop.is_none() {
        return Ok((image_data(path)?, dimensions(path)?));
    }
    let img = crop_image(path, crop).ok_or("无法加载图片")?;
    let mut buf = std::io::Cursor::new(Vec::new());
    img.write_to(&mut buf, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok((buf.into_inner(), (img.width(), img.height())))
}

pub type Geometry = Vec<(u8, Vec<[f64; 2]>)>;
pub fn layout_preview(panels: &Geometry) -> Vec<u8> {
    use tiny_skia::{Color, FillRule, PathBuilder, Stroke, Transform};
    let mut pix = Pixmap::new(152, 218).unwrap();
    pix.fill(Color::WHITE);
    for (i, (width, points)) in panels.iter().enumerate() {
        let mut builder = PathBuilder::new();
        for (n, pt) in points.iter().enumerate() {
            let x = pt[0] as f32 * 152.;
            let y = pt[1] as f32 * 218.;
            if n == 0 {
                builder.move_to(x, y)
            } else {
                builder.line_to(x, y)
            }
        }
        builder.close();
        if let Some(path) = builder.finish() {
            let color = if i == 0 {
                Color::from_rgba8(171, 202, 246, 255)
            } else {
                Color::from_rgba8(220, 228, 238, 255)
            };
            pix.fill_path(
                &path,
                &crate::ink(color),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
            if *width > 0 {
                pix.stroke_path(
                    &path,
                    &crate::ink(Color::from_rgba8(63, 77, 98, 255)),
                    &Stroke {
                        width: 1.8,
                        ..Default::default()
                    },
                    Transform::identity(),
                    None,
                )
            }
        }
    }
    pix.take()
}
pub fn cover(path: &Path) -> Option<Vec<u8>> {
    let img =
        crop_image(path, None)?.resize_to_fill(144, 144, image::imageops::FilterType::Triangle);
    let mut buf = std::io::Cursor::new(Vec::new());
    img.write_to(&mut buf, image::ImageFormat::Png).ok()?;
    Some(buf.into_inner())
}
pub fn queue_thumb(path: &Path) -> Option<image::RgbaImage> {
    Some(
        crop_image(path, None)?
            .resize_to_fill(104, 104, image::imageops::FilterType::Triangle)
            .to_rgba8(),
    )
}
#[cfg(test)]
mod tests {
    #[test]
    fn svg_transparency() {
        let Some(dir) = std::env::var_os("LAB_SVG_TEST") else {
            return;
        };
        let file = std::path::Path::new(&dir).join("badge.svg");
        std::fs::write(&file,r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 60 40"><rect width="20" height="40" fill="red"/></svg>"#).unwrap();
        let pix = super::raster(&file).unwrap();
        assert_eq!(&pix.data()[..4], &[255, 0, 0, 255]);
        assert_eq!(pix.data().last(), Some(&0));
    }
}
