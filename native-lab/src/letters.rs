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
    let layout = Layout::new(b);
    let x = b.center[0] as f32 * w as f32;
    let y = b.center[1] as f32 * h as f32;
    let m = 4. + s * 3.;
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
pub fn damage(previous: &[Bubble], page: &Page, w: u32, h: u32) -> Option<[u32; 4]> {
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
impl Source {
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
        let p = self.page(i);
        let s = width as f32 / p.width as f32;
        let (w, h) = (pix.width(), pix.height());
        for b in p
            .bubbles
            .iter()
            .filter(|b| !b.hidden && b.sticker.is_none())
        {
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
            let fill = ink(color(&st.fill, Color::WHITE));
            let black = ink(Color::BLACK);
            if !matches!(st.shape, Shape::Text) {
                let stroke = Stroke {
                    width: 1.6 * s,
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
                    let mut path = PathBuilder::new();
                    path.move_to(cx - dx, cy - dy);
                    path.line_to(tx, ty);
                    path.line_to(cx + dx, cy + dy);
                    path.close();
                    if let Some(path) = path.finish() {
                        pix.fill_path(&path, &fill, FillRule::Winding, Transform::identity(), None);
                        pix.stroke_path(&path, &black, &stroke, Transform::identity(), None)
                    }
                }
                let rect = Rect::from_xywh(cx - rx, cy - ry, 2. * rx, 2. * ry).unwrap();
                let shape = if matches!(st.shape, Shape::Box | Shape::Caption) {
                    PathBuilder::from_rect(rect)
                } else {
                    PathBuilder::from_oval(rect).unwrap()
                };
                pix.fill_path(
                    &shape,
                    &fill,
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
                pix.stroke_path(&shape, &black, &stroke, Transform::identity(), None);
            }
            let rgb = color(&st.color, Color::BLACK).to_color_u8();
            for (ch, gx, gy) in layout.positions() {
                let (gx, gy) = (gx * s, gy * s);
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
                let x = (cx + gx - m.width() as f32 * 0.5).round() as i32;
                let y = (cy + gy - m.height() as f32 * 0.5).round() as i32;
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
                        for (c, tint) in pix.data_mut()[off..off + 3].iter_mut().zip([
                            rgb.red(),
                            rgb.green(),
                            rgb.blue(),
                        ]) {
                            *c = ((*c as u16 * (255 - a) as u16 + tint as u16 * a as u16) / 255)
                                as u8;
                        }
                    }
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wrapping() {
        assert_eq!(
            lines("行了。明天\n见", 2),
            vec![vec!['行', '了', '。'], vec!['明', '天'], vec!['见']]
        );
        assert_eq!(lines("去「车站」", 2)[0], vec!['去']);
    }
}
