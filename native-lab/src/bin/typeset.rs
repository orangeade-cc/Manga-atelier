use super::*;
use atelier_native_lab::letters::Layout;

#[derive(Default)]
pub(super) struct Draft {
    text: String,
    focus: Option<std::ops::Range<usize>>,
    selection: std::ops::Range<usize>,
    dragging: Option<usize>,
    field: Option<Rect>,
}

struct Guide {
    points: Vec<(usize, f32, f32)>,
    radius: f32,
    axis: (f32, f32),
    bounds: Box2,
    rot: (f32, f32),
}
impl Guide {
    fn new(ed: &Editor, text: &str) -> Option<Self> {
        let page = ed.page();
        let mut b = page.bubbles.get(ed.selected?)?.clone();
        b.text = text.into();
        let (paper, _) = ed.view.paper()?;
        let layout = Layout::new(&b);
        let style = b.style.as_ref();
        let scale = paper.2 / page.width as f32;
        let (s, c) = style
            .map_or(0., |v| v.rotation as f32)
            .to_radians()
            .sin_cos();
        let (cx, cy) = (
            paper.0 + paper.2 * b.center[0] as f32,
            paper.1 + paper.3 * b.center[1] as f32,
        );
        let points = layout
            .carets(text)
            .into_iter()
            .map(|(k, x, y)| {
                (
                    k,
                    cx + (x * c - y * s) * scale,
                    cy + (y * c + x * s) * scale,
                )
            })
            .collect();
        Some(Self {
            points,
            radius: style.map_or(18., |v| v.size as f32) * scale * 0.5,
            axis: if style.is_some_and(|v| v.horizontal) {
                (-s, c)
            } else {
                (c, s)
            },
            bounds: Box2(cx, cy, layout.rx * scale, layout.ry * scale),
            rot: (s, c),
        })
    }
    fn nearest(&self, x: f32, y: f32) -> Option<usize> {
        let Box2(cx, cy, rx, ry) = self.bounds;
        let (s, c) = self.rot;
        if ((x - cx) * c + (y - cy) * s).abs() > rx + 3.
            || ((y - cy) * c - (x - cx) * s).abs() > ry + 3.
        {
            return None;
        }
        self.points
            .iter()
            .min_by_key(|(_, u, v)| ((x - u).hypot(y - v) * 100.) as u32)
            .map(|p| p.0)
    }
}
impl Window {
    pub(super) fn step_dialogue(&mut self, forward: bool) {
        let Some(index) = self.ed.selected else {
            return;
        };
        let bubbles = &self.ed.page().bubbles;
        let Some(next) = (1..bubbles.len())
            .map(|offset| {
                if forward {
                    (index + offset) % bubbles.len()
                } else {
                    (index + bubbles.len() - offset) % bubbles.len()
                }
            })
            .find(|&k| {
                let b = &bubbles[k];
                !b.hidden && !b.locked && b.sticker.is_none()
            })
        else {
            return;
        };
        self.finish_type(true);
        self.ed.select_object(next, false);
        self.begin_type(None);
    }
    pub(super) fn begin_type(&mut self, at: Option<(f32, f32)>) {
        let Some(b) = self
            .ed
            .selected
            .and_then(|i| self.ed.page().bubbles.get(i))
            .cloned()
        else {
            return;
        };
        if b.sticker.is_some() || b.locked || b.hidden {
            return;
        }
        self.ed.group.clear();
        let pos = at
            .and_then(|(x, y)| Guide::new(&self.ed, &b.text)?.nearest(x, y))
            .unwrap_or(b.text.len());
        self.inline = Some((self.ed.page().id.clone(), b.id.clone()));
        self.draft = Draft {
            text: b.text.clone(),
            focus: Some(pos..pos),
            selection: pos..pos,
            ..Default::default()
        };
        self.input = true;
        self.field_epoch += 1;
    }
    pub(super) fn finish_type(&mut self, commit: bool) {
        if let Some((pid, id)) = self.inline.take() {
            if let Some(i) = self.ed.source.book.pages.iter().position(|p| p.id == pid) {
                self.ed.view.dirty = Some(i);
                if commit
                    && i == self.ed.view.index
                    && let Some(j) = self.ed.page().bubbles.iter().position(|v| v.id == id)
                {
                    let value = std::mem::take(&mut self.draft.text);
                    if self.ed.page().bubbles[j].text != value {
                        self.ed.change(|p| p.bubbles[j].text = value);
                    }
                }
            }
            self.input = false;
            self.field_epoch += 1;
            self.draft = Draft::default();
        }
    }
    pub(super) fn type_events(&mut self, ui: &mut Ui<'_>) {
        if self.inline.is_none() {
            return;
        }
        if ui.input().command
            && (ui.input().keys.contains(&Key::Down) || ui.input().keys.contains(&Key::Up))
        {
            let forward = ui.take_key(Key::Down);
            ui.take_key(Key::Up);
            self.step_dialogue(forward);
            ui.request_repaint();
            return;
        }
        let cancel = ui.take_key(Key::Escape);
        let accept = (ui.input().command && ui.input().keys.contains(&Key::Enter))
            || ui
                .input()
                .shortcuts
                .contains(&Shortcut::command(Key::Enter));
        if accept {
            ui.take_key(Key::Enter);
        }
        if !ui.input().command
            && !ui.input().shift
            && let Some(i) = self.ed.selected
            && self.ed.page().bubbles[i]
                .style
                .as_ref()
                .is_none_or(|s| !s.horizontal)
            && let Some(g) = Guide::new(&self.ed, &self.draft.text)
        {
            for key in [Key::Down, Key::Up, Key::Left, Key::Right] {
                if !ui.take_key(key) {
                    continue;
                }
                let cursor = self.draft.selection.end;
                if let Some(n) = g.points.iter().position(|p| p.0 == cursor) {
                    let (_, x, y) = g.points[n];
                    let (s, c) = g.rot;
                    let p = match key {
                        Key::Down => g.points.get(n + 1),
                        Key::Up => g.points.get(n.wrapping_sub(1)),
                        _ => {
                            let dir = if key == Key::Left { -1. } else { 1. };
                            g.points
                                .iter()
                                .filter(|(_, u, v)| dir * ((u - x) * c + (v - y) * s) > g.radius)
                                .min_by_key(|(_, u, v)| {
                                    (((u - x) * c + (v - y) * s).abs() * 1000.
                                        + ((v - y) * c - (u - x) * s).abs() * 10.)
                                        as usize
                                })
                        }
                    };
                    if let Some(&(b, _, _)) = p {
                        self.draft.focus = Some(b..b);
                    }
                }
            }
        }
        let mut outside = false;
        if let Some((x, y)) = ui.pointer() {
            if ui.input().pressed {
                if let Some(pos) =
                    Guide::new(&self.ed, &self.draft.text).and_then(|g| g.nearest(x, y))
                {
                    self.draft.dragging = Some(pos);
                    self.draft.focus = Some(pos..pos);
                } else {
                    outside = !self
                        .draft
                        .field
                        .is_some_and(|r| x >= r.x && y >= r.y && x <= r.x + r.w && y <= r.y + r.h);
                }
            } else if let Some(start) = self.draft.dragging
                && let Some(pos) =
                    Guide::new(&self.ed, &self.draft.text).and_then(|g| g.nearest(x, y))
            {
                self.draft.focus = Some(start.min(pos)..start.max(pos));
            }
        }
        if !ui.input().down {
            self.draft.dragging = None;
        }
        if outside
            || accept
            || cancel
            || ui.input().secondary
            || ui.input().shortcuts.iter().any(|k| {
                *k == Shortcut::command('s')
                    || *k == Shortcut::command(',')
                    || *k == Shortcut::command('p').shift()
            })
        {
            self.finish_type(!cancel);
            ui.clear_focus();
            ui.request_repaint();
        }
    }
    pub(super) fn poll_preview(&mut self) -> bool {
        let ed = &mut self.ed;
        if let Some((pid, id)) = &self.inline
            && ed.page().id == *pid
            && let Some(j) = ed.page().bubbles.iter().position(|b| b.id == *id)
        {
            let i = ed.view.index;
            let original = std::mem::replace(
                &mut ed.source.book.pages[i].bubbles[j].text,
                self.draft.text.clone(),
            );
            let pending = self.cache.poll(&ed.source, &mut ed.view);
            ed.source.book.pages[i].bubbles[j].text = original;
            pending
        } else {
            self.cache.poll(&ed.source, &mut ed.view)
        }
    }
    pub(super) fn draw_caret(&self, f: &mut Frame<'_>) {
        let Some(g) = Guide::new(&self.ed, &self.draft.text) else {
            return;
        };
        let sel = &self.draft.selection;
        let (dx, dy) = g.axis;
        let blue = Color::hex(0x0075f5);
        for (byte, x, y) in g.points {
            if sel.is_empty() && byte == sel.start {
                for t in 0..=(g.radius * 2.) as i32 {
                    let u = t as f32 - g.radius;
                    f.rect(Rect::new(x + dx * u - 1., y + dy * u - 1., 2., 2.), blue);
                }
            } else if sel.contains(&byte) {
                let dir = if self.ed.selected.is_some_and(|i| {
                    self.ed.page().bubbles[i]
                        .style
                        .as_ref()
                        .is_some_and(|v| v.horizontal)
                }) {
                    -1.
                } else {
                    1.
                };
                let r = g.radius;
                let (cx, cy) = (x - r * dir * dy, y + r * dir * dx);
                let tint = blue.alpha(0.28);
                if dx.abs().min(dy.abs()) < 0.001 {
                    f.rect(Rect::new(cx - r, cy - r, 2. * r, 2. * r), tint);
                } else {
                    // Intersect each screen row with both pairs of rotated glyph edges.
                    let extent = r * (dx.abs() + dy.abs());
                    for row in (cy - extent).floor() as i32..(cy + extent).ceil() as i32 {
                        let v = row as f32 + 0.5 - cy;
                        let mut left = -extent;
                        let mut right = extent;
                        for (a, b) in [(dx, dy), (-dy, dx)] {
                            let center = -b * v / a;
                            left = left.max(center - r / a.abs());
                            right = right.min(center + r / a.abs());
                        }
                        if right > left {
                            f.rect(Rect::new(cx + left, row as f32, right - left, 1.), tint);
                        }
                    }
                }
            }
        }
    }
}
impl Draft {
    pub(super) fn input(&mut self, ui: &mut Ui<'_>, ed: &mut Editor, epoch: u64) {
        let r = ui.key(("inline", epoch), |ui| {
            ui.textarea(&mut self.text).h(90).w_fill().response()
        });
        self.field = Some(r.rect());
        if let Some(range) = self.focus.take() {
            ui.focus(&r);
            ui.select_text(&r, range);
        }
        if r.changed() {
            ed.view.dirty = Some(ed.view.index);
        }
        if let Some(sel) = ui.text_selection(&r) {
            self.selection = sel.range();
        }
    }
}

pub(super) fn swatch(ui: &mut Ui<'_>, label: &str, value: &mut String) {
    let mut color =
        Color::hex(u32::from_str_radix(value.trim_start_matches('#'), 16).unwrap_or_default());
    let presets = [0x111111, 0xffffff, 0xc02736, 0xf59742, 0x188565, 0x2464de].map(Color::hex);
    ui.text(label);
    if ui.color_picker(&mut color).presets(&presets).changed() {
        let byte = |v: f32| (v * 255.).round() as u8;
        *value = format!(
            "#{:02x}{:02x}{:02x}",
            byte(color.r),
            byte(color.g),
            byte(color.b)
        );
    }
}
