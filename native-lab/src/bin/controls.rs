use super::*;
use atelier_native_lab::{Source, paint};
use manga_core::{ReviewState, Stroke};
use std::sync::mpsc::{Receiver, channel};
#[derive(Clone, Copy, PartialEq, Default, Hash)]
pub(super) enum Mode {
    Frames,
    #[default]
    Edit,
    Draw,
    Mask,
    Export,
}
type FrameDrag = (usize, usize, f32, f32, [f64; 4], Option<usize>);
// One in-flight render. Mouse events arriving meanwhile only update the draft.
struct Proof {
    tx: std::sync::mpsc::Sender<manga_core::Page>,
    rx: Receiver<atelier_native_lab::Preview>,
    busy: bool,
    key: (usize, u64, Mode),
}
impl Proof {
    fn new(ed: &Editor, key: (usize, u64, Mode), w: u32, h: u32) -> Self {
        let (tx, requests) = channel::<manga_core::Page>();
        let (results, rx) = channel();
        let root = ed.root.clone();
        let book = manga_core::Book {
            title: ed.source.book.title.clone(),
            pages: vec![ed.page().clone()],
        };
        std::thread::spawn(move || {
            let Ok(source) = Source::from_book(book) else {
                return;
            };
            let source = source.with_assets(&root);
            while let Ok(page) = requests.recv() {
                let Some(image) = source.draft_preview(&page, w, h) else {
                    break;
                };
                if results.send(image).is_err() {
                    break;
                }
            }
        });
        Self {
            tx,
            rx,
            busy: false,
            key,
        }
    }
}
pub(super) struct Tools {
    proof: Option<Proof>,
    framing_draft: Option<[f64; 3]>,
    pub mode: Mode,
    review_cache: Option<(u64, Vec<Option<ReviewState>>)>,
    pub(super) show_take: bool,
    pub(super) take_detail: Option<(String, String, manga_core::Generation)>,
    frame_drag: Option<FrameDrag>,
    pub pan_image: bool,
    pub anchor_drag: Option<(usize, usize, usize, [f64; 2])>,
    pub(super) scene_open: bool,
    pub(super) negatives: [bool; 4],
    pub(super) hide_markers: bool,
    framing: bool,
    image_drag: Option<(usize, usize, f32, f32, [f64; 3])>,
    thumbs: std::collections::HashMap<String, cpui::Bitmap>,
    navigator: Option<FrameStrip>,
    seek: Option<usize>,
    pick_drag: Option<(f32, f32)>,
    at_end: bool,
    first: usize,
    strips: std::collections::HashMap<(String, String), Vec<String>>,
    strip_target: Option<(String, String)>,
    pub(super) composite: bool,
    pub guide_mode: usize,
    pub guide_layer: Option<(usize, u64, usize, atelier_native_lab::Preview)>,
    #[cfg(test)]
    pub candidate_point: Option<(f32, f32)>,

    page_drag: Option<(usize, f32)>,
    scroll_after: Option<std::time::Instant>,
    rail_grip: Option<f32>,
    pan: Option<(f32, f32)>,
    pub open: Option<PathBuf>,
    size: u16,
    erase: bool,
    color: String,
    line: Option<Stroke>,
    pub preview: Option<atelier_native_lab::Preview>,
    last: Option<(usize, u64, Mode)>,
    progress: Option<Receiver<String>>,
    pending: Option<(PathBuf, Vec<usize>)>,
    pub notice: String,
    all: bool,
    pub cursor: Option<(f32, f32)>,
}
const COLORS: [&str; 4] = ["#17191d", "#ffffff", "#d43a36", "#2466d4"];
impl Default for Tools {
    fn default() -> Self {
        Self {
            mode: Mode::Edit,
            review_cache: None,
            show_take: false,
            take_detail: None,
            proof: None,
            framing_draft: None,
            frame_drag: None,
            pan_image: false,
            anchor_drag: None,
            scene_open: false,
            negatives: [false; 4],
            hide_markers: false,
            framing: false,
            image_drag: None,
            thumbs: Default::default(),
            navigator: None,
            seek: None,
            pick_drag: None,
            at_end: false,
            first: 0,
            strips: Default::default(),
            strip_target: None,
            composite: false,
            guide_mode: 0,
            guide_layer: None,
            #[cfg(test)]
            candidate_point: None,

            page_drag: None,
            scroll_after: None,
            rail_grip: None,
            pan: None,
            open: None,
            size: 42,
            erase: false,
            color: COLORS[0].to_string(),
            line: None,
            preview: None,
            last: None,
            progress: None,
            pending: None,
            notice: String::new(),
            all: false,
            cursor: None,
        }
    }
}
struct FrameStrip {
    page: String,
    generation: u64,
    icons: Vec<Option<cpui::Bitmap>>,
}

impl FrameStrip {
    // Sample the existing thumbnail. The inspector never opens another source image.
    fn new(ed: &Editor, image: &atelier_native_lab::Preview) -> Self {
        let (w, h) = (image.width() as f64, image.height() as f64);
        let icons = ed
            .page()
            .panels
            .iter()
            .take(6)
            .map(|p| {
                let [x, y, width, height] = p.rect;
                let side = (width * w).min(height * h);
                if side < 2. {
                    return None;
                }
                let left = w * (x + width / 2.) - side / 2.;
                let top = h * (y + height / 2.) - side / 2.;
                let mut pixels = Vec::with_capacity(48 * 48 * 4);
                for row in 0..48 {
                    for col in 0..48 {
                        let u = (left + side * (col as f64 + 0.5) / 48.).clamp(0., w - 1.) as usize;
                        let v = (top + side * (row as f64 + 0.5) / 48.).clamp(0., h - 1.) as usize;
                        let i = (v * image.width() as usize + u) * 4;
                        pixels.extend_from_slice(&image.data()[i..i + 4]);
                    }
                }
                cpui::Bitmap::from_rgba(48, 48, pixels)
            })
            .collect();
        Self {
            page: ed.page().id.clone(),
            generation: ed.generation,
            icons,
        }
    }
}
impl Tools {
    pub(super) fn clear_thumbs(&mut self) {
        self.navigator = None;
        self.thumbs.clear();
        self.guide_layer = None;
    }
    // The storage layer moves the adopted take to the front. Keep its visual slot.
    pub(super) fn strip(&mut self, ed: &Editor) -> Vec<usize> {
        let Some(f) = ed.panel() else { return vec![] };
        let Some(name) = &f.image else { return vec![] };
        let target = (ed.page().id.clone(), f.id.clone());
        let changed = self.strip_target.as_ref() != Some(&target);
        if changed {
            self.strip_target = Some(target.clone());
        }
        let previous = self.strips.entry(target).or_default();
        let mut slots = std::collections::HashMap::<_, Vec<_>>::new();
        let keys: Vec<_> = std::iter::once((name, f.crop, f.generation.as_ref()))
            .chain(
                f.candidates
                    .iter()
                    .map(|v| (&v.image, v.crop, v.generation.as_ref())),
            )
            .map(|(image, crop, g)| format!("{image}:{crop:?}:{:?}", g.map(|v| v.seed)))
            .collect();
        for (i, key) in keys.iter().enumerate().rev() {
            slots.entry(key).or_default().push(i)
        }
        let mut order: Vec<_> = previous
            .iter()
            .filter_map(|key| slots.get_mut(key)?.pop())
            .collect();
        let mut added: Vec<_> = slots.into_values().flatten().collect();
        added.sort_unstable();
        order.extend(added);
        *previous = order.iter().map(|k| keys[*k].clone()).collect();
        if changed {
            self.seek = order.iter().position(|slot| *slot == 0);
        }
        order
    }
    pub(super) fn cycle(&mut self, ed: &mut Editor, forward: bool) {
        let order = self.strip(ed);
        if order.len() < 2 {
            return;
        }
        let cursor = order.iter().position(|slot| *slot == 0).unwrap();
        let new = if forward {
            (cursor + 1) % order.len()
        } else {
            (cursor + order.len() - 1) % order.len()
        };
        self.seek = Some(new);
        ed.choose(order[new] - 1)
    }

    pub(super) fn take_info(&mut self, ui: &mut Ui<'_>, ed: &mut Editor, studio: &mut Studio) {
        if std::mem::take(&mut self.show_take) {
            ui.open_dialog("take-info");
        }
        let Some((page, id, g)) = &self.take_detail else {
            return;
        };
        let height = (ui.window_size().1 - 230.).clamp(210., 490.);
        ui.dialog("take-info").w(540).children(|ui| {
            ui.row().w_fill().items_center().children(|ui| {
                ui.heading("生成记录");
                ui.text("").w_fill();
                if mini(ui, "关闭", Icon::Close, false) {
                    ui.close_dialog("take-info");
                }
            });
            ui.row().w_fill().items_center().gap(8).children(|ui| {
                ui.text(library::model_name(&g.model)).font_semibold();
                ui.text(format!(
                    "{} × {}   ·   {} 步   ·   CFG {}",
                    g.width, g.height, g.steps, g.scale
                ))
                .muted();
                ui.text("").w_fill();
                ui.text(format!("Seed {}", g.seed));
                ui.copy_button(g.seed.to_string());
            });
            ui.text(format!(
                "{}   ·   Rescale {:.2}",
                g.sampler,
                g.cfg_rescale.unwrap_or_default()
            ))
            .muted();
            ui.scroll().w_fill().h(height).gap(9).children(|ui| {
                let mut row = |title: &str, value: &str| {
                    if value.is_empty() {
                        return;
                    }
                    ui.row().items_center().w_fill().children(|ui| {
                        ui.text(title).font_semibold().w_fill();
                        ui.copy_button(value);
                    });
                    ui.text(value).text_size(13);
                };
                row("画面描述", &g.local_prompt);
                row("局部负面词", &g.local_negative);
                for a in &g.anchors {
                    row(&a.role.name, &a.role.prompt);
                    row("角色负面词", &a.role.negative);
                }
                row("完整正词", &g.prompt);
                row("完整负词", &g.negative);
            });
            let active = ed.page().id == *page && ed.panel().is_some_and(|f| f.id == *id);
            ui.row().w_fill().items_center().children(|ui| {
                ui.text("").w_fill();
                if ui
                    .button("恢复画面描述与局部负词")
                    .icon(Icon::Undo)
                    .disabled(!active)
                    .clicked()
                {
                    ed.frame_edit(|p| {
                        p.prompt = g.local_prompt.clone();
                        p.negative = g.local_negative.clone();
                    });
                    studio.changed(ed, false);
                    ui.close_dialog("take-info");
                }
            });
        });
        if !ui.is_dialog_open("take-info") {
            self.take_detail = None;
        }
    }
    pub fn tick(&mut self, ui: &mut Ui<'_>) {
        if let Some(rx) = &self.progress {
            let done = loop {
                match rx.try_recv() {
                    Ok(s) => self.notice = s,
                    Err(std::sync::mpsc::TryRecvError::Empty) => break false,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => break true,
                }
            };
            if done {
                self.progress = None
            } else {
                ui.request_repaint_after(Duration::from_millis(100))
            }
        }
    }
    pub fn busy(&self) -> bool {
        self.progress.is_some()
    }
    pub(super) fn export_page(&mut self, ed: &mut Editor, ui: &mut Ui<'_>) {
        self.switch(ed, Mode::Export);
        self.all = false;
        ui.show_file_dialog("out", cpui::FileDialog::open_folder().title("选择输出目录"));
    }
    pub fn frame_bounds(&self, ed: &Editor) -> Option<Box2> {
        if self.mode != Mode::Frames || ed.page().whole {
            return None;
        }
        let (b, _) = ed.view.paper()?;
        let [x, y, w, h] = self
            .frame_drag
            .map_or(ed.panel()?.rect, |d| d.4)
            .map(|v| v as f32);
        Some(Box2(b.0 + x * b.2, b.1 + y * b.3, w * b.2, h * b.3))
    }
    fn move_frame(&mut self, ed: &mut Editor, ui: &Ui<'_>, down: bool) -> bool {
        let (Some((x, y)), Some((paper, clip))) = (ui.pointer(), ed.view.paper()) else {
            self.frame_drag = None;
            self.image_drag = None;
            self.framing_draft = None;
            return false;
        };
        if ed.page().whole && !self.pan_image {
            if down
                && ui.input().pressed
                && let Some(Action::Panel(k)) = ed.action_at(x, y)
            {
                ed.view.active = k;
                return true;
            }
            return false;
        }
        if self.pan_image {
            if down
                && ui.input().pressed
                && self.image_drag.is_none()
                && clip.has(x, y)
                && paper.has(x, y)
            {
                if !ed.page().whole {
                    if let Some(Action::Panel(k)) = ed.action_at(x, y) {
                        ed.view.active = k;
                    } else {
                        return false;
                    }
                }
                if let Some(f) = ed.panel().filter(|f| f.image.is_some()) {
                    self.image_drag = Some((
                        ed.view.index,
                        ed.view.active,
                        x,
                        y,
                        f.framing.unwrap_or([1., 0.5, 0.5]),
                    ));
                }
            }
            let Some((i, k, x0, y0, base)) = self.image_drag else {
                return false;
            };
            if i != ed.view.index || k != ed.view.active || ed.panel().is_none() {
                self.image_drag = None;
                self.framing_draft = None;
                return false;
            }
            let rect = ed.panel().unwrap().rect;
            let dx = (x - x0) as f64 / (paper.2 as f64 * rect[2]);
            let dy = (y - y0) as f64 / (paper.3 as f64 * rect[3]);
            let next = ((x - x0).hypot(y - y0) > 1.).then(|| {
                [
                    base[0],
                    (base[1] - dx).clamp(0., 1.),
                    (base[2] - dy).clamp(0., 1.),
                ]
            });
            if down {
                if self.framing_draft != next {
                    self.last = None;
                }
                self.framing_draft = next;
            } else {
                self.image_drag = None;
                self.framing_draft = None;
                if let Some(pos) = next {
                    ed.frame_edit(|f| f.framing = Some(pos))
                }
            }
            return true;
        }
        if down
            && ui.input().pressed
            && self.frame_drag.is_none()
            && clip.has(x, y)
            && !ed.page().whole
        {
            let corner = self.frame_bounds(ed).and_then(|r| {
                [
                    (r.0, r.1),
                    (r.0 + r.2, r.1),
                    (r.0, r.1 + r.3),
                    (r.0 + r.2, r.1 + r.3),
                ]
                .iter()
                .position(|(u, v)| (u - x).hypot(v - y) < 10.)
            });
            if corner.is_none() {
                if let Some(Action::Panel(k)) = ed.action_at(x, y) {
                    ed.view.active = k;
                } else {
                    return false;
                }
            }
            if let Some(f) = ed.panel() {
                self.frame_drag = Some((ed.view.index, ed.view.active, x, y, f.rect, corner))
            }
        }
        let Some((i, k, x0, y0, _, corner)) = self.frame_drag else {
            return false;
        };
        if i != ed.view.index || k != ed.view.active {
            self.frame_drag = None;
            return false;
        }
        let mut r = ed.panel().unwrap().rect;
        let dx = ((x - x0) / paper.2) as f64;
        let dy = ((y - y0) / paper.3) as f64;
        if let Some(index) = corner {
            for (axis, shift) in [dx, dy].into_iter().enumerate() {
                if index & (1 << axis) == 0 {
                    let end = r[axis] + r[axis + 2];
                    r[axis] = (r[axis] + shift).min(end - 0.02).max(0.);
                    r[axis + 2] = end - r[axis]
                } else {
                    r[axis + 2] = (r[axis + 2] + shift).max(0.02).min(1. - r[axis])
                }
            }
        } else {
            r[0] = (r[0] + dx).max(0.).min(1. - r[2]);
            r[1] = (r[1] + dy).max(0.).min(1. - r[3]);
        }
        if down {
            if self.frame_drag.is_none_or(|d| d.4 != r) {
                self.last = None;
            }
            self.frame_drag = Some((i, k, x0, y0, r, corner))
        } else {
            self.frame_drag = None;
            ed.frame_edit(|f| f.rect = r)
        }
        true
    }
    pub fn anchors(&self, ed: &Editor) -> Vec<(usize, f32, f32)> {
        if self.mode != Mode::Frames || self.hide_markers {
            return vec![];
        }
        let Some((paper, clip)) = ed.view.paper() else {
            return vec![];
        };
        let Some(panel) = ed.page().panels.get(ed.view.active) else {
            return vec![];
        };
        let [x, y, w, h] = self
            .frame_drag
            .filter(|d| d.0 == ed.view.index && d.1 == ed.view.active)
            .map_or(panel.rect, |d| d.4);
        panel
            .anchors
            .iter()
            .enumerate()
            .filter_map(|(k, a)| {
                let [u, v] = self
                    .anchor_drag
                    .filter(|(i, j, n, _)| (*i, *j, *n) == (ed.view.index, ed.view.active, k))
                    .map(|d| d.3)
                    .unwrap_or(a.center);
                let px = paper.0 + paper.2 * (x + w * u) as f32;
                let py = paper.1 + paper.3 * (y + h * v) as f32;
                (a.enabled && clip.has(px, py)).then_some((k, px, py))
            })
            .collect()
    }
    pub fn anchor_input(
        &mut self,
        ed: &mut Editor,
        studio: &mut Studio,
        ui: &Ui<'_>,
        down: bool,
    ) -> bool {
        let Some((x, y)) = ui.pointer() else {
            self.anchor_drag = None;
            return false;
        };
        if self.mode == Mode::Frames
            && down
            && ui.input().pressed
            && let Some((n, _, _)) = self
                .anchors(ed)
                .iter()
                .find(|(_, u, v)| (x - u).hypot(y - v) < 11.)
                .copied()
        {
            studio.role = n;
            self.anchor_drag = Some((
                ed.view.index,
                ed.view.active,
                n,
                ed.page().panels[ed.view.active].anchors[n].center,
            ));
            return true;
        }
        let Some((i, j, k, last)) = self.anchor_drag else {
            return false;
        };
        if self.mode != Mode::Frames
            || i != ed.view.index
            || j != ed.view.active
            || ed
                .page()
                .panels
                .get(j)
                .and_then(|f| f.anchors.get(k))
                .is_none()
        {
            self.anchor_drag = None;
            return false;
        }
        if down && let Some((p, _)) = ed.view.paper() {
            let [u, v, w, h] = ed.page().panels[j].rect;
            let pt = [
                ((((x - p.0) / p.2) as f64 - u) / w).clamp(0., 1.),
                ((((y - p.1) / p.3) as f64 - v) / h).clamp(0., 1.),
            ];
            self.anchor_drag = Some((i, j, k, pt))
        } else {
            self.anchor_drag = None;
            if last != ed.page().panels[j].anchors[k].center {
                ed.change(|p| p.panels[j].anchors[k].center = last);
                studio.changed(ed, false)
            }
        }
        true
    }
    pub fn brush(&self) -> bool {
        matches!(self.mode, Mode::Draw | Mode::Mask)
    }
    pub(super) fn page_pointer(&mut self, ed: &mut Editor, ui: &mut Ui<'_>, hover: bool) -> bool {
        let n = ed.source.book.pages.len();
        let v = &mut ed.view;
        v.rail_hover = None;
        v.rail_insert = None;
        let Some((x, y)) = ui.pointer().filter(|_| !v.overview) else {
            self.page_drag = None;
            self.rail_grip = None;
            return false;
        };
        let h = ui.window_size().1;
        let over = hover && x >= 0. && x < v.rail - 4. && y >= 94.;
        let start = v.first_row(n);
        let max = n.saturating_sub(v.rows);
        let row = (h - 100.) / v.rows as f32;
        let target = start + (((y - 94.) / row).floor() as usize).min(v.rows - 1);
        if over && x >= v.rail - 12. && max > 0 && self.page_drag.is_none() {
            ui.set_cursor(cpui::CursorIcon::Pointer);
            if ui.input().pressed {
                let track = h - 104.;
                let thumb = (track * v.rows as f32 / n as f32).max(22.);
                let top = 99. + (track - thumb) * start as f32 / max as f32;
                self.rail_grip = Some(if (top..=top + thumb).contains(&y) {
                    y - top
                } else {
                    thumb / 2.
                });
            }
        }
        if let Some(grab) = self.rail_grip {
            let track = h - 104.;
            let thumb = (track * v.rows as f32 / n as f32).max(22.);
            v.rail_start = Some(
                (((y - 99. - grab) / (track - thumb)).clamp(0., 1.) * max as f32).round() as usize,
            );
            if !ui.input().down {
                self.rail_grip = None;
            }
            ui.request_repaint();
            return true;
        }
        if over
            && target < n
            && ui.input().pressed
            && !ed.held()
            && self.line.is_none()
            && self.frame_drag.is_none()
            && self.image_drag.is_none()
        {
            self.page_drag = Some((target, y));
            self.scroll_after = None;
        }
        let v = &mut ed.view;
        if over && target < n {
            ui.set_cursor(cpui::CursorIcon::Pointer);
            v.rail_hover = Some(target);
        }
        let Some((from, sy)) = self.page_drag else {
            return false;
        };
        let moved = (sy - y).abs() > 5.;
        let inside = x >= 0. && x < v.rail && y >= 94. && y < h;
        let insert = (start + ((y - 94.) / row).round() as usize).min(n);
        if !ui.input().down {
            self.page_drag = None;
            if inside && from < n {
                let to = insert - usize::from(insert > from);
                if moved && to != from {
                    ed.move_page(from, to)
                } else {
                    ed.navigate(Action::Goto(from))
                }
            }
        } else if moved && inside {
            v.rail_insert = Some(insert);
            let direction = if y < 121. {
                -1
            } else if y > h - 27. {
                1
            } else {
                0
            };
            if direction != 0 {
                let now = std::time::Instant::now();
                if self.scroll_after.is_none_or(|t| now >= t) {
                    v.rail_start = Some(start.saturating_add_signed(direction).min(max));
                    self.scroll_after = Some(now + Duration::from_millis(190));
                }
                ui.request_repaint_after(Duration::from_millis(45));
            } else {
                self.scroll_after = None;
            }
        }
        true
    }
    pub fn pointer(&mut self, ed: &mut Editor, ui: &Ui<'_>, down: bool) -> bool {
        self.cursor = None;
        if ui.input().middle_down
            && let Some(pt) = ui.pointer()
            && let Some((_, clip)) = ed.view.paper()
            && clip.has(pt.0, pt.1)
        {
            if let Some((x, y)) = self.pan.replace(pt) {
                ed.view.pan.0 += pt.0 - x;
                ed.view.pan.1 += pt.1 - y
            }
            return true;
        } else {
            self.pan = None
        }
        if self.mode == Mode::Frames {
            return self.move_frame(ed, ui, down);
        }
        if !self.brush() {
            return false;
        }
        if let Some((x, y)) = ui.pointer()
            && let Some((b, clip)) = ed.view.paper()
            && b.has(x, y)
            && clip.has(x, y)
        {
            self.cursor = Some((x, y));
            if ui.input().scroll != 0. && !ui.input().command {
                self.size = self
                    .size
                    .saturating_add_signed(if ui.input().scroll > 0. { 4 } else { -4 })
                    .clamp(2, 300)
            }
            if down {
                let s = self.line.get_or_insert_with(|| Stroke {
                    size: self.size as f64,
                    points: vec![],
                    erase: self.erase,
                    color: (!ed.mask_mode).then(|| self.color.clone()),
                });
                let pt = [((x - b.0) / b.2) as f64, ((y - b.1) / b.3) as f64];
                if s.points.last() != Some(&pt) {
                    s.points.push(pt);
                    self.last = None
                }
                return true;
            }
        }
        if let Some(s) = self.line.take() {
            ed.stroke(s);
            self.last = None;
            return true;
        }
        down
    }
    pub fn rendering(&self) -> bool {
        self.proof.as_ref().is_some_and(|p| p.busy)
    }
    fn live_preview(&mut self, ed: &Editor, cache: &Stream, key: (usize, u64, Mode)) -> bool {
        let rect = self
            .frame_drag
            .filter(|d| {
                d.0 == key.0 && d.1 == ed.view.active && ed.panel().is_some_and(|p| p.rect != d.4)
            })
            .map(|d| d.4);
        let active = match self.mode {
            Mode::Frames => rect.is_some() || self.framing_draft.is_some(),
            Mode::Draw => self.line.is_some(),
            _ => false,
        };
        let available = active && !ed.view.overview && cache.ready(key.0);
        if self
            .proof
            .as_ref()
            .is_some_and(|p| !available || p.key != key)
        {
            self.proof = None;
            self.preview = None;
            self.last = None;
        }
        if !available {
            return false;
        }
        let Some(base) = cache.get(key.0, false) else {
            return false;
        };
        let proof = self
            .proof
            .get_or_insert_with(|| Proof::new(ed, key, base.width(), base.height()));
        match proof.rx.try_recv() {
            Ok(img) => {
                self.preview = Some(img);
                proof.busy = false;
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                proof.busy = false;
                return false;
            }
            Err(_) => {}
        }
        if !proof.busy && self.last != Some(key) {
            let mut page = ed.page().clone();
            if let Some(f) = if page.whole {
                page.full.as_mut()
            } else {
                page.panels.get_mut(ed.view.active)
            } {
                if let Some(r) = rect {
                    f.rect = r;
                }
                if let Some(pos) = self.framing_draft {
                    f.framing = Some(pos);
                }
            }
            if let Some(s) = &self.line {
                page.ink.push(s.clone());
            }
            proof.busy = proof.tx.send(page).is_ok();
            self.last = Some(key);
        }
        true
    }
    pub fn refresh(&mut self, ed: &Editor, cache: &Stream) {
        let i = ed.view.index;
        if self.mode == Mode::Frames
            && !ed.view.overview
            && (2..=6).contains(&ed.page().panels.len())
            && self
                .navigator
                .as_ref()
                .is_none_or(|v| v.page != ed.page().id || v.generation != ed.generation)
            && let Some(image) = cache.get(i, true)
        {
            self.navigator = Some(FrameStrip::new(ed, image));
        }
        let guide = self.mode == Mode::Frames
            && ed.page().whole
            && ed.page().guide.unwrap_or_default() > 0.
            && !ed.view.overview
            && self.guide_mode > 0;
        if !guide {
            self.guide_layer = None
        } else if self
            .guide_layer
            .as_ref()
            .is_none_or(|v| (v.0, v.1, v.2) != (i, ed.generation, self.guide_mode))
        {
            self.guide_layer = None;
            if let Some(panel) = ed.panel()
                && let Ok(g) = spec::preview(ed.page(), panel)
                && let Ok(bytes) = atelier_native_lab::guide(ed.page(), g.width, g.height)
                && let Ok(mut pix) = atelier_native_lab::Preview::decode_png(&bytes)
            {
                if self.guide_mode == 2 {
                    for px in pix.data_mut().as_chunks_mut::<4>().0 {
                        let a = 255 - px[0];
                        px.copy_from_slice(&[0, a / 2, a, a]);
                    }
                }
                self.guide_layer = Some((i, ed.generation, self.guide_mode, pix))
            }
        }
        let key = (i, ed.generation, self.mode);
        if self.live_preview(ed, cache, key) {
            return;
        }
        if ed.view.overview
            || !ed.mask_mode
            || !cache.ready(i)
            || (self.line.is_none() && (!ed.mask_mode || ed.page().mask.is_empty()))
        {
            self.preview = None;
            self.last = None;
            return;
        }
        if self.last == Some(key) {
            return;
        }
        if let Some(base) = cache.get(i, false) {
            let mut img = base.clone();
            let mut p = ed.page().clone();
            if let Some(line) = &self.line {
                p.mask.push(line.clone())
            }
            paint::mosaic(&mut img, &p);
            self.preview = Some(img);
            self.last = Some(key)
        }
    }
    pub fn radius(&self, ed: &Editor) -> f32 {
        ed.view.paper().map_or(1., |(p, _)| {
            self.size as f32 * p.2 / ed.page().width as f32 * 0.5
        })
    }
    fn start(&mut self, ed: &Editor, out: PathBuf, indices: Vec<usize>) {
        let (tx, rx) = channel();
        self.progress = Some(rx);
        let mut book = manga_core::Book {
            title: ed.source.book.title.clone(),
            pages: Vec::new(),
        };
        book.pages = indices.iter().map(|i| ed.source.page(*i).clone()).collect();
        let root = ed.root.clone();
        self.notice = "正在导出…".into();
        std::thread::spawn(move || {
            let run = || -> Result<(), String> {
                let src = Source::from_book(book)?.with_assets(&root);
                for (k, i) in indices.iter().enumerate() {
                    paint::export(&src, k, *i, &root, &out)?;
                    let _ = tx.send(format!("已导出 {} / {} 页", k + 1, indices.len()));
                }
                Ok(())
            };
            let result =
                run().map_or_else(|e| e, |_| format!("已导出 {} 页 · 两套 PNG", indices.len()));
            let _ = tx.send(result);
        });
    }
    fn output(&mut self, ed: &mut Editor, ui: &mut Ui<'_>, studio: &mut Studio) {
        ui.text("原稿  /  打码稿").muted();
        ui.text(paint::filename(ed.view.index, ed.page()));
        for (all, label) in [(false, "导出当前页…"), (true, "导出全书…")] {
            if ui
                .button(label)
                .w_fill()
                .disabled(self.progress.is_some())
                .clicked()
            {
                self.all = all;
                self.pending = None;
                ui.show_file_dialog("out", cpui::FileDialog::open_folder().title("选择输出目录"));
            }
        }
        if let Some(path) = ui.file_dialog_result("out").and_then(|r| r.first()) {
            let ids: Vec<_> = if self.all {
                (0..ed.source.book.pages.len()).collect()
            } else {
                vec![ed.view.index]
            };
            match paint::preflight(&ed.source, &ids, &ed.root) {
                Ok(()) => {
                    self.pending = Some((path.clone(), ids));
                    self.notice.clear()
                }
                Err(e) => self.notice = e,
            }
        }
        if let Some((path, ids)) = &self.pending {
            ui.text(path.display().to_string());
            let mut count = 0;
            for i in ids {
                for sub in ["原稿", "打码稿"] {
                    let dest = path.join(sub).join(paint::filename(*i, ed.source.page(*i)));
                    if dest.exists() {
                        count += 1;
                        if count <= 2 {
                            ui.text(dest.display().to_string()).muted();
                        }
                    }
                }
            }
            if ui
                .button(if count == 0 {
                    "开始导出".to_owned()
                } else {
                    format!("替换 {count} 个同名文件并导出")
                })
                .primary()
                .clicked()
            {
                let (out, ids) = self.pending.take().unwrap();
                self.start(ed, out, ids)
            } else if ui.button("取消").clicked() {
                self.pending = None
            }
        }
        if ui
            .button(if studio.prefs.notes {
                "✓ 归档保留生成记录"
            } else {
                "归档保留生成记录"
            })
            .small()
            .clicked()
        {
            studio.prefs.notes = !studio.prefs.notes;
            studio.save_settings()
        }
        if ui
            .button("精简归档…")
            .disabled(self.busy())
            .w_fill()
            .clicked()
        {
            ui.show_file_dialog("archive", cpui::FileDialog::open_folder())
        }
        if let Some(dir) = ui.file_dialog_result("archive").and_then(|v| v.first())
            && ed.save()
        {
            let out = dir.join(format!("Archive-r{}", ed.revision));
            self.notice = match manga_core::archive(&ed.root, &out, ed.revision, studio.prefs.notes)
            {
                Ok(_) => format!("已归档到 {}", out.display()),
                Err(e) => e.to_string(),
            }
        }
        if ui.button("保存手动版本").w_fill().clicked() && ed.checkpoint() {
            self.notice = format!("已保留 r{}", ed.revision)
        }
    }
    pub fn switch(&mut self, ed: &mut Editor, m: Mode) {
        ed.end_drag();
        self.mode = m;
        self.review_cache = None;
        self.frame_drag = None;
        self.image_drag = None;
        self.framing_draft = None;
        self.line = None;
        self.preview = None;
        self.proof = None;
        self.last = None;
        ed.mask_mode = m == Mode::Mask;
        if m != Mode::Edit {
            ed.group.clear();
            ed.selected = None
        }
        self.pending = None;
    }
    pub fn tabs(
        &mut self,
        ui: &mut Ui<'_>,
        ed: &mut Editor,
        input: &mut bool,
        epoch: u64,
        studio: &mut Studio,
    ) -> bool {
        if !self.notice.is_empty() {
            ui.text(&self.notice).muted();
        }
        *input = false;
        match self.mode {
            Mode::Edit => return false,
            Mode::Frames => frames(ui, ed, input, epoch, self, studio),
            Mode::Export => self.output(ed, ui, studio),
            Mode::Draw | Mode::Mask => {
                ui.segmented(&mut self.erase).w_fill().children(|g| {
                    g.item(false, "画笔").icon(Icon::Brush);
                    g.item(true, "橡皮").icon(Icon::Eraser);
                });
                let fill = ui.theme().surface;
                ui.column()
                    .w_fill()
                    .bg(fill)
                    .rounded_lg()
                    .p(12)
                    .gap(9)
                    .children(|ui| {
                        ui.row().w_fill().items_center().children(|ui| {
                            ui.text("笔刷大小").font_semibold().w_fill();
                            ui.text(format!("{} px", self.size));
                        });
                        ui.slider(&mut self.size, 2..=300).w_fill();
                        ui.row().w_fill().gap(4).children(|ui| {
                            for n in [8, 16, 32, 64, 128] {
                                if ui.button(n).small().w_fill().clicked() {
                                    self.size = n;
                                }
                            }
                        });
                        if ed.mask_mode {
                            let mut grid = ed.page().grid.unwrap_or(14);
                            ui.row().w_fill().items_center().children(|ui| {
                                ui.text("马赛克格宽").w_fill();
                                if mini(ui, "减小格宽", Icon::Minus, grid <= 2) {
                                    grid -= 1;
                                }
                                ui.text(format!("{grid} px"));
                                if mini(ui, "增大格宽", Icon::Plus, grid >= 256) {
                                    grid += 1;
                                }
                                if mini(ui, "恢复 14 px", Icon::Undo, false) {
                                    grid = 14;
                                }
                            });
                            ui.slider(&mut grid, 2..=256).w_fill();
                            if grid != ed.page().grid.unwrap_or(14) {
                                ed.change(|p| p.grid = Some(grid));
                            }
                        } else {
                            ui.row().w_fill().items_center().gap(10).children(|ui| {
                                super::typeset::swatch(ui, "笔色", &mut self.color);
                                ui.text("").w_fill();
                                if mini(ui, "恢复墨色", Icon::Undo, false) {
                                    self.color = COLORS[0].to_owned();
                                }
                            });
                        }
                    });
                if ed.mask_mode {
                    ui.row().w_fill().items_center().children(|ui| {
                        ui.text(format!("第 {} 页", ed.view.index + 1))
                            .font_semibold()
                            .w_fill();
                        ui.text(match paint::status(ed.page()) {
                            Some(ReviewState::Passed) => "已通过",
                            Some(ReviewState::Rework) => "待返修",
                            None => "未检查",
                        })
                        .muted();
                    });
                    ui.row().w_fill().gap(7).children(|ui| {
                        if ui.button("标记返修").outline().clicked() {
                            ed.review(ReviewState::Rework)
                        }
                        if ui
                            .button("通过并继续")
                            .icon(Icon::Check)
                            .primary()
                            .w_fill()
                            .clicked()
                        {
                            ed.review(ReviewState::Passed)
                        }
                    });
                    if self
                        .review_cache
                        .as_ref()
                        .is_none_or(|(generation, _)| *generation != ed.generation)
                    {
                        self.review_cache = Some((
                            ed.generation,
                            ed.source.book.pages.iter().map(paint::status).collect(),
                        ));
                    }
                    let states = &self.review_cache.as_ref().unwrap().1;
                    let total = states.len();
                    let passed = states
                        .iter()
                        .filter(|r| **r == Some(ReviewState::Passed))
                        .count();
                    let issues = states
                        .iter()
                        .enumerate()
                        .filter(|(_, r)| **r == Some(ReviewState::Rework))
                        .map(|(i, _)| i)
                        .collect::<Vec<_>>();
                    let left = total - passed - issues.len();
                    let surface = ui.theme().surface;
                    ui.column()
                        .w_fill()
                        .p(11)
                        .gap(9)
                        .bg(surface)
                        .rounded_lg()
                        .children(|ui| {
                            ui.row().w_fill().items_center().children(|ui| {
                                ui.text("整话复查").font_semibold().w_fill();
                                ui.text(format!("已通过  {passed} / {total}")).muted();
                            });
                            ui.progress(passed as f64 / total.max(1) as f64).w_fill();
                            ui.row().w_fill().gap(6).children(|ui| {
                                for (title, rework, n) in
                                    [("未检查", false, left), ("待返修", true, issues.len())]
                                {
                                    if ui
                                        .button(format!("{title}  {n}"))
                                        .icon(Icon::ChevronRight)
                                        .small()
                                        .disabled(n == 0)
                                        .w_fill()
                                        .clicked()
                                        && let Some(i) = (1..=total)
                                            .map(|d| (ed.view.index + d) % total)
                                            .find(|&i| {
                                                if rework {
                                                    states[i] == Some(ReviewState::Rework)
                                                } else {
                                                    states[i].is_none()
                                                }
                                            })
                                    {
                                        ed.navigate(Action::Goto(i));
                                    }
                                }
                            });
                        });
                    if !issues.is_empty() {
                        ui.text("返修页").font_semibold();
                        for i in issues {
                            let label = format!("P{:02}   {}", i + 1, ed.source.page(i).title);
                            if ui.button(label).w_fill().small().clicked() {
                                ed.navigate(Action::Goto(i));
                            }
                        }
                    }
                } else {
                    ui.row().w_fill().items_center().children(|ui| {
                        ui.text(format!("本页笔迹    {}", ed.page().ink.len()))
                            .muted()
                            .w_fill();
                        if mini(ui, "撤销", Icon::Undo, false) {
                            ed.undo(false);
                        }
                        if mini(ui, "重做", Icon::Redo, false) {
                            ed.undo(true);
                        }
                    });
                }
            }
        }
        true
    }
}
fn neg_toggle(ui: &mut Ui<'_>, on: &mut bool, value: &str) {
    let button = ui
        .button(if value.trim().is_empty() {
            "负词"
        } else {
            "负词 •"
        })
        .small();
    let r = if *on {
        button.primary()
    } else {
        button.ghost()
    }
    .response();
    ui.tooltip(
        &r,
        if *on {
            "收起负面词"
        } else {
            "展开负面词"
        },
    );
    if r.clicked() {
        *on = !*on
    }
}
#[allow(clippy::too_many_arguments)]
pub(super) fn words(
    ui: &mut Ui<'_>,
    studio: &mut Studio,
    input: &mut bool,
    value: &mut String,
    model: &str,
    key: impl std::hash::Hash,
    slot: usize,
    height: i32,
) {
    ui.key(key, |ui| {
        studio.hints[slot].before_field(ui, value);
        let r = ui.textarea(value).w_fill().h(height).response();
        *input |= r.focused();
        if slot == 1 {
            studio.prompt_rect = Some(r.rect());
            if std::mem::take(&mut studio.prompt_focus) {
                ui.focus(&r);
                *input = true;
            }
        }
        studio.hints[slot].show(ui, value, &studio.prefs, model, &r);
    });
}
fn actor_inspector(
    ui: &mut Ui<'_>,
    ed: &mut Editor,
    studio: &mut Studio,
    tools: &mut Tools,
    input: &mut bool,
    epoch: u64,
    model: &str,
) {
    let j = ed.view.active;
    let Some(panel) = ed.page().panels.get(j).cloned() else {
        return;
    };
    let count = panel.anchors.len();
    ui.row().items_center().w_fill().gap(3).children(|ui| {
        ui.text(format!("角色锚点  {count}"))
            .font_semibold()
            .w_fill();
        if mini(
            ui,
            "显示或隐藏画布锚点",
            if tools.hide_markers {
                Icon::EyeOff
            } else {
                Icon::Eye
            },
            count == 0,
        ) {
            tools.hide_markers = !tools.hide_markers;
        }
        if ui.button("角色").small().icon(Icon::Plus).ghost().clicked() {
            studio.add_role(ed, spec::recipe());
        }
        let lib = ui.button("角色库").small().response();
        ui.popover(&lib).children(|ui| {
            ui.column().w(231).gap(4).children(|ui| {
                ui.scroll()
                    .w_fill()
                    .h((studio.prefs.roles.len() as f32 * 32.).clamp(32., 224.))
                    .children(|ui| {
                        if studio.prefs.roles.is_empty() {
                            ui.text("暂无收藏").muted();
                        }
                        for r in studio.prefs.roles.clone() {
                            if ui.button(&r.name).ghost().small().w_fill().clicked() {
                                studio.add_role(ed, r);
                                ui.close_popover();
                            }
                        }
                    });
                if ui.button("管理角色与参考").w_fill().small().clicked() {
                    studio.section = Section::Roles;
                    ui.close_popover();
                }
            });
        });
    });
    if count == 0 || ed.page().panels[j].anchors.len() != count {
        return;
    }
    studio.role = studio.role.min(count - 1);
    for (row, group) in panel.anchors.chunks(3).enumerate() {
        ui.segmented(&mut studio.role).w_fill().children(|g| {
            for (col, a) in group.iter().enumerate() {
                let no = row * 3 + col;
                let name = a
                    .role
                    .name
                    .chars()
                    .take(if group.len() == 3 { 3 } else { 5 })
                    .collect::<String>();
                g.item(
                    no,
                    format!("{}  {name}{}", no + 1, if a.enabled { "" } else { " · 停" }),
                );
            }
        });
    }
    let k = studio.role;
    let a = &panel.anchors[k];
    let mut actor = a.clone();
    let mut remove = false;
    ui.key((&ed.page().id, &panel.id, &a.id, epoch), |ui| {
        ui.row().w_fill().items_center().gap(3).children(|ui| {
            *input |= ui
                .text_input(&mut actor.role.name)
                .placeholder("角色名")
                .w_fill()
                .response()
                .focused();
            let enabled = ui.switch(&mut actor.enabled, "").response();
            ui.tooltip(
                &enabled,
                if actor.enabled {
                    "停用角色"
                } else {
                    "启用角色"
                },
            );
            if mini(
                ui,
                "收藏到角色库",
                Icon::Save,
                actor.role.name.trim().is_empty(),
            ) {
                studio.save_role(actor.role.clone());
            }
            if mini(ui, "移除本格角色", Icon::Trash, false) {
                remove = true
            }
        });
        words(
            ui,
            studio,
            input,
            &mut actor.role.prompt,
            model,
            "actor",
            2,
            70,
        );
        ui.row().w_fill().items_center().gap(4).children(|ui| {
            for (label, position) in ["X", "Y"].into_iter().zip(&mut actor.center) {
                ui.text(label).muted();
                let mut percent = (*position * 100.).round() as i32;
                let r = ui
                    .number_input(&mut percent, 0..=100)
                    .small()
                    .w(58)
                    .suffix("%")
                    .no_steppers()
                    .response();
                *input |= r.focused();
                if r.changed() {
                    *position = percent as f64 / 100.;
                }
            }
            ui.text("").w_fill();
            ui.copy_button(&actor.role.prompt);
            if mini(
                ui,
                "清空角色提示词",
                Icon::Trash,
                actor.role.prompt.is_empty(),
            ) {
                actor.role.prompt.clear();
            }
            neg_toggle(ui, &mut tools.negatives[3], &actor.role.negative);
        });
        if tools.negatives[3] {
            words(
                ui,
                studio,
                input,
                &mut actor.role.negative,
                model,
                "actor-neg",
                7,
                52,
            );
        }
    });
    if remove {
        ed.change(|p| {
            p.panels[j].anchors.remove(k);
        });
        studio.role = k.min(count.saturating_sub(2));
        studio.changed(ed, false)
    } else if actor != *a {
        let field = if actor.role.name != a.role.name {
            "name"
        } else if actor.role.prompt != a.role.prompt {
            "prompt"
        } else if actor.role.negative != a.role.negative {
            "negative"
        } else {
            ""
        };
        if field.is_empty() {
            ed.change(|p| p.panels[j].anchors[k] = actor)
        } else {
            ed.prompt_change(format!("anchor:{}:{}:{field}", panel.id, a.id), |p| {
                p.panels[j].anchors[k] = actor
            })
        }
        studio.changed(ed, false)
    }
}
fn frames(
    ui: &mut Ui<'_>,
    ed: &mut Editor,
    input: &mut bool,
    epoch: u64,
    tools: &mut Tools,
    studio: &mut Studio,
) {
    let i = ed.view.index;
    let mut whole = ed.page().whole;
    ui.row().w_fill().gap(2).items_center().children(|ui| {
        if !whole {
            ui.segmented(&mut tools.pan_image).small().children(|g| {
                g.item(false, "画框");
                g.item(true, "移图");
            });
            if super::mini(ui, "添加画格", Icon::Plus, false) {
                ed.add_frame(false)
            }
            if super::mini(ui, "复制格", Icon::Files, ed.panel().is_none()) {
                ed.add_frame(true)
            }
            if super::mini(ui, "删除格", Icon::Trash, ed.panel().is_none()) {
                ed.delete_frame()
            }
            ui.text("").w_fill();
        } else {
            ui.switch(&mut tools.pan_image, "移动底图");
            ui.text("").w_fill();
        }
        if ui.segmented(&mut whole).small().children(|g| {
            g.item(false, "逐格");
            g.item(true, "整页");
        }) {
            tools.pan_image = false;
            tools.guide_mode = 0;
            if whole {
                ed.change(|p| {
                    if p.full.is_none() {
                        let id = (1..)
                            .map(|i| format!("whole-{i}"))
                            .find(|id| {
                                !p.panels.iter().any(|f| f.id == *id)
                                    && !p.bubbles.iter().any(|b| b.id == *id)
                            })
                            .unwrap();
                        p.full = Some(atelier_native_lab::editor::blank_panel(
                            id,
                            [0., 0., 1., 1.],
                        ))
                    }
                    p.whole = true
                })
            } else {
                ed.change(|p| p.whole = false);
                ed.view.active = 0
            }
        }
    });
    if ed.page().whole {
        let mut guide = ed.page().guide.unwrap_or_default();
        ui.text(format!("构图引导 {:.2}", guide));
        ui.slider(&mut guide, 0.0..=1.0).w_fill();
        if guide != ed.page().guide.unwrap_or_default() {
            ed.change(|p| p.guide = (guide > 0.).then_some(guide))
        }
        if guide > 0. {
            ui.segmented(&mut tools.guide_mode)
                .small()
                .w_fill()
                .children(|g| {
                    g.item(0, "成图");
                    g.item(1, "引导图");
                    g.item(2, "叠加对照");
                });
        } else {
            tools.guide_mode = 0
        }
    }
    {
        let total = ed.page().panels.len();
        let filled = ed
            .page()
            .panels
            .iter()
            .filter(|p| p.image.is_some())
            .count();
        let side = studio
            .prefs
            .sidebar
            .unwrap_or(if ui.window_size().0 >= 1300. {
                398.
            } else if ui.window_size().0 >= 1150. {
                352.
            } else {
                304.
            });
        let show_images = (2..=6).contains(&total) && side >= 36. + total as f32 * 55.;
        let icons = tools
            .navigator
            .as_ref()
            .filter(|v| v.page == ed.page().id && v.generation == ed.generation);
        for start in (0..total).step_by(6) {
            ui.row().w_fill().gap(4).items_center().children(|ui| {
                if !show_images {
                    ui.text(if start == 0 { "画格" } else { "" }).muted().w(30);
                }
                for k in start..(start + 6).min(total) {
                    let panel = &ed.page().panels[k];
                    let missing = !ed.page().whole && panel.image.is_none();
                    let button = if show_images {
                        let button = ui.button(k + 1).w_fill().icon_size(24).icon_gap(4);
                        if missing {
                            button.icon(Icon::Image).icon_size(16)
                        } else if let Some(img) =
                            icons.and_then(|v| v.icons.get(k)).and_then(Option::as_ref)
                        {
                            button.icon(img)
                        } else {
                            button
                        }
                    } else {
                        ui.button(format!("{:02}", k + 1)).w(32).small()
                    };
                    let r = if ed.view.active == k {
                        button.primary()
                    } else if missing {
                        button.outline()
                    } else {
                        button
                    }
                    .response();
                    let status = if ed.page().whole {
                        "整页构图".to_owned()
                    } else if missing {
                        "缺图".to_owned()
                    } else {
                        format!("{} 张", 1 + panel.candidates.len())
                    };
                    let prompt = panel.prompt.chars().take(86).collect::<String>();
                    ui.tooltip(&r, format!("第 {} 格  ·  {status}\n{prompt}", k + 1));
                    if r.clicked() {
                        ed.view.active = k;
                        studio.role = 0;
                    }
                }
                if !show_images && start == 0 && !ed.page().whole && filled < total && total < 6 {
                    ui.text("").w_fill();
                    ui.text(format!("缺 {}", total - filled))
                        .muted()
                        .text_size(12);
                }
            });
        }
    }

    let model = ed
        .page()
        .artist
        .as_ref()
        .and_then(|a| a.params.as_ref())
        .map_or(spec::MODELS[0].1, |a| a.model.as_str())
        .to_owned();
    let surface = ui.theme().surface;
    let line = ui.theme().border;
    ui.column().w_fill().h(1).bg(line).children(|_| {});
    ui.column().w_fill().gap(5).p(0).children(|ui| {
        let scene = &ed.page().scene;
        ui.row().items_center().w_fill().gap(5).children(|ui| {
            if ui
                .button("本页场景")
                .small()
                .ghost()
                .icon(if tools.scene_open {
                    Icon::ChevronDown
                } else {
                    Icon::ChevronRight
                })
                .clicked()
            {
                tools.scene_open = !tools.scene_open;
            }
            if !tools.scene_open {
                let summary = scene.split_whitespace().collect::<Vec<_>>().join(" ");
                let short = if summary.is_empty() {
                    "未填写".into()
                } else if summary.chars().count() > 19 {
                    format!("{}…", summary.chars().take(18).collect::<String>())
                } else {
                    summary
                };
                let r = ui.button(short).ghost().small().w_fill().response();
                if r.clicked() {
                    tools.scene_open = true;
                }
                if !scene.is_empty() {
                    ui.tooltip(&r, scene);
                }
            } else {
                ui.text("").w_fill();
                ui.copy_button(scene);
            }
            neg_toggle(ui, &mut tools.negatives[0], &ed.page().scene_negative);
        });
        if tools.scene_open {
            let mut value = scene.clone();
            words(
                ui,
                studio,
                input,
                &mut value,
                &model,
                (i, "scene", epoch),
                0,
                56,
            );
            if value != *scene {
                ed.prompt_change("scene".into(), |p| p.scene = value);
                studio.changed(ed, true)
            }
        }
        if tools.negatives[0] {
            let mut value = ed.page().scene_negative.clone();
            ui.text("本页负面词").muted();
            words(
                ui,
                studio,
                input,
                &mut value,
                &model,
                (i, "scene-neg", epoch),
                4,
                52,
            );
            if value != ed.page().scene_negative {
                ed.prompt_change("scene-neg".into(), |p| p.scene_negative = value);
                studio.changed(ed, true)
            }
        }
    });
    let Some(f) = ed.panel().cloned() else { return };
    ui.column()
        .w_fill()
        .rounded_lg()
        .p(9)
        .gap(6)
        .bg(surface)
        .children(|ui| {
            let title = if whole {
                "整页描述".to_string()
            } else {
                format!("画面描述  {:02}", ed.view.active + 1)
            };
            let mut value = f.prompt.clone();
            ui.row().items_center().gap(2).w_fill().children(|ui| {
                ui.text(title).font_semibold().w_fill();
                if mini(ui, "导入图片", Icon::FolderOpen, false) {
                    ui.show_file_dialog(
                        "pic",
                        cpui::FileDialog::open_files()
                            .filter("图片", &["png", "jpg", "jpeg", "webp", "svg"]),
                    );
                }
                if mini(ui, "调整取景", Icon::Crop, f.image.is_none()) {
                    tools.framing = !tools.framing;
                }
                ui.copy_button(&f.prompt);
                if mini(ui, "清空画面描述", Icon::Trash, f.prompt.is_empty()) {
                    value.clear();
                }
                neg_toggle(ui, &mut tools.negatives[1], &f.negative);
            });
            words(
                ui,
                studio,
                input,
                &mut value,
                &model,
                (i, &f.id, "prompt", epoch),
                1,
                if whole { 62 } else { 76 },
            );
            if value != f.prompt {
                ed.panel_prompt(false, value);
                studio.changed(ed, false)
            }
            if tools.negatives[1] {
                let mut v = f.negative.clone();
                ui.text(if whole {
                    "整页负面词"
                } else {
                    "本格负面词"
                })
                .muted();
                words(
                    ui,
                    studio,
                    input,
                    &mut v,
                    &model,
                    (i, &f.id, "neg", epoch),
                    5,
                    54,
                );
                if v != f.negative {
                    ed.panel_prompt(true, v);
                    studio.changed(ed, false)
                }
            }
            if let Some(paths) = ui.file_dialog_result("pic")
                && let Err(e) = ed.import_many(paths)
            {
                ed.error = e
            }
            if f.image.is_some() && (tools.framing || tools.pan_image) {
                let mut pos = f.framing.unwrap_or([1., 0.5, 0.5]);
                ui.row().w_fill().items_center().children(|ui| {
                    ui.text("取景").font_semibold().w_fill();
                    if mini(ui, "还原取景", Icon::Undo, false) {
                        pos = [1., 0.5, 0.5];
                    }
                });
                for (j, label) in ["缩放", "水平", "垂直"].iter().enumerate() {
                    ui.row().w_fill().items_center().gap(8).children(|ui| {
                        ui.text(*label).muted();
                        let range = if j == 0 { 100..=500 } else { 0..=100 };
                        let mut percent = (pos[j] * 100.).round() as i32;
                        let change = ui.slider(&mut percent, range.clone()).w_fill().changed();
                        let r = ui
                            .number_input(&mut percent, range)
                            .no_steppers()
                            .small()
                            .w(65)
                            .suffix("%")
                            .response();
                        *input |= r.focused();
                        if change || r.changed() {
                            pos[j] = percent as f64 / 100.;
                        }
                    });
                }
                if pos != f.framing.unwrap_or([1., 0.5, 0.5]) {
                    ed.frame_edit(|t| t.framing = Some(pos));
                }
            }
            if whole && let Some(local) = ed.page().panels.get(ed.view.active).cloned() {
                let k = ed.view.active;
                ui.row().w_fill().items_center().children(|ui| {
                    ui.text(format!("第 {} 格 · 局部描述", k + 1))
                        .font_semibold()
                        .w_fill();
                    ui.copy_button(&local.prompt);
                    neg_toggle(ui, &mut tools.negatives[2], &local.negative);
                });
                let mut v = local.prompt.clone();
                words(
                    ui,
                    studio,
                    input,
                    &mut v,
                    &model,
                    (i, &local.id, "local", epoch),
                    3,
                    64,
                );
                if v != local.prompt {
                    ed.prompt_change(format!("local:{}", local.id), |p| p.panels[k].prompt = v);
                    studio.changed(ed, true)
                }
                if tools.negatives[2] {
                    let mut neg = local.negative.clone();
                    ui.text("局部负面词").muted();
                    words(
                        ui,
                        studio,
                        input,
                        &mut neg,
                        &model,
                        (i, &local.id, "local-neg", epoch),
                        6,
                        52,
                    );
                    if neg != local.negative {
                        ed.prompt_change(format!("local-neg:{}", local.id), |p| {
                            p.panels[k].negative = neg
                        });
                        studio.changed(ed, true)
                    }
                }
            }
        });
    ui.column()
        .w_fill()
        .rounded_lg()
        .p(9)
        .gap(6)
        .bg(surface)
        .children(|ui| {
            actor_inspector(ui, ed, studio, tools, input, epoch, &model);
        });
    if ui
        .button("组合预览")
        .icon(if tools.composite {
            Icon::ChevronDown
        } else {
            Icon::ChevronRight
        })
        .small()
        .ghost()
        .w_fill()
        .clicked()
    {
        tools.composite = !tools.composite;
    }
    if tools.composite {
        match spec::preview(ed.page(), &f) {
            Err(err) => {
                ui.text(err).muted();
            }
            Ok(g) => {
                let bg = ui.theme().surface;
                ui.column()
                    .w_fill()
                    .rounded_md()
                    .bg(bg)
                    .gap(6)
                    .p(10)
                    .children(|ui| {
                        ui.text(format!(
                            "{} · {} × {} · {} 步",
                            library::model_name(&g.model),
                            g.width,
                            g.height,
                            g.steps
                        ))
                        .font_semibold();
                        for (label, content) in std::iter::once(("正词", &g.prompt))
                            .chain(std::iter::once(("负词", &g.negative)))
                            .chain(g.anchors.iter().flat_map(|a| {
                                [
                                    (a.role.name.as_str(), &a.role.prompt),
                                    ("角色负词", &a.role.negative),
                                ]
                            }))
                        {
                            if content.is_empty() {
                                continue;
                            }
                            ui.row().w_fill().items_center().children(|ui| {
                                ui.text(label).muted().w_fill();
                                ui.copy_button(content);
                            });
                            ui.text(content).text_size(13);
                        }
                    });
            }
        }
    }
    if let Some(g) = &f.generation {
        ui.text(format!(
            "{} · Seed {} · {} 步",
            library::model_name(&g.model),
            g.seed,
            g.steps
        ))
        .muted();
        if ui
            .button("查看采用稿生成记录")
            .icon(Icon::Eye)
            .small()
            .w_fill()
            .clicked()
        {
            tools.take_detail = Some((ed.page().id.clone(), f.id.clone(), g.clone()));
            tools.show_take = true;
        }
    }
    if ui
        .button("角色与精准参考")
        .icon(Icon::Locate)
        .outline()
        .w_fill()
        .clicked()
    {
        studio.section = Section::Roles
    }
}

pub(super) fn candidates(
    ui: &mut Ui<'_>,
    ed: &mut Editor,
    tools: &mut Tools,
    studio: &mut Studio,
) -> bool {
    let mut copied = false;
    let Some(f) = ed.panel().cloned() else {
        return false;
    };
    if f.image.is_some() && !f.candidates.is_empty() {
        let (_, h) = ui.window_size();
        let limit = (h - 535.).clamp(135., 290.);
        let height = studio.prefs.picks.unwrap_or(136.).clamp(110., limit);
        let grip = ui.custom_area(82, Sizing::FILL, 9).opaque().response();
        if grip.hovered() || tools.pick_drag.is_some() {
            ui.set_cursor(cpui::CursorIcon::ResizeVertical);
        }
        if grip.double_clicked() {
            studio.prefs.picks = None;
            tools.pick_drag = None;
            studio.save_settings();
            ui.request_repaint();
        } else if grip.pressed()
            && ui.input().pressed
            && let Some((_, y)) = ui.pointer()
        {
            tools.pick_drag = Some((height, y));
        }
        if let Some((old, y)) = tools.pick_drag {
            if let Some((_, now)) = ui.pointer() {
                studio.prefs.picks = Some((old + y - now).round().clamp(110., limit));
            }
            if !ui.input().down {
                tools.pick_drag = None;
                studio.save_settings();
            }
            ui.request_repaint();
        }
        let th = height - 60.;
        let aspect = (f.rect[2] * ed.page().width as f64) / (f.rect[3] * ed.page().height as f64);
        let tw = (th * (aspect as f32).clamp(0.7, 1.45)).round().min(168.);
        let step = tw + 5.;
        let order = tools.strip(ed);
        let count = order.len();
        let mut shift = 0.;
        ui.row().w_fill().items_center().gap(5).children(|ui| {
            let slot = order.iter().position(|k| *k == 0).unwrap_or_default() + 1;
            ui.text(format!(
                "{}候选",
                if ed.page().whole { "整页" } else { "本格" }
            ))
            .font_semibold()
            .w_fill();
            ui.text(format!("{slot} / {count}")).text_size(12).muted();
            if mini(ui, "向左滚动", Icon::ChevronLeft, tools.first == 0) {
                shift = -step * 2.;
            }
            if mini(ui, "向右滚动", Icon::ChevronRight, tools.at_end) {
                shift = step * 2.;
            }
        });
        let (_, area) = ui
            .scroll()
            .flex_row()
            .w_fill()
            .h(th + 12.)
            .gap(5)
            .children_with_response(|ui| {
                for (pos, &k) in order.iter().enumerate() {
                    if pos + 2 < tools.first || pos > tools.first + 15 {
                        ui.column().w(tw).h(th).children(|_| {});
                        continue;
                    }
                    let name = if k == 0 {
                        f.image.as_ref().unwrap()
                    } else {
                        &f.candidates[k - 1].image
                    };
                    let crop = if k == 0 {
                        f.crop
                    } else {
                        f.candidates[k - 1].crop
                    };
                    let key = format!("{name}:{crop:?}");
                    if !tools.thumbs.contains_key(&key)
                        && let Some(raw) = atelier_native_lab::thumbnail(&ed.root, name, crop)
                        && let Some(img) =
                            cpui::Bitmap::from_rgba(raw.width(), raw.height(), raw.into_raw())
                    {
                        if tools.thumbs.len() >= 32 {
                            tools.thumbs.clear()
                        }
                        tools.thumbs.insert(key.clone(), img);
                    }
                    let neutral = Color::hex(if ed.view.dark { 0x343944 } else { 0xeff1f5 });
                    let (_, response) = ui
                        .column()
                        .w(tw)
                        .h(th)
                        .rounded_md()
                        .p(2)
                        .bg(if k == 0 {
                            Color::hex(0x0977ed)
                        } else {
                            neutral
                        })
                        .children_with_response(|ui| {
                            ui.column()
                                .fill()
                                .gap(0)
                                .p(0)
                                .items_center()
                                .justify_center()
                                .bg(neutral)
                                .children(|ui| {
                                    if let Some(img) = tools.thumbs.get(&key) {
                                        let (iw, ih) = img.size();
                                        let scale =
                                            ((tw - 4.) / iw as f32).min((th - 4.) / ih as f32);
                                        ui.image(img).size(iw as f32 * scale, ih as f32 * scale);
                                    } else {
                                        ui.text(k + 1);
                                    }
                                });
                        });
                    #[cfg(test)]
                    if k == 1 {
                        let b = response.rect();
                        tools.candidate_point = Some((b.x + b.w / 2., b.y + b.h / 2.));
                    }
                    ui.context_menu(&response).children(|ui| {
                        let record = if k == 0 {
                            f.generation.as_ref()
                        } else {
                            f.candidates[k - 1].generation.as_ref()
                        };
                        if let Some(g) = record
                            && ui.menu_item("查看生成记录").icon(Icon::Eye).clicked()
                        {
                            tools.take_detail =
                                Some((ed.page().id.clone(), f.id.clone(), g.clone()));
                            tools.show_take = true;
                        }
                        if ui.menu_item("复制图片").icon(Icon::Files).clicked() {
                            copied = super::context::copy_asset(ui, ed, name, crop);
                        }

                        if ui
                            .menu_item("打开所在位置")
                            .icon(Icon::FolderOpen)
                            .clicked()
                        {
                            let path = ed.root.join("assets").join(name);
                            if path.is_file() {
                                let _ = std::process::Command::new("explorer.exe")
                                    .arg("/select,")
                                    .arg(path)
                                    .spawn();
                            }
                        }
                    });
                    if response.hovered() {
                        ui.set_cursor(cpui::CursorIcon::Pointer);
                    }
                    if response.clicked() && k > 0 {
                        ed.choose(k - 1)
                    }
                }
            });
        let x = ui.scroll_offset_x(&area);
        let width = area.rect().w.max(step);
        let next = if let Some(pos) = tools.seek.take() {
            let left = pos as f32 * step;
            x.clamp((left + tw - width).max(0.), left)
        } else {
            (x + shift).max(0.)
        };
        if next != x {
            ui.set_scroll_offset_x(&area, next);
            ui.request_repaint();
        }
        tools.at_end = x + width >= count as f32 * step - 6.;
        tools.first = (next / step) as usize;
    }
    copied
}
