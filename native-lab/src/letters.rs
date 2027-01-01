use crate::{Source, ink};
use manga_core::{Bubble, Lettering, Page, Shape};
use tiny_skia::{Color, FillRule, PathBuilder, Pixmap, Rect, Stroke, Transform};

pub fn default_style() -> Lettering {
    Lettering {
        font: None,
        bold: None,
        italic: None,
        underline: None,
        outline: None,
        stroke: None,
        wrap: Some(9),
        size: 18,
        horizontal: false,
        shape: Shape::Oval,
        color: "#111111".into(),
        fill: "#ffffff".into(),
        tail: true,
        rotation: 0,
    }
}

fn lines(text: &str, limit: usize) -> Vec<Vec<char>> {
    let mut rows = Vec::new();
    for part in text.split('\n') {
        let mut row = vec![];
        for c in part.chars().filter(|&c| c != '\r') {
            if row.len() >= limit && !"，。！？、：；…,.!?）】」』”.’".contains(c)
            {
                let last = if row.len() > 1 && "（【「『“‘".contains(*row.last().unwrap()) {
                    row.pop()
                } else {
                    None
                };
                rows.push(std::mem::take(&mut row));
                row.extend(last);
            }
            row.push(c);
        }
        rows.push(row)
    }
    rows
}
fn color(s: &str, default: Color) -> Color {
    let Ok(n) = u32::from_str_radix(s.trim_start_matches('#'), 16) else {
        return default;
    };
    Color::from_rgba8((n >> 16) as u8, (n >> 8) as u8, n as u8, 255)
}
pub struct Layout {
    pub rx: f32,
    pub ry: f32,
    fs: f32,
    rows: Vec<Vec<char>>,
    horizontal: bool,
}
impl Layout {
    pub fn new(b: &Bubble) -> Self {
        let st = b.style.as_ref();
        let rows = lines(&b.text, st.and_then(|v| v.wrap).unwrap_or(9) as usize);
        let fs = st.map_or(18., |s| s.size as f32);
        let horizontal = st.is_some_and(|s| s.horizontal);
        if b.sticker.is_some() {
            return Self {
                rx: fs / 2.,
                ry: fs / (2. * b.ratio.unwrap_or(1.) as f32),
                fs,
                rows,
                horizontal,
            };
        }
        let n = rows.iter().map(Vec::len).max().unwrap_or(1).max(1) as f32;
        let long = (n * 0.56 + 0.9) * fs;
        let short = (rows.len() as f32 * 0.64 + 0.77) * fs;
        let (rx, ry) = if horizontal {
            (long, short)
        } else {
            (short, long)
        };
        Self {
            rx,
            ry,
            fs,
            rows,
            horizontal,
        }
    }
    // UTF-8 insertion points share the exact line breaks and metrics used for drawing.
    pub fn carets(&self, text: &str) -> Vec<(usize, f32, f32)> {
        let mut out = Vec::new();
        let mut byte = 0;
        for (j, row) in self.rows.iter().enumerate() {
            let cross = (j as f32 - (self.rows.len() - 1) as f32 * 0.5) * 1.25 * self.fs;
            for i in 0..=row.len() {
                let along = (i as f32 - row.len() as f32 * 0.5) * 1.07 * self.fs;
                let (x, y) = if self.horizontal {
                    (along, cross)
                } else {
                    (-cross, along)
                };
                out.push((byte, x, y));
                if let Some(c) = row.get(i) {
                    byte += c.len_utf8();
                }
            }
            if text[byte..].starts_with("\r\n") {
                byte += 2;
            } else if text[byte..].starts_with('\n') {
                byte += 1;
            } else if j + 1 < self.rows.len() {
                out.pop();
            }
        }
        out
    }
    fn positions(&self) -> impl Iterator<Item = (char, f32, f32)> + '_ {
        self.rows.iter().enumerate().flat_map(move |(j, row)| {
            let cross = (j as f32 - (self.rows.len() - 1) as f32 * 0.5) * 1.25 * self.fs;
            row.iter().enumerate().map(move |(i, &ch)| {
                let along = (i as f32 - (row.len() - 1) as f32 * 0.5) * 1.07 * self.fs;
                if self.horizontal {
                    (ch, along, cross)
                } else if "，。、".contains(ch) {
                    (ch, -cross + 0.25 * self.fs, along - 0.24 * self.fs)
                } else {
                    (ch, -cross, along)
                }
            })
        })
    }
}
// Pixel coordinates in the composited preview. Include the old tail as well as the new one.
pub fn bounds(b: &Bubble, w: u32, h: u32, s: f32) -> [i32; 4] {
    let mut layout = Layout::new(b);
    if let Some(st) = &b.style
        && st.rotation != 0
    {
        let r = layout.rx.hypot(layout.ry);
        layout.rx = r;
        layout.ry = r;
    }
    let x = b.center[0] as f32 * w as f32;
    let y = b.center[1] as f32 * h as f32;
    let m = 4. + s * (3. + b.style.as_ref().and_then(|st| st.outline).unwrap_or(0) as f32);
    let (tx, ty) = if b
        .style
        .as_ref()
        .is_none_or(|st| st.tail && !matches!(st.shape, Shape::Text))
    {
        (b.tail[0] as f32 * w as f32, b.tail[1] as f32 * h as f32)
    } else {
        (x, y)
    };
    [
        ((x - layout.rx * s).min(tx) - m).floor() as i32,
        ((y - layout.ry * s).min(ty) - m).floor() as i32,
        ((x + layout.rx * s).max(tx) + m).ceil() as i32,
        ((y + layout.ry * s).max(ty) + m).ceil() as i32,
    ]
}
fn union(a: [i32; 4], b: [i32; 4]) -> [i32; 4] {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}
// A custom order of overlays alone can still reuse the image and ink underneath.
fn needs_recomposition(p: &Page) -> bool {
    !p.whole
        && !p.stack.is_empty()
        && !stack(p)
            .into_iter()
            .take(p.panels.len())
            .eq(p.panels.iter().map(|f| f.id.as_str()))
}
pub fn damage(previous: &[Bubble], page: &Page, w: u32, h: u32) -> Option<[u32; 4]> {
    if needs_recomposition(page) {
        return Some([0, 0, w, h]);
    }
    let scale = w as f32 / page.width as f32;
    let mut dirty = None;
    for k in 0..previous.len().max(page.bubbles.len()) {
        let (old, new) = (previous.get(k), page.bubbles.get(k));
        if old == new {
            continue;
        }
        for b in old.into_iter().chain(new) {
            let area = bounds(b, w, h, scale);
            dirty = Some(dirty.map_or(area, |r| union(r, area)))
        }
    }
    dirty.map(|r| {
        [
            r[0].max(0) as u32,
            r[1].max(0) as u32,
            (r[2] as u32).min(w),
            (r[3] as u32).min(h),
        ]
    })
}
/// Same back-to-front order as ui/src/layers.ts. A whole-page image stays below all overlays.
pub fn stack(p: &Page) -> Vec<&str> {
    let mut pool: Vec<_> = p
        .panels
        .iter()
        .filter(|_| !p.whole)
        .map(|v| v.id.as_str())
        .chain(p.bubbles.iter().map(|v| v.id.as_str()))
        .collect();
    let mut ids = Vec::with_capacity(pool.len());
    for key in &p.stack {
        if let Some(i) = pool.iter().position(|id| *id == key) {
            ids.push(pool.remove(i));
        }
    }
    ids.extend(pool);
    ids
}

pub fn covers(panel: &manga_core::Panel, x: f64, y: f64) -> bool {
    let [a, b, w, h] = panel.rect;
    let (x, y) = ((x - a) / w, (y - b) / h);
    if !(0.0..=1.).contains(&x) || !(0.0..=1.).contains(&y) {
        return false;
    }
    let Some(&mut_last) = panel.polygon.last() else {
        return true;
    };
    let [mut u, mut v] = mut_last;
    let mut inside = false;
    for &[i, j] in &panel.polygon {
        if (j > y) != (v > y) && x < (u - i) * (y - j) / (v - j) + i {
            inside = !inside;
        }
        u = i;
        v = j;
    }
    inside
}

impl Source {
    pub fn clear_image_cache(&self) {
        *self.decals.borrow_mut() = crate::stream::Lru::new(12 * 1024 * 1024);
    }

    pub(crate) fn lettering(&self, i: usize, pix: &mut Pixmap) {
        self.letter_region(i, pix, [pix.width(), pix.height()], [0, 0])
    }
    pub(crate) fn letter_region(
        &self,
        i: usize,
        pix: &mut Pixmap,
        [width, height]: [u32; 2],
        [ox, oy]: [u32; 2],
    ) {
        self.compose(self.page(i), pix, [width, height], [ox, oy], false)
    }
    // Drafts start on blank paper. The normal stream already has the background.
    pub fn draft_preview(&self, p: &Page, width: u32, height: u32) -> Option<Pixmap> {
        let mut pix = Pixmap::new(width, height)?;
        self.compose(p, &mut pix, [width, height], [0, 0], true);
        Some(pix)
    }
    fn compose(
        &self,
        p: &Page,
        pix: &mut Pixmap,
        [width, height]: [u32; 2],
        [ox, oy]: [u32; 2],
        draft: bool,
    ) {
        let s = width as f32 / p.width as f32;
        let (w, h) = (pix.width(), pix.height());
        let mixed = draft || needs_recomposition(p);
        let mut ids = stack(p);
        if draft
            && p.whole
            && let Some(full) = &p.full
        {
            ids.insert(0, &full.id);
        }
        let mut ink_pending = mixed;
        if mixed {
            pix.fill(Color::WHITE);
        }
        for id in ids {
            if ink_pending && p.bubbles.iter().any(|b| b.id == id) {
                crate::paint::draw_ink(pix, p);
                ink_pending = false;
            }
            if mixed
                && let Some(f) = (if p.whole {
                    p.full.as_ref().filter(|f| f.id == id)
                } else {
                    p.panels.iter().find(|f| f.id == id)
                })
            {
                if let (Some(name), Some(dir)) = (&f.image, &self.asset_root) {
                    let mut cache = self.decals.borrow_mut();
                    if cache.touch(name) {
                        crate::draw_frame(pix, f, cache.pixels.get(name));
                    } else {
                        let img = crate::stream::decode(dir, name);
                        crate::draw_frame(pix, f, img.as_ref());
                        if let Some(img) = img {
                            cache.put(name.clone(), img);
                        }
                    }
                } else {
                    crate::draw_frame(
                        pix,
                        f,
                        f.image.as_ref().and_then(|name| self.files.get(name)),
                    );
                }
                continue;
            }
            let Some(b) = p.bubbles.iter().find(|b| b.id == id && !b.hidden) else {
                continue;
            };
            let [x1, y1, x2, y2] = bounds(b, width, height, s);
            if x1 >= (ox + w) as i32 || y1 >= (oy + h) as i32 || x2 <= ox as i32 || y2 <= oy as i32
            {
                continue;
            }
            let default = default_style();
            let st = b.style.as_ref().unwrap_or(&default);
            let layout = Layout::new(b);
            let (cx, cy) = (
                b.center[0] as f32 * width as f32 - ox as f32,
                b.center[1] as f32 * height as f32 - oy as f32,
            );
            let (rx, ry, fs) = (layout.rx * s, layout.ry * s, layout.fs * s);
            let rotate = Transform::from_rotate_at(st.rotation as f32, cx, cy);
            if let Some(name) = &b.sticker {
                if let Some(dir) = &self.asset_root {
                    let mut cache = self.decals.borrow_mut();
                    let raw = if cache.touch(name) {
                        None
                    } else {
                        crate::stream::decode(dir, name)
                    };
                    if let Some(img) = raw.as_ref().or_else(|| cache.pixels.get(name)) {
                        let transform = Transform::from_row(
                            2. * rx / img.width() as f32,
                            0.,
                            0.,
                            2. * ry / img.height() as f32,
                            cx - rx,
                            cy - ry,
                        )
                        .post_concat(rotate);
                        pix.draw_pixmap(
                            0,
                            0,
                            img.as_ref(),
                            &tiny_skia::PixmapPaint {
                                opacity: b.opacity.unwrap_or(1.) as f32,
                                quality: tiny_skia::FilterQuality::Bilinear,
                                ..Default::default()
                            },
                            transform,
                            None,
                        );
                    }
                    if let Some(img) = raw {
                        cache.put(name.clone(), img)
                    }
                }
                continue;
            }
            let fill = ink(color(&st.fill, Color::WHITE));
            let black = ink(Color::BLACK);
            if !matches!(st.shape, Shape::Text) {
                let stroke = Stroke {
                    width: if st.shape == Shape::Strokes {
                        3.5 * s
                    } else {
                        1.6 * s
                    },
                    ..Default::default()
                };
                if st.tail {
                    let (tx, ty) = (
                        b.tail[0] as f32 * width as f32 - ox as f32,
                        b.tail[1] as f32 * height as f32 - oy as f32,
                    );
                    let length = (tx - cx).hypot(ty - cy).max(0.01);
                    let (dx, dy) = (
                        (ty - cy) * fs * 0.52 / length,
                        (cx - tx) * fs * 0.52 / length,
                    );
                    if matches!(st.shape, Shape::Thought | Shape::EllipseMind) {
                        for k in [0.55, 0.78, 0.98] {
                            if let Some(dot) = PathBuilder::from_circle(
                                cx + (tx - cx) * k,
                                cy + (ty - cy) * k,
                                fs * (0.5 - 0.36 * k),
                            ) {
                                pix.fill_path(
                                    &dot,
                                    &fill,
                                    FillRule::Winding,
                                    Transform::identity(),
                                    None,
                                );
                                pix.stroke_path(&dot, &black, &stroke, Transform::identity(), None)
                            }
                        }
                    } else {
                        let mut path = PathBuilder::new();
                        path.move_to(cx - dx, cy - dy);
                        path.line_to(tx, ty);
                        path.line_to(cx + dx, cy + dy);
                        path.close();
                        if let Some(path) = path.finish() {
                            pix.fill_path(
                                &path,
                                &fill,
                                FillRule::Winding,
                                Transform::identity(),
                                None,
                            );
                            pix.stroke_path(&path, &black, &stroke, Transform::identity(), None)
                        }
                    }
                }
                let rect = Rect::from_xywh(cx - rx, cy - ry, 2. * rx, 2. * ry).unwrap();
                let shape = crate::shapes::outline(&st.shape, rect);
                pix.fill_path(&shape, &fill, FillRule::Winding, rotate, None);
                pix.stroke_path(&shape, &black, &stroke, rotate, None);
                if st.shape == Shape::DoubleStrokes {
                    let transform = Transform::from_row(0.92, 0., 0., 0.92, cx * 0.08, cy * 0.08)
                        .post_concat(rotate);
                    pix.stroke_path(&shape, &black, &stroke, transform, None);
                }
            }
            let rgb = color(&st.color, Color::BLACK).to_color_u8();
            for (ch, gx, gy) in layout.positions() {
                let (gx, gy) = (gx * s, gy * s);
                use ab_glyph::Font;
                let family = st.font.as_deref().unwrap_or_default();
                let key = (ch, fs.to_bits(), family.to_owned());
                let mut cache = self.glyphs.borrow_mut();
                if !cache.touch(&key) {
                    let mut other = self.other_font.borrow_mut();
                    let file = match family {
                        "宋体" | "SimSun" => "simsun.ttc",
                        "黑体" | "SimHei" => "simhei.ttf",
                        "楷体" | "KaiTi" => "simkai.ttf",
                        "Arial" => "arial.ttf",
                        _ => {
                            if family != "微软雅黑" && family != "Microsoft YaHei" {
                                family
                            } else {
                                ""
                            }
                        }
                    };
                    if !file.is_empty() && other.as_ref().is_none_or(|(n, _)| n != file) {
                        let path = if family == file
                            && !matches!(family, "Arial" | "SimHei" | "SimSun" | "KaiTi")
                        {
                            crate::media::font_path(family).unwrap_or_default()
                        } else {
                            std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap_or_default())
                                .join("Fonts")
                                .join(file)
                        };
                        *other = std::fs::read(path)
                            .ok()
                            .and_then(|b| ab_glyph::FontVec::try_from_vec(b).ok())
                            .map(|f| (file.to_owned(), f));
                    }
                    let font = other
                        .as_ref()
                        .filter(|(name, f)| name == file && f.glyph_id(ch).0 != 0)
                        .map(|(_, f)| f)
                        .unwrap_or_else(|| self.font());
                    let Some(glyph) =
                        font.outline_glyph(font.glyph_id(ch).with_scale((fs * 1.3).min(600.)))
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
                    cache.put(key.clone(), mask);
                }
                let Some(m) = cache.pixels.get(&key) else {
                    continue;
                };
                let x = (cx + gx - m.width() as f32 * 0.5).round();
                let y = (cy + gy - m.height() as f32 * 0.5).round();
                let mut glyph = m.clone();
                let transform = Transform::from_row(
                    1.,
                    0.,
                    if st.italic == Some(true) { -0.18 } else { 0. },
                    1.,
                    x,
                    y,
                );
                // Vertical punctuation turns within its own cell before the layer rotates.
                let transform = if !st.horizontal
                    && "…—–―─（）()【】〔〕《》〈〉「」『』［］[]ー".contains(ch)
                {
                    transform.post_concat(Transform::from_rotate_at(90., cx + gx, cy + gy))
                } else {
                    transform
                }
                .post_concat(rotate);
                let mut last_tint = None;
                let mut draw = |tint: tiny_skia::ColorU8, dx: f32, dy: f32| {
                    if last_tint != Some(tint) {
                        last_tint = Some(tint);
                        for px in glyph.data_mut().as_chunks_mut::<4>().0 {
                            let a = px[3] as u16;
                            for (dst, c) in
                                px.iter_mut().zip([tint.red(), tint.green(), tint.blue()])
                            {
                                *dst = (a * c as u16 / 255) as u8;
                            }
                        }
                    }
                    pix.draw_pixmap(
                        0,
                        0,
                        glyph.as_ref(),
                        &tiny_skia::PixmapPaint {
                            quality: tiny_skia::FilterQuality::Bilinear,
                            ..Default::default()
                        },
                        transform.post_translate(dx, dy),
                        None,
                    );
                };
                if let Some(n) = st.outline.filter(|n| *n > 0) {
                    let edge = color(st.stroke.as_deref().unwrap_or("#ffffff"), Color::WHITE)
                        .to_color_u8();
                    for j in 0..12 {
                        let ang = j as f32 * std::f32::consts::TAU / 12.;
                        draw(edge, n as f32 * s * ang.cos(), n as f32 * s * ang.sin())
                    }
                }
                draw(rgb, 0., 0.);
                if st.bold == Some(true) {
                    draw(rgb, (fs / 22.).max(0.6), 0.)
                }
                if st.underline == Some(true) {
                    let r = if st.horizontal {
                        Rect::from_xywh(
                            cx + gx - fs * 0.55,
                            cy + gy + fs * 0.53,
                            fs * 1.1,
                            (fs * 0.06).max(1.),
                        )
                    } else {
                        Rect::from_xywh(
                            cx + gx + fs * 0.53,
                            cy + gy - fs * 0.55,
                            (fs * 0.06).max(1.),
                            fs * 1.1,
                        )
                    };
                    if let Some(r) = r {
                        pix.fill_rect(r, &ink(color(&st.color, Color::BLACK)), rotate, None)
                    }
                }
            }
        }
        if ink_pending {
            crate::paint::draw_ink(pix, p);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn caret_positions_follow_vertical_columns() {
        let text = "甲乙\n丙丁";
        let layout = super::Layout {
            rx: 20.,
            ry: 20.,
            fs: 18.,
            horizontal: false,
            rows: super::lines(text, 9),
        };
        let pos = layout.carets(text);
        assert_eq!(
            pos.iter().map(|v| v.0).collect::<Vec<_>>(),
            [0, 3, 6, 7, 10, 13]
        );
        assert!(pos[1].2 > pos[0].2 && pos[3].1 < pos[0].1);
    }
    #[test]
    fn wrapping() {
        assert_eq!(
            lines("行了。明天\n见", 2),
            vec![vec!['行', '了', '。'], vec!['明', '天'], vec!['见']]
        );
        assert_eq!(lines("去「车站」", 2)[0], vec!['去']);
    }
}
