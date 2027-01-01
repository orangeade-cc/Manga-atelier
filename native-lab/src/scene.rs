use crate::{RgbaImage, Source};
use std::collections::{HashMap, VecDeque};
#[derive(Clone, Copy, Debug)]
pub struct Box2(pub f32, pub f32, pub f32, pub f32);
impl Box2 {
    pub fn has(self, x: f32, y: f32) -> bool {
        x >= self.0 && x < self.0 + self.2 && y >= self.1 && y < self.1 + self.3
    }
    pub fn expand(self, g: f32) -> Self {
        Self(self.0 - g, self.1 - g, self.2 + g * 2., self.3 + g * 2.)
    }
}
pub enum Op {
    Rect(Box2, u32, f32),
    Text(f32, f32, f32, u32, String),
    Pic(usize, bool, Box2, Box2),
}
#[derive(Clone, Copy)]
pub enum Action {
    Goto(usize),
    Panel(usize),
    Move(isize),
    Zoom(f32),
    Fit,
    Grid,
}
pub struct View {
    pub index: usize,
    pub zoom: f32,
    pub pan: (f32, f32),
    pub dark: bool,
    pub overview: bool,
    pub rows: usize,
    pub job_states: std::collections::HashMap<String, (&'static str, u32)>,
    pub rail_start: Option<usize>,
    pub rail_hover: Option<usize>,
    pub rail_insert: Option<usize>,
    pub rail: f32,
    pub columns: usize,
    pub prefetch: usize,
    pub visible_pages: Vec<usize>,
    pub grid_start: usize,
    pub active: usize,
    pub dirty: Option<usize>,
    drag: Option<(usize, f32, f32)>,
    pub ops: Vec<Op>,
    hits: Vec<(Box2, Action)>,
}
pub struct Cache<T> {
    pub map: HashMap<(usize, bool), T>,
    order: VecDeque<usize>,
}
impl<T> Default for Cache<T> {
    fn default() -> Self {
        Self {
            map: HashMap::new(),
            order: VecDeque::new(),
        }
    }
}
impl<T> Cache<T> {
    pub fn prepare(
        &mut self,
        source: &Source,
        v: &mut View,
        convert: impl Fn(RgbaImage) -> T,
        mut release: impl FnMut(T),
    ) {
        if let Some(i) = v.dirty.take() {
            for small in [false, true] {
                if let Some(old) = self.map.remove(&(i, small)) {
                    release(old)
                }
            }
        }
        for op in &v.ops {
            if let Op::Pic(i, small, ..) = *op {
                if !small {
                    self.order.retain(|x| *x != i);
                    self.order.push_back(i);
                    if self.order.len() > 8 {
                        let old = self.order.pop_front().unwrap();
                        if let Some(img) = self.map.remove(&(old, false)) {
                            release(img)
                        }
                    }
                }
                self.map
                    .entry((i, small))
                    .or_insert_with(|| convert(source.render(i, small)));
            }
        }
    }
}
const INK: u32 = 0x222630;
const SUB: u32 = 0x616b7b;
const BLUE: u32 = 0x0977ed;
const SOFT: u32 = 0xe4efff;
const BG: u32 = 0xf9fafb;
const LINE: u32 = 0xdfe3e9;
const WHITE: u32 = 0xffffff;
impl Default for View {
    fn default() -> Self {
        Self {
            index: 1,
            zoom: 1.,
            pan: (0., 0.),
            dark: false,
            overview: false,
            rows: 5,
            job_states: Default::default(),
            rail_start: None,
            rail_hover: None,
            rail_insert: None,
            rail: 158.,
            columns: 4,
            prefetch: 3,
            visible_pages: vec![],
            grid_start: 0,
            active: 0,
            dirty: None,
            drag: None,
            ops: vec![],
            hits: vec![],
        }
    }
}
impl View {
    pub fn begin(&mut self, src: &Source, x: f32, y: f32) {
        self.drag = None;
        if self.overview {
            return;
        }
        let Some((b, clip)) = self.paper() else {
            return;
        };
        if !clip.has(x, y) {
            return;
        }
        for (id, t) in src.page(self.index).bubbles.iter().enumerate().rev() {
            if t.hidden || t.locked {
                continue;
            }
            let dx = x - b.0 - b.2 * t.center[0] as f32;
            let dy = y - b.1 - b.3 * t.center[1] as f32;
            let layout = crate::letters::Layout::new(t);
            let scale = b.2 / src.page(self.index).width as f32;
            let (rx, ry) = (layout.rx * scale, layout.ry * scale);
            if dx.abs() < rx && dy.abs() < ry {
                self.drag = Some((id, dx, dy));
                break;
            }
        }
    }
    pub fn paper(&self) -> Option<(Box2, Box2)> {
        self.ops.iter().find_map(|op| match op {
            Op::Pic(_, false, b, clip) => Some((*b, *clip)),
            _ => None,
        })
    }
    pub fn held(&self) -> bool {
        self.drag.is_some()
    }
    pub fn move_to(&mut self, src: &mut Source, x: f32, y: f32) {
        if let (Some((id, dx, dy)), Some((b, _))) = (self.drag, self.paper()) {
            let t = &mut src.book.pages[self.index].bubbles[id];
            let center = [
                ((x - dx - b.0) / b.2).clamp(0., 1.) as f64,
                ((y - dy - b.1) / b.3).clamp(0., 1.) as f64,
            ];
            if t.center != center {
                t.center = center;
                self.dirty = Some(self.index)
            }
        }
    }
    pub fn release(&mut self) {
        self.drag = None
    }

    pub fn apply(&mut self, a: Action, len: usize) {
        self.release();
        if matches!(a, Action::Fit | Action::Goto(_) | Action::Move(_)) {
            self.pan = (0., 0.)
        }
        match a {
            Action::Goto(i) => {
                self.index = i;
                self.active = 0;
                self.overview = false;
                self.zoom = 1.
            }
            Action::Panel(i) => self.active = i,
            Action::Move(d) => {
                if self.overview {
                    self.grid_start = self
                        .grid_start
                        .saturating_add_signed(d * self.capacity() as isize)
                        .min((len - 1) / self.capacity() * self.capacity())
                } else {
                    self.index = self.index.saturating_add_signed(d).min(len - 1);
                    self.active = 0
                }
            }
            Action::Zoom(f) => {
                self.overview = false;
                self.zoom = (self.zoom * f).clamp(0.5, 4.)
            }
            Action::Fit => {
                self.zoom = 1.;
                self.overview = false
            }
            Action::Grid => {
                self.overview = !self.overview;
                self.grid_start = self.index / self.capacity() * self.capacity()
            }
        }
    }
    pub fn capacity(&self) -> usize {
        self.columns * (self.columns - 1).max(2)
    }
    pub fn action_at(&self, x: f32, y: f32) -> Option<Action> {
        self.hits
            .iter()
            .rev()
            .find(|(r, _)| r.has(x, y))
            .map(|(_, a)| *a)
    }
    pub fn click(&mut self, x: f32, y: f32, n: usize) {
        if let Some(&(_, a)) = self.hits.iter().rev().find(|(r, _)| r.has(x, y)) {
            self.apply(a, n)
        }
    }
    pub fn rect(&mut self, r: Box2, c: u32, radius: f32) {
        self.ops.push(Op::Rect(r, c, radius))
    }
    fn text(&mut self, x: f32, y: f32, s: f32, c: u32, t: impl Into<String>) {
        self.ops.push(Op::Text(x, y, s, c, t.into()))
    }
    fn button(&mut self, x: f32, w: f32, label: &str, a: Action, sel: bool) {
        let r = Box2(x, 11., w, 30.);
        self.rect(r, if sel { BLUE } else { 0xeef1f5 }, 6.);
        self.text(x + 10., 17., 13., if sel { WHITE } else { INK }, label);
        self.hits.push((r, a))
    }
    fn wrap(&mut self, x: f32, y: f32, t: &str, limit: usize) {
        let mut line = String::new();
        let mut n = 0;
        for w in t.split_whitespace() {
            if line.len() + w.len() > 32 && !line.is_empty() {
                self.text(x, y + n as f32 * 20., 13., INK, std::mem::take(&mut line));
                n += 1;
                if n >= limit {
                    return;
                }
            }
            line.push_str(w);
            line.push(' ');
        }
        self.text(x, y + n as f32 * 20., 13., INK, line)
    }
    pub fn layout(&mut self, src: &Source, w: f32, h: f32, backend: &str) {
        self.build(src, w, h, Some(backend))
    }
    pub fn first_row(&self, count: usize) -> usize {
        self.rail_start
            .unwrap_or_else(|| self.index.saturating_sub(self.rows / 2))
            .min(count.saturating_sub(self.rows))
    }
    pub fn canvas(&mut self, src: &Source, w: f32, h: f32) {
        self.build(src, w + 272., h, None);
        if self.dark {
            for op in &mut self.ops {
                match op {
                    Op::Rect(_, c, _) => {
                        *c = match *c {
                            WHITE => 0x24272f,
                            BG => 0x20232a,
                            LINE => 0x414752,
                            SOFT => 0x203e6c,
                            0xe5e7ec => 0x12151a,
                            0xeef1f5 => 0x343944,
                            other => other,
                        }
                    }
                    Op::Text(_, _, _, c, _) => {
                        *c = match *c {
                            INK => 0xf0f1f4,
                            SUB => 0xb6c1d3,
                            BLUE => 0x7cafff,
                            other => other,
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    fn build(&mut self, src: &Source, w: f32, h: f32, backend: Option<&str>) {
        self.ops.clear();
        self.hits.clear();
        let count = src.book.pages.len();
        self.index = self.index.min(count - 1);
        let i = self.index;
        let p = src.page(i);
        let l = self.rail;
        let right = w - 272.;
        let mid = right - l;
        self.rect(Box2(0., 0., w, h), WHITE, 0.);
        let top = if backend.is_none() { 94. } else { 52. };
        if backend.is_some() {
            self.rect(Box2(0., 0., 5., 52.), BLUE, 0.);
            self.text(18., 14., 17., INK, "Manga Atelier");
            self.text(169., 17., 13., SUB, &src.book.title);
            self.button(right - 336., 39., "‹", Action::Move(-1), false);
            self.button(right - 293., 38., "›", Action::Move(1), false);
            self.button(right - 240., 34., "−", Action::Zoom(0.85), false);
            self.button(
                right - 202.,
                63.,
                &format!("{:.0}%", self.zoom * 100.),
                Action::Fit,
                false,
            );
            self.button(right - 135., 34., "+", Action::Zoom(1. / 0.85), false);
            self.button(right - 86., 66., "总览", Action::Grid, self.overview);
            if let Some(backend) = backend {
                self.text(
                    right + 18.,
                    17.,
                    13.,
                    SUB,
                    format!("原生预览   /   {backend}"),
                );
            }
            self.rect(Box2(0., 51., w, 1.), LINE, 0.);
            self.rect(Box2(0., 52., l, h - 52.), BG, 0.);
            self.text(
                18.,
                66.,
                13.,
                SUB,
                format!("页面     {:02}  /  {count}", i + 1),
            );
        } else {
            self.rect(Box2(0., top, l, h - top), BG, 0.);
        }
        let row = (h - 100.) / self.rows as f32;
        let start = self.first_row(count);
        for j in start..(start + self.rows).min(count) {
            let y = 94. + row * (j - start) as f32;
            let hit = Box2(8., y, l - 16., row - 4.);
            if j != i && self.rail_hover == Some(j) {
                self.rect(hit, 0xeef1f5, 7.);
            }
            if j == i {
                self.rect(hit, SOFT, 7.);
                self.rect(Box2(8., y + 10., 3., row - 24.), BLUE, 1.5)
            }
            let nh = (row - 20.).max(16.);
            let page = src.page(j);
            let ratio = page.width as f32 / page.height as f32;
            let details = backend.is_none() && l >= 180. && row >= 88.;
            let nw = (nh * ratio).min(if details {
                (l * 0.42).min(106.)
            } else {
                l - 64.
            });
            let nh = nw / ratio;
            let rect = Box2(
                if details {
                    18.
                } else {
                    44. + (l - 52. - nw) * 0.5
                },
                y + (row - 4. - nh) * 0.5,
                nw,
                nh,
            );
            self.rect(
                rect.expand(if j == i { 2. } else { 1. }),
                if j == i { BLUE } else { LINE },
                1.,
            );
            self.ops.push(Op::Pic(j, true, rect, rect));
            let tx = if details { nw + 31. } else { 18. };
            let ty = if details {
                y + row * 0.5 - 34.
            } else {
                y + 10.
            };
            self.text(
                tx,
                ty,
                12.,
                if j == i { BLUE } else { SUB },
                format!("{:02}", j + 1),
            );
            if details {
                let cap = ((l - tx - 14.) / 13.) as usize;
                let mut label: String = page.title.chars().take(cap).collect();
                if page.title.chars().count() > cap {
                    label.pop();
                    label.push('…');
                }
                self.text(tx, ty + 21., 13., if j == i { BLUE } else { INK }, label);
            }
            if backend.is_none() {
                if let Some(&(label, color)) = self.job_states.get(&page.id) {
                    if details {
                        self.text(tx, ty + 43., 12., color, label);
                    } else {
                        self.rect(Box2(tx + 2., ty + 20., 8., 8.), color, 4.);
                    }
                } else if let Some(status) = crate::paint::status(page) {
                    let pass = status == manga_core::ReviewState::Passed;
                    self.text(
                        tx,
                        ty + if details { 43. } else { 22. },
                        12.,
                        if pass { 0x148059 } else { 0xc74b23 },
                        match (pass, details) {
                            (true, true) => "✓ 已通过",
                            (false, true) => "返修",
                            (true, false) => "✓",
                            _ => "修",
                        },
                    );
                } else if details {
                    self.text(
                        tx,
                        ty + 43.,
                        12.,
                        SUB,
                        if page.whole {
                            "整页".into()
                        } else {
                            format!("{} 格", page.panels.len())
                        },
                    );
                }
            }
            self.hits.push((hit, Action::Goto(j)));
        }
        if backend.is_none() {
            if count > self.rows {
                let track = h - top - 10.;
                let length = (track * self.rows as f32 / count as f32).max(22.);
                let y = top + 5. + (track - length) * start as f32 / (count - self.rows) as f32;
                self.rect(
                    Box2(l - 8., y, 4., length),
                    if self.dark { 0x555f70 } else { 0xbcc3cc },
                    2.,
                );
            }
            if let Some(idx) = self.rail_insert
                && idx >= start
                && idx <= start + self.rows
            {
                let y = (top + row * (idx - start) as f32 - 2.).max(top + 2.);
                self.rect(Box2(9., y, l - 21., 2.), BLUE, 1.);
                self.rect(Box2(6., y - 2., 6., 6.), BLUE, 3.);
            }
        }
        self.rect(Box2(l - 1., top, 1., h - top), LINE, 0.);
        let canvas = Box2(l, top, mid, h - top);
        self.rect(canvas, 0xe5e7ec, 0.);
        if self.overview {
            let cw = (mid - 20.) / self.columns as f32;
            let ch = (h - top - 18.) / (self.capacity() / self.columns) as f32;
            for j in 0..self.capacity() {
                let k = self.grid_start + j;
                if k >= count {
                    break;
                }
                let ratio = src.page(k).width as f32 / src.page(k).height as f32;
                let ph = (ch - 33.).min((cw - 14.) / ratio);
                let pw = ph * ratio;
                let x = l + 10. + cw * (j % self.columns) as f32 + (cw - pw) * 0.5;
                let y = top + 11. + ch * (j / self.columns) as f32;
                let r = Box2(x, y, pw, ph);
                self.rect(r.expand(2.), if k == i { BLUE } else { WHITE }, 1.);
                self.ops.push(Op::Pic(k, true, r, r));
                self.hits.push((r, Action::Goto(k)));
                self.text(
                    x,
                    y + ph + 5.,
                    12.,
                    INK,
                    format!(
                        "{:02}   {}",
                        k + 1,
                        src.page(k)
                            .title
                            .chars()
                            .take(((cw - 36.) / 13.) as usize)
                            .collect::<String>()
                    ),
                );
            }
        } else {
            let aspect = p.width as f32 / p.height as f32;
            let ph = ((mid - 32.) / aspect).min(h - top - 32.) * self.zoom;
            let pw = ph * aspect;
            let mx = ((pw - mid) * 0.5 + 16.).max(0.);
            let my = ((ph - h + top) * 0.5 + 16.).max(0.);
            self.pan = (self.pan.0.clamp(-mx, mx), self.pan.1.clamp(-my, my));
            let x = l + (mid - pw) * 0.5 + self.pan.0;
            let y = top + (h - top - ph) * 0.5 + self.pan.1;
            self.ops.push(Op::Pic(i, false, Box2(x, y, pw, ph), canvas));
            let order = crate::letters::stack(p);
            let mut frames: Vec<_> = p.panels.iter().enumerate().collect();
            if !p.whole && !p.stack.is_empty() {
                frames.sort_by_key(|(_, f)| order.iter().position(|v| *v == f.id));
            }
            for (k, f) in frames {
                let [a, b, c, d] = f.rect.map(|v| v as f32);
                let r = Box2(x + pw * a, y + ph * b, pw * c, ph * d);
                let x0 = r.0.max(l);
                let y0 = r.1.max(top);
                let rw = (r.0 + r.2).min(right) - x0;
                let rh = (r.1 + r.3).min(h) - y0;
                if rw < 2. || rh < 2. {
                    continue;
                }
                self.hits.push((Box2(x0, y0, rw, rh), Action::Panel(k)));
                if backend.is_some() && k == self.active && rw > 22. && rh > 22. {
                    self.rect(Box2(x0, y0, 22., 22.), BLUE, 3.);
                    self.text(x0 + 7., y0 + 2., 12., WHITE, (k + 1).to_string());
                }
            }
        }
        if backend.is_none() {
            return;
        }
        let a = right + 18.;
        self.text(
            a,
            72.,
            12.,
            BLUE,
            format!(
                "P{:02}   /   {}",
                i + 1,
                if p.whole { "AI 整页" } else { "逐格" }
            ),
        );
        self.text(a, 97., 18., INK, &p.title);
        self.rect(Box2(a, 139., 236., 1.), LINE, 0.);
        self.text(a, 156., 13., SUB, "本页场景");
        self.wrap(a, 183., &p.scene, 4);
        self.text(a, 273., 13., SUB, "画格");
        for k in 0..p.panels.len() {
            let r = Box2(a + 39. * k as f32, 302., 33., 29.);
            let on = k == self.active;
            self.rect(r, if on { BLUE } else { BG }, 5.);
            self.text(
                r.0 + 12.,
                307.,
                13.,
                if on { WHITE } else { INK },
                (k + 1).to_string(),
            );
            self.hits.push((r, Action::Panel(k)));
        }
        if let Some(f) = p.panels.get(self.active) {
            self.text(a, 356., 13., SUB, "画面描述");
            self.wrap(a, 384., &f.prompt, 5);
            self.text(
                a,
                500.,
                13.,
                SUB,
                format!("角色锚点    {}", f.anchors.len()),
            );
            for (j, b) in f.anchors.iter().take(2).enumerate() {
                let y = 532. + j as f32 * 33.;
                self.rect(Box2(a, y, 234., 28.), BG, 5.);
                self.text(
                    a + 9.,
                    y + 4.,
                    13.,
                    INK,
                    format!("{}     {}", j + 1, b.role.name),
                )
            }
        }
        if h > 686. {
            self.rect(Box2(a, h - 87., 236., 1.), LINE, 0.);
            self.text(
                a,
                h - 68.,
                13.,
                INK,
                format!(
                    "{} × {} px     ·     {} 条文字",
                    p.width,
                    p.height,
                    p.bubbles.len()
                ),
            );
            self.text(a, h - 40., 12., SUB, "← → 翻页      ↑ ↓ 缩放");
        }
    }
}
