use crate::{Source, draw_frame, ink, stream::decode};
use manga_core::{Page, ReviewState, Stroke};
use serde_json::{Value, json};
use std::{fs, path::Path};
use tiny_skia::{
    BlendMode, Color, FillRule, LineCap, LineJoin, PathBuilder, Pixmap, PixmapPaint, Transform,
};

// Same sorted JSON, JS numbers and UTF-16 hash as ui/src/workspace.ts.
pub fn stamp(p: &Page) -> String {
    let mut v = json!([
        p.width,
        p.height,
        p.grid.unwrap_or(14),
        p.mask,
        p.ink,
        p.bubbles
    ]);
    let a = v.as_array_mut().unwrap();
    if !p.stack.is_empty() {
        a.push(json!(p.stack))
    }
    let frames = if p.whole {
        p.full.as_slice()
    } else {
        p.panels.as_slice()
    };
    a.push(Value::Array(
        frames
            .iter()
            .map(|f| {
                json!([
                    f.image,
                    f.crop,
                    f.framing,
                    f.rect,
                    (!f.polygon.is_empty()).then_some(&f.polygon),
                    f.border
                ])
            })
            .collect(),
    ));
    fn normalize(v: &mut Value) {
        match v {
            Value::Array(a) => a.iter_mut().for_each(normalize),
            Value::Object(o) => o.values_mut().for_each(normalize),
            Value::Number(n) if n.is_f64() && n.as_f64().unwrap().fract() == 0. => {
                *v = json!(n.as_f64().unwrap() as i64)
            }
            _ => {}
        }
    }
    normalize(&mut v);
    let s = v.to_string();
    let mut hash = 0i32;
    let mut count = 0;
    for u in s.encode_utf16() {
        count += 1;
        hash = hash.wrapping_mul(31).wrapping_add(u as i32)
    }
    format!("{count}-{hash}")
}
pub fn status(p: &Page) -> Option<ReviewState> {
    let r = p.review.as_ref()?;
    (r.state == ReviewState::Rework || r.stamp == stamp(p)).then(|| r.state.clone())
}
fn raster(w: u32, h: u32, page_width: u32, strokes: &[Stroke]) -> Pixmap {
    let mut out = Pixmap::new(w, h).unwrap();
    for s in strokes {
        let rgb = s
            .color
            .as_ref()
            .and_then(|c| u32::from_str_radix(c.trim_start_matches('#'), 16).ok())
            .unwrap_or(0);
        let mut pen = ink(Color::from_rgba8(
            (rgb >> 16) as u8,
            (rgb >> 8) as u8,
            rgb as u8,
            255,
        ));
        if s.erase {
            pen.blend_mode = BlendMode::Clear;
        }
        let width = (s.size as f32 * w as f32 / page_width as f32).max(0.5);
        let mut path = PathBuilder::new();
        for (i, [x, y]) in s.points.iter().enumerate() {
            let x = *x as f32 * w as f32;
            let y = *y as f32 * h as f32;
            if i == 0 {
                if let Some(dot) = PathBuilder::from_circle(x, y, width / 2.) {
                    out.fill_path(&dot, &pen, FillRule::Winding, Transform::identity(), None)
                }
                path.move_to(x, y)
            } else {
                path.line_to(x, y)
            }
        }
        if let Some(path) = path.finish() {
            out.stroke_path(
                &path,
                &pen,
                &tiny_skia::Stroke {
                    width,
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Round,
                    ..Default::default()
                },
                Transform::identity(),
                None,
            )
        }
    }
    out
}
pub fn draw_ink(pix: &mut Pixmap, p: &Page) {
    if !p.ink.is_empty() {
        let strokes = raster(pix.width(), pix.height(), p.width, &p.ink);
        pix.draw_pixmap(
            0,
            0,
            strokes.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }
}
pub fn mosaic(pix: &mut Pixmap, p: &Page) {
    if p.mask.is_empty() {
        return;
    }
    let (w, h) = (pix.width(), pix.height());
    let mask = raster(w, h, p.width, &p.mask);
    let n = (p.grid.unwrap_or(14) as f32 * w as f32 / p.width as f32)
        .round()
        .max(1.) as u32;
    for y in (0..h).step_by(n as usize) {
        for x in (0..w).step_by(n as usize) {
            let indices = || {
                (y..(y + n).min(h))
                    .flat_map(|j| (x..(x + n).min(w)).map(move |i| ((j * w + i) * 4) as usize))
            };
            let covered = |i: &usize| mask.data()[*i + 3] > 0;
            if !indices().any(|i| covered(&i)) {
                continue;
            }
            let mut total = [0u64; 3];
            let mut count = 0;
            for i in indices() {
                for (k, c) in total.iter_mut().enumerate() {
                    *c += pix.data()[i + k] as u64
                }
                count += 1
            }
            let avg = total.map(|c| (c / count) as u8);
            for i in indices().filter(covered) {
                pix.data_mut()[i..i + 3].copy_from_slice(&avg)
            }
        }
    }
}
pub fn filename(i: usize, p: &Page) -> String {
    let title: String = p
        .title
        .chars()
        .take(64)
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    format!("{:03}_{}.png", i + 1, title.trim())
}
pub fn preflight(src: &Source, ids: &[usize], dir: &Path) -> Result<(), String> {
    let mut errors = Vec::new();
    let root = dir
        .join("assets")
        .canonicalize()
        .map_err(|e| e.to_string())?;
    for &i in ids {
        let p = src.page(i);
        let frames = if p.whole {
            p.full.as_slice()
        } else {
            p.panels.as_slice()
        };
        let reason = if u64::from(p.width) * u64::from(p.height) > 32_000_000 {
            "画布超过 3200 万像素"
        } else if p
            .bubbles
            .iter()
            .filter(|b| !b.hidden)
            .filter_map(|b| b.sticker.as_ref())
            .any(|name| decode(&root, name).is_none())
        {
            "贴图缺失或不支持"
        } else if frames.iter().any(|f| {
            f.image.as_ref().is_none_or(|name| {
                let file = root.join(name);
                !file.is_file()
                    || file.canonicalize().ok().as_deref().and_then(Path::parent)
                        != Some(root.as_path())
            })
        }) {
            "缺图"
        } else {
            continue;
        };
        errors.push(format!("P{} {reason}", i + 1))
    }
    if !errors.is_empty() {
        return Err(errors.join(" · "));
    }
    Ok(())
}
pub fn export(src: &Source, i: usize, number: usize, dir: &Path, out: &Path) -> Result<(), String> {
    let p = src.page(i);
    preflight(src, &[i], dir)?;
    let mut pix = render(src, i, number, dir)?;
    for sub in ["原稿", "打码稿"] {
        if sub == "打码稿" {
            mosaic(&mut pix, p)
        }
        let folder = out.join(sub);
        fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        pix.save_png(folder.join(filename(number, p)))
            .map_err(|e| e.to_string())?
    }
    Ok(())
}

pub fn render(src: &Source, i: usize, number: usize, dir: &Path) -> Result<Pixmap, String> {
    let p = src.page(i);
    if u64::from(p.width) * u64::from(p.height) > 32_000_000 {
        return Err("图片过大".into());
    }
    let mut pix = Pixmap::new(p.width, p.height).ok_or("无效画布")?;
    pix.fill(Color::WHITE);
    let assets = dir
        .join("assets")
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let frames = if p.whole {
        p.full.as_slice()
    } else {
        p.panels.as_slice()
    };
    for f in frames {
        let img = f
            .image
            .as_ref()
            .and_then(|n| decode(&assets, n))
            .ok_or_else(|| format!("第 {} 页 {} 缺图", number + 1, f.id))?;
        draw_frame(&mut pix, f, Some(&img));
    }
    draw_ink(&mut pix, p);
    src.lettering(i, &mut pix);
    Ok(pix)
}
pub fn loose(path: &Path, p: &Page, limit: u32) -> Result<Pixmap, String> {
    let root = path
        .parent()
        .ok_or("无目录")?
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let mut pix = decode(
        &root,
        path.file_name()
            .and_then(|v| v.to_str())
            .ok_or("文件名无效")?,
    )
    .ok_or("图片解码失败")?;
    if pix.width() > limit {
        let scale = limit as f32 / pix.width() as f32;
        let mut small = Pixmap::new(limit, (pix.height() as f32 * scale).round().max(1.) as u32)
            .ok_or("图片尺寸无效")?;
        small.draw_pixmap(
            0,
            0,
            pix.as_ref(),
            &PixmapPaint {
                quality: tiny_skia::FilterQuality::Bilinear,
                ..Default::default()
            },
            Transform::from_scale(scale, scale),
            None,
        );
        pix = small;
    }
    mosaic(&mut pix, p);
    Ok(pix)
}
pub fn save_local(
    path: &Path,
    p: &Page,
    version: &str,
    output: Option<&Path>,
) -> Result<String, String> {
    use manga_core::photo;
    if photo::version(path)? != version {
        return Err("原图已在外部修改".into());
    }
    let pix = loose(path, p, u32::MAX)?;
    if let Some(dir) = output {
        let png = pix.encode_png().map_err(|e| e.to_string())?;
        return photo::save_copy(
            dir,
            path.file_name()
                .and_then(|v| v.to_str())
                .ok_or("文件名无效")?,
            &png,
        );
    }
    if crate::media::is_svg(path) {
        return Err("SVG 请用保存全部修改另存 PNG".into());
    }
    let bytes = if photo::ext(path) == "png" {
        pix.encode_png().map_err(|e| e.to_string())?
    } else {
        let mut bytes = std::io::Cursor::new(Vec::new());
        let fmt = image::ImageFormat::from_path(path).map_err(|e| e.to_string())?;
        let mut raw =
            image::RgbaImage::from_raw(pix.width(), pix.height(), pix.take()).ok_or("图片无效")?;
        for pixel in raw.pixels_mut() {
            let a = pixel[3];
            if a != 0 && a != 255 {
                for k in 0..3 {
                    pixel[k] = (pixel[k] as u32 * 255 / a as u32).min(255) as u8
                }
            }
        }
        image::DynamicImage::ImageRgba8(raw)
            .write_to(&mut bytes, fmt)
            .map_err(|e| e.to_string())?;
        bytes.into_inner()
    };
    photo::replace(path, version, &bytes)
}
