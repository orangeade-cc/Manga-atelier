use super::*;
use atelier_native_lab::letters::Layout;

#[derive(Default)]
pub(super) struct Draft {
    text: String,
    focus: Option<std::ops::Range<usize>>,
    selection: std::ops::Range<usize>,
    dragging: Option<usize>,
    anchor: usize,
    caret: usize,
    composing: Option<(String, std::ops::Range<usize>)>,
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
        if self.inline.is_none() || !ui.input().preedit.is_empty() {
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
                let cursor = self.draft.caret;
                if !ui.input().shift
                    && !self.draft.selection.is_empty()
                    && matches!(key, Key::Down | Key::Up)
                {
                    let pos = if key == Key::Up {
                        self.draft.selection.start
                    } else {
                        self.draft.selection.end
                    };
                    self.draft.focus = Some(pos..pos);
                    continue;
                }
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
                        let anchor = if ui.input().shift {
                            self.draft.anchor
                        } else {
                            b
                        };
                        self.draft.focus = Some(anchor..b);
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
                    let anchor = if ui.input().shift {
                        self.draft.anchor
                    } else {
                        pos
                    };
                    self.draft.dragging = Some(anchor);
                    self.draft.focus = Some(anchor..pos);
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
                self.draft.focus = Some(start..pos);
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
                self.draft.preview().0.to_owned(),
            );
            let pending = self.cache.poll(&ed.source, &mut ed.view);
            ed.source.book.pages[i].bubbles[j].text = original;
            pending
        } else {
            self.cache.poll(&ed.source, &mut ed.view)
        }
    }
    pub(super) fn draw_caret(&self, f: &mut Frame<'_>) {
        let (text, sel) = self.draft.preview();
        let Some(g) = Guide::new(&self.ed, text) else {
            return;
        };
        let (dx, dy) = g.axis;
        let blue = Color::hex(0x0075f5);
        for (byte, x, y) in g.points {
            if sel.is_empty() && byte == sel.start {
                for t in 0..=(g.radius * 2.) as i32 {
                    let u = t as f32 - g.radius;
                    f.rect(Rect::new(x + dx * u - 1., y + dy * u - 1., 2., 2.), blue);
                }
            } else if sel.contains(&byte) && !text[byte..].starts_with(['\r', '\n']) {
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
    pub(super) fn preview(&self) -> (&str, &std::ops::Range<usize>) {
        match &self.composing {
            Some((text, span)) => (text, span),
            None => (&self.text, &self.selection),
        }
    }
    // The OS owns preedit until commit. Only the canvas preview sees this text.
    fn compose(&mut self, preedit: &str) -> bool {
        if let Some((preview, span)) = &self.composing {
            if !preedit.is_empty()
                && span.start == self.selection.start
                && &preview[span.clone()] == preedit
            {
                return false;
            }
        } else if preedit.is_empty() {
            return false;
        }
        self.composing = (!preedit.is_empty()).then(|| {
            let mut preview = self.text.clone();
            let start = self.selection.start;
            preview.replace_range(self.selection.clone(), preedit);
            (preview, start..start + preedit.len())
        });
        true
    }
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
            self.anchor = sel.anchor;
            self.caret = sel.caret;
        }
        if self.compose(if r.focused() { &ui.input().preedit } else { "" }) {
            ed.view.dirty = Some(ed.view.index);
            ui.request_repaint();
        }
    }
}

pub(super) fn swatch(ui: &mut Ui<'_>, label: &str, value: &mut String) {
    let mut color =
        Color::hex(u32::from_str_radix(value.trim_start_matches('#'), 16).unwrap_or_default());
    let presets = [0x111111, 0xffffff, 0xc02736, 0xf59742, 0x188565, 0x2464de].map(Color::hex);
    ui.text(label);
    let (_, trigger) = ui
        .column()
        .w(34)
        .h(22)
        .bg(color)
        .rounded_sm()
        .bordered()
        .children_with_response(|_| {});
    ui.popover(&trigger).children(|ui| {
        ui.column().gap(5).w(206).children(|ui| {
            for colors in [
                presets,
                [0x8338ec, 0xff5699, 0x167bce, 0x059669, 0x64748b, 0xffcc00].map(Color::hex),
            ] {
                ui.row().gap(5).children(|ui| {
                    for c in colors {
                        let (_, pick) = ui
                            .column()
                            .w(29)
                            .h(24)
                            .bg(c)
                            .rounded_sm()
                            .bordered()
                            .children_with_response(|_| {});
                        if pick.clicked() {
                            color = c;
                            ui.close_popover();
                        }
                    }
                });
            }
            for i in 0..3 {
                let channel = match i {
                    0 => &mut color.r,
                    1 => &mut color.g,
                    _ => &mut color.b,
                };
                ui.row().items_center().w_fill().children(|ui| {
                    ui.text(["红", "绿", "蓝"][i]);
                    ui.slider(channel, 0.0..=1.0).w_fill();
                });
            }
        });
    });
    let byte = |v: f32| (v * 255.).round() as u8;
    if color
        != Color::hex(u32::from_str_radix(value.trim_start_matches('#'), 16).unwrap_or_default())
    {
        *value = format!(
            "#{:02x}{:02x}{:02x}",
            byte(color.r),
            byte(color.g),
            byte(color.b)
        );
    }
}

pub(super) fn group_style(ui: &mut Ui<'_>, ed: &mut Editor, input: &mut bool) {
    let styles: Vec<_> = ed
        .page()
        .bubbles
        .iter()
        .filter(|b| ed.group.contains(&b.id) && !b.locked && !b.hidden && b.sticker.is_none())
        .map(|b| b.style.clone().unwrap_or_else(default_style))
        .collect();
    let Some(first) = styles.first() else { return };
    let surface = ui.theme().surface;
    ui.column()
        .w_fill()
        .bg(surface)
        .rounded_lg()
        .p(10)
        .gap(9)
        .children(|ui| {
            ui.row().w_fill().gap(4).items_center().children(|ui| {
                ui.text(format!("文字   ·   {}", styles.len()))
                    .font_semibold()
                    .w_fill();
                for (k, label) in ["B", "I", "U"].iter().enumerate() {
                    let enabled = styles
                        .iter()
                        .all(|st| [st.bold, st.italic, st.underline][k] == Some(true));
                    let button = ui.button(label).small().w(30);
                    if (if enabled {
                        button.primary()
                    } else {
                        button.ghost()
                    })
                    .clicked()
                    {
                        ed.style_selection(|st| match k {
                            0 => st.bold = Some(!enabled),
                            1 => st.italic = Some(!enabled),
                            _ => st.underline = Some(!enabled),
                        });
                    }
                }
            });
            ui.row().w_fill().items_center().gap(5).children(|ui| {
                let mixed = styles.iter().any(|s| s.size != first.size);
                ui.text(if mixed { "字号 · 混合" } else { "字号" })
                    .muted()
                    .w_fill();
                if ui.button("A−").small().ghost().clicked() {
                    ed.style_selection(|st| st.size = st.size.saturating_sub(1).max(6));
                }
                let mut size = first.size;
                let response = ui
                    .number_input(&mut size, 6..=512)
                    .small()
                    .no_steppers()
                    .suffix(" px")
                    .w(68)
                    .response();
                *input |= response.focused();
                if response.changed() {
                    ed.style_selection(|st| st.size = size);
                }
                if ui.button("A+").small().ghost().clicked() {
                    ed.style_selection(|st| st.size = (st.size + 1).min(512));
                }
            });
            ui.row().w_fill().items_center().gap(6).children(|ui| {
                ui.text("排向").muted();
                for (label, horizontal) in [("竖排", false), ("横排", true)] {
                    let b = ui.button(label).small().w_fill();
                    if (if styles.iter().all(|st| st.horizontal == horizontal) {
                        b.primary()
                    } else {
                        b
                    })
                    .clicked()
                    {
                        ed.style_selection(|st| st.horizontal = horizontal);
                    }
                }
            });
            ui.row().items_center().w_fill().gap(6).children(|ui| {
                let mut color = first.color.clone();
                swatch(ui, "字色", &mut color);
                if color != first.color {
                    ed.style_selection(|st| st.color.clone_from(&color));
                }
                ui.text("").w_fill();
                ui.text("每行").muted();
                let mut wrap = first.wrap.unwrap_or(9);
                let r = ui.number_input(&mut wrap, 1..=200).small().w(92).response();
                *input |= r.focused();
                if r.changed() {
                    ed.style_selection(|st| st.wrap = Some(wrap));
                }
            });
        });
}
