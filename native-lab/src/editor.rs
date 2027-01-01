use crate::{
    Source,
    letters::{Layout, default_style},
    scene::{Action, Box2, View},
};
use manga_core::{
    Bubble, Operation, Page, Panel, Patch, Project, Review, ReviewState, Shape, Stroke, Take,
    live::{ContextPage, Live},
};
use std::{
    collections::{BTreeMap, HashMap},
    fs::File,
    path::Path,
    time::{Duration, Instant},
};

#[derive(Default)]
struct History {
    past: Vec<Step>,
    future: Vec<Step>,
}
// A long brush session must not retain a copy of all earlier paths per point.
enum Step {
    Page(Box<Page>),
    Grid(Option<u16>),
    Pop(bool),
    Push(bool, Stroke),
}
impl Step {
    fn record(mut old: Page, new: &Page) -> Self {
        if old.grid != new.grid {
            return Self::Grid(old.grid);
        }
        if new.mask.len() == old.mask.len() + 1 {
            return Self::Pop(true);
        }
        if new.ink.len() == old.ink.len() + 1 {
            return Self::Pop(false);
        }
        old.mask = Vec::new();
        old.ink = Vec::new();
        Self::Page(Box::new(old))
    }
    fn swap(self, p: &mut Page) -> Self {
        match self {
            Self::Grid(n) => Self::Grid(std::mem::replace(&mut p.grid, n)),
            Self::Pop(mask) => {
                let strokes = if mask { &mut p.mask } else { &mut p.ink };
                Self::Push(mask, strokes.pop().expect("undo appended stroke"))
            }
            Self::Push(mask, line) => {
                let strokes = if mask { &mut p.mask } else { &mut p.ink };
                strokes.push(line);
                Self::Pop(mask)
            }
            Self::Page(mut prev) => {
                prev.mask = std::mem::take(&mut p.mask);
                prev.ink = std::mem::take(&mut p.ink);
                prev.grid = p.grid;
                Self::Page(Box::new(std::mem::replace(p, *prev)))
            }
        }
    }
}
enum TransformDrag {
    Scale(f32),
    Resize([f32; 2]),
    Rotate(f32),
}
struct Drag {
    transform: Option<TransformDrag>,
    before: Page,
    tail: bool,
    dx: f32,
    dy: f32,
}
type Publication = (usize, usize, Option<usize>, bool, u32, u64, i64);
pub struct Editor {
    pub source: Source,
    pub view: View,
    pub selected: Option<usize>,
    pub group: std::collections::BTreeSet<String>,
    pub autosave_minutes: u64,
    pub revision: i64,
    pub generation: u64,
    pub error: String,
    project: Project,
    _lock: File,
    live: Option<Live>,
    published: Option<Publication>,
    original: BTreeMap<usize, Page>,
    history: HashMap<(usize, bool), History>,
    pub mask_mode: bool,
    pub root: std::path::PathBuf,
    pub rebuild: Option<usize>,
    pub reordered: bool,
    dirty_since: Option<Instant>,
    pub guides: [Option<f32>; 2],
    drag: Option<Drag>,
    typing: Option<(usize, usize, Instant)>,
    prompt_edit: Option<(u64, usize, String, Instant)>,
}
fn base_changed(a: &Page, b: &Page) -> bool {
    fn visible(f: &Panel) -> impl PartialEq + '_ {
        (&f.image, f.rect, f.crop, f.framing, f.border, &f.polygon)
    }
    a.stack != b.stack
        || a.whole != b.whole
        || a.ink != b.ink
        || a.panels
            .iter()
            .map(visible)
            .ne(b.panels.iter().map(visible))
        || a.full.as_ref().map(visible) != b.full.as_ref().map(visible)
}
impl Editor {
    pub fn open(dir: &Path) -> Result<Self, String> {
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.join(".desktop.lock"))
            .map_err(|e| e.to_string())?;
        lock.try_lock()
            .map_err(|_| "工程正在其他窗口编辑".to_owned())?;
        let project = Project::open(dir, true).map_err(|e| e.to_string())?;
        let state = project.snapshot(None).map_err(|e| e.to_string())?;
        let source = Source::from_book(state.book)?.with_assets(dir);
        let mut view = View::default();
        view.index = view.index.min(source.book.pages.len() - 1);
        let (live, error) = match Live::start(dir) {
            Ok(l) => (Some(l), String::new()),
            Err(e) => (None, format!("会话无法连接：{e}")),
        };
        let mut ed = Self {
            source,
            view,
            project,
            _lock: lock,
            revision: state.revision,
            generation: 0,
            error,
            live,
            published: None,
            original: Default::default(),
            history: Default::default(),
            mask_mode: false,
            root: dir.to_owned(),
            rebuild: None,
            reordered: false,
            dirty_since: None,
            guides: [None; 2],
            drag: None,
            typing: None,
            prompt_edit: None,
            selected: None,
            group: Default::default(),
            autosave_minutes: 5,
        };
        ed.publish(true);
        Ok(ed)
    }
    pub fn page(&self) -> &manga_core::Page {
        self.source.page(self.view.index)
    }
    pub fn dirty(&self) -> bool {
        !self.original.is_empty()
    }
    pub fn publish(&mut self, activated: bool) {
        let Some(live) = &self.live else { return };
        let v = &self.view;
        let key = (
            v.index,
            v.active,
            self.selected,
            v.overview,
            v.zoom.to_bits(),
            self.generation,
            self.revision,
        );
        if self.published != Some(key) {
            let p = self.page();
            let selected = if v.overview {
                None
            } else {
                self.selected
                    .and_then(|i| p.bubbles.get(i).map(|b| b.id.clone()))
                    .or_else(|| self.panel().map(|f| f.id.clone()))
            };
            live.publish(ContextPage {
                revision: self.revision,
                generation: self.generation,
                dirty: self.dirty(),
                number: v.index + 1,
                count: self.source.book.pages.len(),
                page: p.clone(),
                selected,
                overview: v.overview,
                zoom: v.zoom,
            });
            self.published = Some(key);
        }
        if activated && let Err(e) = live.activate() {
            self.error = e.to_string()
        }
    }
    fn changed(&mut self, old: Page, group: bool) {
        let i = self.view.index;
        if &old == self.page() {
            return;
        }
        if base_changed(&old, self.page()) {
            self.rebuild = Some(i)
        }
        if old.review == self.page().review
            && self
                .page()
                .review
                .as_ref()
                .is_some_and(|r| r.state == ReviewState::Passed)
            && crate::paint::stamp(self.page()) != crate::paint::stamp(&old)
        {
            self.source.book.pages[i].review = None;
        }
        self.original.entry(i).or_insert_with(|| old.clone());
        let mask = old.mask != self.page().mask || old.grid != self.page().grid;
        let step = Step::record(old, self.page());
        let h = self.history.entry((i, mask)).or_default();
        if !group {
            if h.past.len() == 40 {
                h.past.remove(0);
            }
            h.past.push(step);
        }
        h.future.clear();
        self.touch();
    }
    fn touch(&mut self) {
        let i = self.view.index;
        if self.original.get(&i) == Some(self.page()) {
            self.original.remove(&i);
        }
        self.view.dirty = Some(i);
        self.generation += 1;
        if self.dirty() {
            self.dirty_since.get_or_insert_with(Instant::now);
        } else {
            self.dirty_since = None
        }
    }
    pub fn can_undo(&self, redo: bool) -> bool {
        self.history
            .get(&(self.view.index, self.mask_mode))
            .is_some_and(|h| {
                if redo {
                    !h.future.is_empty()
                } else {
                    !h.past.is_empty()
                }
            })
    }
    pub fn undo(&mut self, redo: bool) {
        self.group.clear();
        self.end_drag();
        self.typing = None;
        let i = self.view.index;
        let h = self.history.entry((i, self.mask_mode)).or_default();
        let (from, to) = if redo {
            (&mut h.future, &mut h.past)
        } else {
            (&mut h.past, &mut h.future)
        };
        if let Some(prev) = from.pop() {
            let slot = &mut self.source.book.pages[i];
            self.original.entry(i).or_insert_with(|| slot.clone());
            let rebuild = match &prev {
                Step::Page(page) => {
                    page.stack != slot.stack
                        || page.panels != slot.panels
                        || page.full != slot.full
                        || page.whole != slot.whole
                }
                Step::Grid(_) => false,
                Step::Pop(mask) | Step::Push(mask, _) => !*mask,
            };
            let selected_id = self
                .selected
                .and_then(|k| slot.bubbles.get(k))
                .map(|b| b.id.clone());
            let review = slot.review.take();
            to.push(prev.swap(slot));
            if review.is_some() {
                slot.review = review
            }
            if crate::paint::status(slot).is_none() {
                slot.review = None
            }
            if rebuild {
                self.rebuild = Some(i)
            }
            self.view.active = self.view.active.min(slot.panels.len().saturating_sub(1));
            self.selected = selected_id.and_then(|id| {
                slot.bubbles
                    .iter()
                    .position(|b| b.id == id && !b.locked && !b.hidden)
            });
            self.touch()
        }
    }
    pub fn edit(&mut self, typing: bool, f: impl FnOnce(&mut Bubble)) {
        let Some(index) = self.selected else { return };
        let i = self.view.index;
        let p = &mut self.source.book.pages[i];
        if p.bubbles[index].locked {
            return;
        }
        let before = p.clone();
        f(&mut p.bubbles[index]);
        let join = typing
            && self.typing.is_some_and(|(j, k, time)| {
                i == j && k == index && time.elapsed() < Duration::from_millis(700)
            });
        self.typing = typing.then_some((i, index, Instant::now()));
        self.changed(before, join);
    }
    pub fn add(&mut self) {
        self.group.clear();
        self.end_drag();
        self.typing = None;
        let p = &mut self.source.book.pages[self.view.index];
        let before = p.clone();
        let id = (1..)
            .map(|i| format!("bubble-{i}"))
            .find(|id| {
                !p.bubbles.iter().any(|b| b.id == *id)
                    && !p.panels.iter().chain(p.full.iter()).any(|f| f.id == *id)
            })
            .unwrap();
        self.selected = Some(p.bubbles.len());
        let x = 0.38 + 0.12 * (p.bubbles.len() % 3) as f64;
        p.bubbles.push(Bubble {
            id,
            text: "对白".into(),
            center: [x, 0.42],
            tail: [x + 0.12, 0.56],
            style: Some(default_style()),
            locked: false,
            hidden: false,
            sticker: None,
            ratio: None,
            opacity: None,
        });
        self.changed(before, false)
    }
    pub fn navigate(&mut self, action: Action) {
        self.prompt_edit = None;
        self.end_drag();
        self.typing = None;
        if !matches!(action, Action::Zoom(_) | Action::Fit) {
            self.group.clear();
            self.selected = None
        }
        self.view.apply(action, self.source.book.pages.len());
    }
    pub fn action_at(&self, x: f32, y: f32) -> Option<Action> {
        let hit = self.view.action_at(x, y);
        if self.view.overview || !matches!(hit, Some(Action::Panel(_))) {
            return hit;
        }
        let (paper, clip) = self.view.paper()?;
        if !clip.has(x, y) {
            return None;
        }
        let (u, v) = (
            ((x - paper.0) / paper.2) as f64,
            ((y - paper.1) / paper.3) as f64,
        );
        let p = self.page();
        let covers = |f: &Panel| crate::letters::covers(f, u, v);
        let index = if p.whole || p.stack.is_empty() {
            p.panels.iter().rposition(covers)
        } else {
            crate::letters::stack(p)
                .iter()
                .rev()
                .find_map(|id| p.panels.iter().position(|f| f.id == *id && covers(f)))
        };
        index.map(Action::Panel)
    }
    pub fn select_at(&mut self, x: f32, y: f32) {
        self.end_drag();
        self.typing = None;
        if let Some(action) = self.action_at(x, y) {
            self.navigate(action)
        }
    }
    pub fn held(&self) -> bool {
        self.drag.is_some()
    }
    pub fn handles(&self) -> Option<(Box2, Option<(f32, f32)>)> {
        self.object_bounds(self.selected?)
    }
    fn object_bounds(&self, index: usize) -> Option<(Box2, Option<(f32, f32)>)> {
        let (paper, _) = self.view.paper()?;
        let b = self.page().bubbles.get(index)?;
        let l = Layout::new(b);
        let k = paper.2 / self.page().width as f32;
        let r = Box2(
            paper.0 + paper.2 * b.center[0] as f32 - l.rx * k,
            paper.1 + paper.3 * b.center[1] as f32 - l.ry * k,
            2. * l.rx * k,
            2. * l.ry * k,
        );
        let tail = b
            .style
            .as_ref()
            .is_none_or(|st| st.tail && !matches!(st.shape, Shape::Text));
        Some((
            r,
            tail.then_some((
                paper.0 + paper.2 * b.tail[0] as f32,
                paper.1 + paper.3 * b.tail[1] as f32,
            )),
        ))
    }
    pub fn select_object(&mut self, idx: usize, extend: bool) {
        self.end_drag();
        if !extend {
            self.group.clear();
            self.selected = Some(idx);
            return;
        }
        if let Some(old) = self.selected
            && let Some(v) = self.page().bubbles.get(old)
        {
            self.group.insert(v.id.clone());
        }
        let Some(b) = self.page().bubbles.get(idx) else {
            return;
        };
        let id = b.id.clone();
        if !self.group.insert(id.clone()) {
            self.group.remove(&id);
            self.selected = self
                .page()
                .bubbles
                .iter()
                .position(|v| self.group.contains(&v.id));
        } else {
            self.selected = Some(idx)
        }
        if self.group.len() < 2 {
            self.group.clear();
        }
    }
    pub fn style_selection(&mut self, apply: impl Fn(&mut manga_core::Lettering)) {
        let ids = self.selection_ids();
        self.change(|p| {
            for b in &mut p.bubbles {
                if b.sticker.is_none() && ids.contains(&b.id) {
                    apply(b.style.get_or_insert_with(crate::letters::default_style));
                }
            }
        });
    }
    pub fn align_group(&mut self, axis: usize, edge: i32) {
        let ids = self.group.clone();
        self.change(|p| {
            let denom = if axis == 0 { p.width } else { p.height } as f64;
            let mut edges = vec![];
            for (k, b) in p.bubbles.iter().enumerate() {
                if !ids.contains(&b.id) || b.hidden || b.locked {
                    continue;
                }
                let l = Layout::new(b);
                let (sin, cos) = b
                    .style
                    .as_ref()
                    .map_or(0., |v| v.rotation as f32)
                    .to_radians()
                    .sin_cos();
                let half = if axis == 0 {
                    l.rx * cos.abs() + l.ry * sin.abs()
                } else {
                    l.rx * sin.abs() + l.ry * cos.abs()
                } as f64
                    / denom;
                edges.push((k, b.center[axis], half));
            }
            let min = edges
                .iter()
                .map(|(_, c, h)| c - h)
                .fold(f64::INFINITY, f64::min);
            let max = edges
                .iter()
                .map(|(_, c, h)| c + h)
                .fold(f64::NEG_INFINITY, f64::max);
            for (k, c, h) in edges {
                let b = &mut p.bubbles[k];
                let target = match edge {
                    -1 => min + h,
                    1 => max - h,
                    _ => (min + max) * 0.5,
                }
                .clamp(0., 1.);
                b.center[axis] = target;
                b.tail[axis] = (b.tail[axis] + target - c).clamp(0., 1.);
            }
        });
    }
    pub fn transform_points(&self) -> Option<[(f32, f32); 9]> {
        self.object_points(self.selected?)
    }
    pub fn object_points(&self, index: usize) -> Option<[(f32, f32); 9]> {
        let b = self.page().bubbles.get(index)?;
        let (rect, _) = self.object_bounds(index)?;
        let (cx, cy) = (rect.0 + rect.2 / 2., rect.1 + rect.3 / 2.);
        let (rx, ry) = (rect.2 / 2. + 2., rect.3 / 2. + 2.);
        let angle = b
            .style
            .as_ref()
            .map_or(0., |s| s.rotation as f32)
            .to_radians();
        let (sin, cos) = angle.sin_cos();
        Some(
            [
                (-rx, -ry),
                (rx, -ry),
                (rx, ry),
                (-rx, ry),
                (rx + 13., -ry - 13.),
                (0., -ry),
                (rx, 0.),
                (0., ry),
                (-rx, 0.),
            ]
            .map(|(x, y)| (cx + x * cos - y * sin, cy + x * sin + y * cos)),
        )
    }
    pub fn grab(&mut self, x: f32, y: f32) -> bool {
        let Some((paper, clip)) = self.view.paper() else {
            return false;
        };
        if !clip.has(x, y) {
            return false;
        }
        let tail = self
            .handles()
            .and_then(|(_, t)| t)
            .is_some_and(|(a, b)| (x - a).hypot(y - b) <= 12.);
        let transform = if !tail
            && let Some(points) = self.transform_points()
            && let Some(k) = points
                .iter()
                .take(
                    if self
                        .selected
                        .is_some_and(|k| self.page().bubbles[k].sticker.is_some())
                    {
                        9
                    } else {
                        5
                    },
                )
                .position(|(u, v)| (x - u).hypot(y - v) < 8.)
            && let Some((r, _)) = self.handles()
        {
            let (u, v) = (x - r.0 - r.2 / 2., y - r.1 - r.3 / 2.);
            if k == 4 {
                Some(TransformDrag::Rotate(v.atan2(u)))
            } else if self
                .selected
                .is_some_and(|k| self.page().bubbles[k].sticker.is_some())
            {
                Some(TransformDrag::Resize([
                    points[k].0 - r.0 - r.2 / 2.,
                    points[k].1 - r.1 - r.3 / 2.,
                ]))
            } else {
                Some(TransformDrag::Scale(u.hypot(v).max(1.)))
            }
        } else {
            None
        };
        if !tail && transform.is_none() {
            let page = self.page();
            let order = crate::letters::stack(page);
            let px = ((x - paper.0) / paper.2) as f64;
            let py = ((y - paper.1) / paper.3) as f64;
            self.selected = order
                .iter()
                .rev()
                .take_while(|&&id| {
                    !page
                        .panels
                        .iter()
                        .any(|f| f.id == id && crate::letters::covers(f, px, py))
                })
                .find_map(|id| {
                    let (id, b) = page.bubbles.iter().enumerate().find(|(_, b)| b.id == *id)?;
                    if b.hidden || b.locked {
                        return None;
                    }
                    let l = Layout::new(b);
                    let k = paper.2 / self.page().width as f32;
                    let dx = x - paper.0 - paper.2 * b.center[0] as f32;
                    let dy = y - paper.1 - paper.3 * b.center[1] as f32;
                    let (sin, cos) = b
                        .style
                        .as_ref()
                        .map_or(0., |s| s.rotation as f32)
                        .to_radians()
                        .sin_cos();
                    ((dx * cos + dy * sin).abs() <= l.rx * k
                        && (dy * cos - dx * sin).abs() <= l.ry * k)
                        .then_some(id)
                });
        }
        let Some(id) = self.selected else {
            self.group.clear();
            return false;
        };
        if !self.group.contains(&self.page().bubbles[id].id) {
            self.group.clear();
        }
        let b = &self.page().bubbles[id];
        if b.locked {
            return false;
        }
        let target = if tail { b.tail } else { b.center };
        self.typing = None;
        self.drag = Some(Drag {
            before: self.page().clone(),
            transform,
            tail,
            dx: x - paper.0 - paper.2 * target[0] as f32,
            dy: y - paper.1 - paper.3 * target[1] as f32,
        });
        true
    }
    pub fn motion(&mut self, x: f32, y: f32) {
        self.drag_motion(x, y, false, false)
    }
    pub fn drag_motion(&mut self, x: f32, y: f32, snap: bool, stepped: bool) {
        self.guides = [None; 2];
        let (Some(drag), Some(id), Some((paper, _))) =
            (&self.drag, self.selected, self.view.paper())
        else {
            return;
        };
        let i = self.view.index;
        let b = &mut self.source.book.pages[i].bubbles[id];
        if let Some(op) = &drag.transform {
            let (u, v) = (
                x - paper.0 - paper.2 * b.center[0] as f32,
                y - paper.1 - paper.3 * b.center[1] as f32,
            );
            let original = drag.before.bubbles[id]
                .style
                .clone()
                .unwrap_or_else(default_style);
            let mut next = original.clone();
            match op {
                TransformDrag::Rotate(start) => {
                    let degrees =
                        (original.rotation as f32 + (v.atan2(u) - start).to_degrees() + 180.)
                            .rem_euclid(360.)
                            - 180.;
                    let step = if stepped { 15. } else { 1. };
                    next.rotation = ((degrees / step).round() * step) as i16
                }
                TransformDrag::Resize([vx, vy]) => {
                    let c = drag.before.bubbles[id].center;
                    let dx = x - paper.0 - paper.2 * c[0] as f32 + vx;
                    let dy = y - paper.1 - paper.3 * c[1] as f32 + vy;
                    let scale = (dx * vx + dy * vy) / (2. * (vx * vx + vy * vy)).max(1.);
                    next.size = ((original.size as f32 * scale).round() as u16).clamp(6, 16384);
                    let delta = next.size as f64 / original.size.max(1) as f64 - 1.;
                    b.center = [
                        (c[0] + delta * (*vx / paper.2) as f64).clamp(0., 1.),
                        (c[1] + delta * (*vy / paper.3) as f64).clamp(0., 1.),
                    ];
                }
                TransformDrag::Scale(radius) => {
                    next.size = ((original.size as f32 * u.hypot(v) / radius).round() as u16)
                        .clamp(6, if b.sticker.is_some() { 16384 } else { 512 })
                }
            }
            if next != b.style.clone().unwrap_or_else(default_style) {
                self.original
                    .entry(i)
                    .or_insert_with(|| drag.before.clone());
                b.style = Some(next);
                self.touch()
            }
            return;
        }
        let slot = if drag.tail {
            &mut b.tail
        } else {
            &mut b.center
        };
        let mut pos = [
            ((x - paper.0 - drag.dx) / paper.2).clamp(0., 1.) as f64,
            ((y - paper.1 - drag.dy) / paper.3).clamp(0., 1.) as f64,
        ];
        let p = &drag.before;
        let start = &p.bubbles[id];
        if snap
            && !drag.tail
            && ((pos[0] - start.center[0]) * paper.2 as f64)
                .hypot((pos[1] - start.center[1]) * paper.3 as f64)
                > 1.
        {
            let layout = Layout::new(start);
            let (sin, cos) = (start.style.as_ref().map_or(0., |s| s.rotation as f32))
                .to_radians()
                .sin_cos();
            let radii = [
                layout.rx * cos.abs() + layout.ry * sin.abs(),
                layout.ry * cos.abs() + layout.rx * sin.abs(),
            ];
            for axis in 0..2 {
                let size = [paper.2, paper.3][axis];
                let radius = (radii[axis] * paper.2 / p.width as f32 / size) as f64;
                let targets = [0., 0.5, 1.]
                    .into_iter()
                    .chain(
                        p.bubbles
                            .iter()
                            .filter(|t| {
                                !t.hidden && t.id != start.id && !self.group.contains(&t.id)
                            })
                            .map(|t| t.center[axis]),
                    )
                    .chain(
                        p.panels
                            .iter()
                            .flat_map(|f| [f.rect[axis], f.rect[axis] + f.rect[axis + 2]]),
                    );
                let mut distance = 5. / size as f64;
                let raw = pos[axis];
                for t in targets {
                    for offset in [0., -radius, radius] {
                        let c = t - offset;
                        if (0.0..=1.).contains(&c) && (c - raw).abs() < distance {
                            distance = (c - raw).abs();
                            pos[axis] = c;
                            self.guides[axis] = Some(t as f32);
                        }
                    }
                }
            }
        }
        if (pos[0] - slot[0]).abs() + (pos[1] - slot[1]).abs() > 0.00001 {
            self.original
                .entry(i)
                .or_insert_with(|| drag.before.clone());
            if !drag.tail
                && self.group.len() > 1
                && self.group.contains(&drag.before.bubbles[id].id)
            {
                let members = drag
                    .before
                    .bubbles
                    .iter()
                    .enumerate()
                    .filter(|(_, v)| !v.hidden && !v.locked && self.group.contains(&v.id))
                    .collect::<Vec<_>>();
                for axis in 0..2 {
                    let mut delta = pos[axis] - drag.before.bubbles[id].center[axis];
                    for (_, v) in &members {
                        delta = delta.clamp(-v.center[axis], 1. - v.center[axis]);
                    }
                    for (k, v) in &members {
                        let obj = &mut self.source.book.pages[i].bubbles[*k];
                        obj.center[axis] = v.center[axis] + delta;
                        obj.tail[axis] = (v.tail[axis] + delta).clamp(0., 1.);
                    }
                }
            } else {
                *slot = pos;
            }
            self.touch();
        }
    }
    pub fn end_drag(&mut self) {
        self.guides = [None; 2];
        if let Some(d) = self.drag.take() {
            self.changed(d.before, false)
        }
    }
    pub fn place_layer(&mut self, id: &str, index: usize) {
        let mut order: Vec<_> = crate::letters::stack(self.page())
            .into_iter()
            .map(str::to_owned)
            .collect();
        let Some(old) = order.iter().position(|key| key == id) else {
            return;
        };
        if index >= order.len() || index == old {
            return;
        }
        let item = order.remove(old);
        order.insert(index, item);
        self.change(|p| {
            if p.whole {
                let mut panels = p
                    .stack
                    .iter()
                    .filter(|key| p.panels.iter().any(|f| &f.id == *key))
                    .cloned()
                    .collect::<Vec<_>>();
                panels.extend(order);
                p.stack = panels;
            } else {
                p.stack = order;
            }
        });
    }
    pub fn change(&mut self, f: impl FnOnce(&mut Page)) {
        self.end_drag();
        self.typing = None;
        let p = &mut self.source.book.pages[self.view.index];
        let old = p.clone();
        f(p);
        self.changed(old, false);
    }
    pub fn panel(&self) -> Option<&Panel> {
        if self.page().whole {
            self.page().full.as_ref()
        } else {
            self.page().panels.get(self.view.active)
        }
    }
    // Only consecutive edits to the same field share one undo step.
    pub fn prompt_change(&mut self, field: String, edit: impl FnOnce(&mut Page)) {
        self.end_drag();
        self.typing = None;
        let i = self.view.index;
        let join = self
            .prompt_edit
            .as_ref()
            .is_some_and(|(generation, page, key, when)| {
                *generation == self.generation
                    && i == *page
                    && *key == field
                    && when.elapsed() < Duration::from_millis(700)
            });
        let p = &mut self.source.book.pages[i];
        let before = p.clone();
        edit(p);
        self.changed(before, join);
        self.prompt_edit = Some((self.generation, i, field, Instant::now()));
    }
    pub fn panel_prompt(&mut self, negative: bool, value: String) {
        let Some(panel) = self.panel() else { return };
        let key = format!("panel:{}:{negative}", panel.id);
        let i = self.view.active;
        self.prompt_change(key, |p| {
            if let Some(f) = if p.whole {
                p.full.as_mut()
            } else {
                p.panels.get_mut(i)
            } {
                if negative {
                    f.negative = value
                } else {
                    f.prompt = value
                }
            }
        });
    }
    pub fn frame_edit(&mut self, f: impl FnOnce(&mut Panel)) {
        let k = self.view.active;
        self.change(|p| {
            if let Some(t) = if p.whole {
                p.full.as_mut()
            } else {
                p.panels.get_mut(k)
            } {
                f(t)
            }
        })
    }
    pub fn import_many(&mut self, files: &[std::path::PathBuf]) -> Result<(), String> {
        if self.panel().is_none() {
            return Err("请先选择画格".into());
        }
        let mut takes = vec![];
        for file in files {
            let bytes = crate::media::image_data(file)?;
            let image = manga_core::import_image(&self.root, &bytes).map_err(|e| e.to_string())?;
            takes.push(Take {
                image,
                crop: None,
                generation: None,
                framing: None,
            });
        }
        self.frame_edit(|f| {
            let mut iter = takes.into_iter();
            if f.image.is_none()
                && let Some(t) = iter.next()
            {
                adopt(f, t)
            }
            f.candidates.splice(0..0, iter);
        });
        Ok(())
    }
    pub fn import(&mut self, file: &Path) -> Result<(), String> {
        if self.panel().is_none() {
            return Err("请先选择画格".into());
        }
        let data = crate::media::image_data(file)?;
        self.import_bytes(&data)
    }
    pub fn import_bytes(&mut self, data: &[u8]) -> Result<(), String> {
        if self.panel().is_none() {
            return Err("请先选中画格".into());
        }
        let name = manga_core::import_image(&self.root, data).map_err(|e| e.to_string())?;
        self.frame_edit(|f| {
            adopt(
                f,
                Take {
                    image: name,
                    crop: None,
                    generation: None,
                    framing: None,
                },
            )
        });
        Ok(())
    }
    pub fn use_take(&mut self, take: Take) {
        self.frame_edit(|f| adopt(f, take))
    }
    pub fn choose(&mut self, n: usize) {
        self.frame_edit(|f| {
            if n < f.candidates.len() {
                let take = f.candidates.remove(n);
                adopt(f, take)
            }
        })
    }
    pub fn sticker(&mut self, path: &Path) -> Result<(), String> {
        let data = crate::media::image_data(path)?;
        let size = crate::media::dimensions(path)?;
        self.sticker_bytes(&data, size)
    }
    pub fn sticker_bytes(&mut self, data: &[u8], (w, h): (u32, u32)) -> Result<(), String> {
        let ratio = w as f64 / h as f64;
        if !(0.001..=1000.).contains(&ratio) {
            return Err("贴图比例无效".into());
        }
        let name = manga_core::import_image(&self.root, data).map_err(|e| e.to_string())?;
        let width = (self.page().width / 3).clamp(6, 16384);
        self.add();
        let b = self.source.book.pages[self.view.index]
            .bubbles
            .last_mut()
            .unwrap();
        b.sticker = Some(name);
        b.text.clear();
        b.ratio = Some(ratio);
        b.style = Some(manga_core::Lettering {
            size: width as u16,
            tail: false,
            shape: Shape::Text,
            ..default_style()
        });
        Ok(())
    }
    fn selection_ids(&self) -> std::collections::BTreeSet<String> {
        let Some(active) = self.selected.and_then(|i| self.page().bubbles.get(i)) else {
            return Default::default();
        };
        let multi = self.group.contains(&active.id);
        self.page()
            .bubbles
            .iter()
            .filter(|b| {
                !b.hidden
                    && !b.locked
                    && (active.id == b.id || (multi && self.group.contains(&b.id)))
            })
            .map(|b| b.id.clone())
            .collect()
    }
    pub fn selected_objects(&self) -> Vec<Bubble> {
        let ids = self.selection_ids();
        let p = self.page();
        crate::letters::stack(p)
            .into_iter()
            .filter(|id| ids.contains(*id))
            .filter_map(|id| p.bubbles.iter().find(|b| b.id == id).cloned())
            .collect()
    }
    pub fn remove_bubble(&mut self) {
        let ids = self.selection_ids();
        if ids.is_empty() {
            return;
        }
        self.change(|p| {
            p.bubbles.retain(|b| !ids.contains(&b.id));
            p.stack.retain(|id| !ids.contains(id));
        });
        self.selected = None;
        self.group.clear();
    }
    pub fn nudge(&mut self, mut delta: [f64; 2]) {
        let ids = self.selection_ids();
        self.change(|p| {
            for b in p.bubbles.iter().filter(|b| ids.contains(&b.id)) {
                for (d, c) in delta.iter_mut().zip(b.center) {
                    *d = d.clamp(-c, 1. - c);
                }
            }
            for b in p.bubbles.iter_mut().filter(|b| ids.contains(&b.id)) {
                for (axis, d) in delta.into_iter().enumerate() {
                    b.center[axis] += d;
                    if ids.len() > 1 {
                        b.tail[axis] = (b.tail[axis] + d).clamp(0., 1.);
                    }
                }
            }
        })
    }
    pub fn distribute(&mut self, axis: usize) {
        let ids = self.selection_ids();
        if ids.len() < 3 || axis > 1 {
            return;
        }
        self.change(|p| {
            let mut items: Vec<_> = p
                .bubbles
                .iter_mut()
                .filter(|b| ids.contains(&b.id))
                .collect();
            items.sort_by(|a, b| a.center[axis].total_cmp(&b.center[axis]));
            let end = items.len() - 1;
            let start = items[0].center[axis];
            let step = (items[end].center[axis] - start) / end as f64;
            for (i, b) in items.iter_mut().enumerate().take(end).skip(1) {
                let target = start + i as f64 * step;
                b.tail[axis] = (b.tail[axis] + target - b.center[axis]).clamp(0., 1.);
                b.center[axis] = target;
            }
        })
    }
    pub fn layer_flag(&mut self, index: usize, lock: bool) {
        let Some(b) = self.page().bubbles.get(index) else {
            return;
        };
        let id = b.id.clone();
        self.change(|p| {
            let b = &mut p.bubbles[index];
            if lock {
                b.locked = !b.locked
            } else {
                b.hidden = !b.hidden
            }
        });
        self.group.remove(&id);
        if self.selected == Some(index) {
            self.selected = self
                .page()
                .bubbles
                .iter()
                .position(|b| self.group.contains(&b.id));
        }
    }
    pub fn stroke(&mut self, s: Stroke) {
        let mask = self.mask_mode;
        self.change(|p| if mask { p.mask.push(s) } else { p.ink.push(s) })
    }
    pub fn review(&mut self, state: ReviewState) {
        let i = self.view.index;
        let p = &mut self.source.book.pages[i];
        self.original.entry(i).or_insert_with(|| p.clone());
        p.review = Some(Review {
            state: state.clone(),
            stamp: crate::paint::stamp(p),
        });
        self.touch();
        if state == ReviewState::Passed {
            let n = self.source.book.pages.len();
            if let Some(j) = (1..n)
                .map(|d| (i + d) % n)
                .find(|j| crate::paint::status(self.source.page(*j)).is_none())
            {
                self.navigate(Action::Goto(j))
            }
        }
    }
    pub fn refresh_external(&mut self) -> Result<bool, String> {
        if self.project.current_revision().map_err(|e| e.to_string())? == self.revision {
            return Ok(false);
        }
        if self.dirty() || self.held() {
            return Err("磁盘工程有更新，保留当前草稿".into());
        }
        let state = self.project.snapshot(None).map_err(|e| e.to_string())?;
        if state.book.pages.is_empty() {
            return Err("外部工程为空".into());
        }
        let id = &self.page().id;
        let i = state
            .book
            .pages
            .iter()
            .position(|p| &p.id == id)
            .unwrap_or_default();
        let selected = self.selected.and_then(|k| self.page().bubbles.get(k));
        self.selected = selected.and_then(|b| {
            state.book.pages[i]
                .bubbles
                .iter()
                .position(|v| v.id == b.id && !v.hidden && !v.locked)
        });
        self.view.active = self
            .page()
            .panels
            .get(self.view.active)
            .and_then(|f| state.book.pages[i].panels.iter().position(|v| v.id == f.id))
            .unwrap_or_default();
        self.history
            .retain(|(k, _), _| state.book.pages.get(*k) == self.source.book.pages.get(*k));
        self.revision = state.revision;
        self.source.book = state.book;
        self.view.index = i;
        self.reordered = true;
        self.generation += 1;
        self.typing = None;
        Ok(true)
    }
    pub fn pending(&self) -> Result<Vec<manga_core::Request>, String> {
        self.project.requests().map_err(|e| e.to_string())
    }
    pub fn claim(&self, id: i64, status: &str) -> bool {
        self.project.claim(id, status).unwrap_or(false)
    }
    pub fn receive(&mut self, page: &str, id: &str, take: Take) -> Result<usize, String> {
        let i = self
            .source
            .book
            .pages
            .iter()
            .position(|p| p.id == page)
            .ok_or("页面已移除")?;
        let p = &mut self.source.book.pages[i];
        let before = p.clone();
        let f = p
            .panels
            .iter_mut()
            .chain(p.full.iter_mut())
            .find(|f| f.id == id)
            .ok_or("目标已移除")?;
        let first = f.image.is_none();
        if first {
            adopt(f, take);
            p.review = None
        } else {
            f.candidates.insert(0, take)
        }
        self.original.entry(i).or_insert(before);
        self.generation += 1;
        self.dirty_since.get_or_insert_with(Instant::now);
        // A pointer drag holds an undo snapshot outside History until mouse-up.
        let current = p
            .panels
            .iter()
            .chain(p.full.iter())
            .find(|f| f.id == id)
            .unwrap();
        let merge = |old: &mut Page| {
            if let Some(target) = old
                .panels
                .iter_mut()
                .chain(old.full.iter_mut())
                .find(|t| t.id == id)
            {
                if first && target.image.is_none() {
                    target.image.clone_from(&current.image);
                    target.generation.clone_from(&current.generation);
                    target.crop = current.crop;
                    target.framing = current.framing;
                    old.review = None;
                } else if first {
                    target.candidates.insert(
                        0,
                        Take {
                            image: current.image.clone().unwrap(),
                            generation: current.generation.clone(),
                            crop: current.crop,
                            framing: current.framing,
                        },
                    );
                } else {
                    target.candidates.insert(0, current.candidates[0].clone());
                }
            }
        };
        if let Some(d) = self.drag.as_mut().filter(|d| d.before.id == page) {
            merge(&mut d.before);
        }
        if let Some(history) = self.history.get_mut(&(i, false)) {
            for step in history.past.iter_mut().chain(history.future.iter_mut()) {
                if let Step::Page(old) = step {
                    merge(old);
                }
            }
        }
        Ok(i)
    }
    pub fn enqueue(&mut self, missing: bool) -> Result<usize, String> {
        if !self.save() {
            return Err(self.error.clone());
        }
        let (pages, panels) = if missing {
            (
                self.source
                    .book
                    .pages
                    .iter()
                    .map(|p| p.id.clone())
                    .collect(),
                vec![],
            )
        } else {
            (
                vec![self.page().id.clone()],
                vec![self.panel().ok_or("请选择画格")?.id.clone()],
            )
        };
        self.project
            .enqueue_draft(&pages, &panels, missing, self.revision)
            .map(|ids| ids.len())
            .map_err(|e| e.to_string())
    }
    pub fn duplicate(&mut self) {
        self.paste_objects(self.selected_objects(), true);
    }
    pub fn paste_objects(&mut self, mut objects: Vec<Bubble>, offset: bool) {
        if objects.is_empty() {
            return;
        }
        if offset {
            let mut delta = [0.03_f64; 2];
            for (axis, d) in delta.iter_mut().enumerate() {
                let lo = objects.iter().map(|b| b.center[axis]).fold(1., f64::min);
                let hi = objects.iter().map(|b| b.center[axis]).fold(0., f64::max);
                if hi + *d > 1. {
                    *d = -lo.min(*d);
                }
            }
            for b in &mut objects {
                for pt in [&mut b.center, &mut b.tail] {
                    for (v, d) in pt.iter_mut().zip(delta) {
                        *v = (*v + d).clamp(0., 1.);
                    }
                }
            }
        }
        let first = self.page().bubbles.len();
        self.change(|p| {
            let mut n = 1;
            for mut b in objects {
                loop {
                    let id = format!("copy-{n}");
                    n += 1;
                    if !p.panels.iter().chain(p.full.iter()).any(|f| f.id == id)
                        && !p.bubbles.iter().any(|b| b.id == id)
                    {
                        b.id = id;
                        break;
                    }
                }
                p.bubbles.push(b);
            }
        });
        self.group.clear();
        let all = &self.source.book.pages[self.view.index].bubbles;
        if all.len() > first + 1 {
            self.group.extend(all[first..].iter().map(|b| b.id.clone()));
        }
        self.selected = Some(all.len() - 1);
    }
    fn sequence(&mut self, op: Operation, focus: usize) {
        if !self.save() {
            return;
        }
        let result = self
            .project
            .save_draft(Patch {
                base_revision: self.revision,
                message: "整理页序".into(),
                operations: vec![op],
            })
            .and_then(|receipt| self.project.snapshot(Some(receipt.revision)));
        match result {
            Ok(s) => {
                let mut remap = HashMap::new();
                for (n, page) in s.book.pages.iter().enumerate() {
                    if let Some(old) = self.source.book.pages.iter().position(|p| p.id == page.id) {
                        for mask in [true, false] {
                            if let Some(h) = self.history.remove(&(old, mask)) {
                                remap.insert((n, mask), h);
                            }
                        }
                    }
                }
                self.history = remap;
                self.source.book = s.book;
                self.revision = s.revision;
                self.generation += 1;
                self.reordered = true;
                self.view.dirty = None;
                self.navigate(Action::Goto(focus));
                self.publish(false);
            }
            Err(e) => self.error = e.to_string(),
        }
    }
    pub fn move_page(&mut self, from: usize, to: usize) {
        let pages = &self.source.book.pages;
        if from == to || from >= pages.len() || to >= pages.len() {
            return;
        }
        let before = pages.get(to + usize::from(from < to)).map(|p| p.id.clone());
        self.sequence(
            Operation::MovePage {
                page_id: pages[from].id.clone(),
                before,
            },
            to,
        )
    }
    pub fn remove_page(&mut self) {
        if self.source.book.pages.len() > 1 && self.checkpoint() {
            self.sequence(
                Operation::RemovePage {
                    page_id: self.page().id.clone(),
                },
                self.view.index.min(self.source.book.pages.len() - 2),
            );
        }
    }
    pub fn insert(&mut self, copy: bool) {
        self.insert_at(copy, None)
    }
    pub fn supplement(&mut self, title: &str) {
        self.insert_at(false, Some(title))
    }
    fn insert_at(&mut self, copy: bool, special: Option<&str>) {
        let mut p = self.page().clone();
        p.id = (1..)
            .map(|i| format!("page-{i}"))
            .find(|id| self.source.book.pages.iter().all(|p| p.id != *id))
            .unwrap();
        p.review = None;
        if copy {
            p.title.push_str(" 副本")
        } else {
            p.title = "新页".into();
            p.stack.clear();
            p.mask.clear();
            p.ink.clear();
            p.bubbles.clear();
            p.panels.clear();
            p.full = None;
            p.whole = false;
            p.guide = None;
            p.reference = None;
            p.scene.clear();
            p.scene_negative.clear();
            p.panels
                .push(blank_panel("panel-1".into(), [0., 0., 1., 1.]));
        }
        let mut i = self.view.index + 1;
        if let Some(kind) = special {
            p.title = kind.into();
            p.panels.clear();
            let width = p.width;
            let mut line = |text: &str, y: f64, size: u32, color: &str| {
                let mut style = default_style();
                style.shape = Shape::Text;
                style.tail = false;
                style.horizontal = true;
                style.size = ((width as f64 * size as f64 / 832.).round().clamp(6., 512.)) as _;
                style.color = color.into();
                style.wrap = Some(24);
                p.bubbles.push(Bubble {
                    id: format!("text-{}", p.bubbles.len() + 1),
                    text: text.into(),
                    center: [0.5, y],
                    tail: [0.5, y],
                    style: Some(style),
                    locked: false,
                    hidden: false,
                    sticker: None,
                    ratio: None,
                    opacity: None,
                });
            };
            match kind {
                "封面" => {
                    let Some(src) = self.panel().filter(|f| f.image.is_some()) else {
                        return;
                    };
                    let mut f = blank_panel("cover".into(), [0., 0., 1., 1.]);
                    f.image = src.image.clone();
                    f.crop = src.crop;
                    f.border = Some(0);
                    p.panels.push(f);
                    line(&self.source.book.title, 0.16, 76, "#ffffff");
                    line("第 01 话", 0.9, 32, "#ffffff");
                    i = 0;
                }
                "警告" => {
                    i = usize::from(self.source.book.pages[0].title == "封面");
                    line("阅前提示", 0.28, 55, "#9f3639");
                    line(
                        "本作含敏感内容。
请酌情阅读。",
                        0.5,
                        32,
                        "#1e2739",
                    );
                }
                "篇末关注" => {
                    i = self.source.book.pages.len();
                    line("感谢阅读", 0.34, 60, "#1e2739");
                    line(
                        "关注作者
获取下期更新",
                        0.6,
                        34,
                        "#315fda",
                    );
                }
                _ => return,
            }
        }
        let before = self.source.book.pages.get(i).map(|p| p.id.clone());
        self.sequence(Operation::InsertPage { before, page: p }, i)
    }
    pub fn add_frame(&mut self, copy: bool) {
        if self.page().whole {
            return;
        }
        let k = self.view.active;
        self.change(|p| {
            let id = (1..)
                .map(|i| format!("frame-{i}"))
                .find(|id| {
                    !p.panels.iter().chain(p.full.iter()).any(|f| f.id == *id)
                        && !p.bubbles.iter().any(|b| b.id == *id)
                })
                .unwrap();
            let mut f = blank_panel(id.clone(), [0.25, 0.25, 0.5, 0.4]);
            if copy && let Some(src) = p.panels.get(k) {
                f = src.clone();
                f.id = id;
                for j in 0..2 {
                    f.rect[j] = (f.rect[j] + 0.04).min(1. - f.rect[j + 2])
                }
            }
            p.panels.push(f);
        });
        self.view.active = self.page().panels.len() - 1
    }
    pub fn delete_frame(&mut self) {
        let k = self.view.active;
        if self.page().whole || self.page().panels.get(k).is_none() {
            return;
        }
        self.change(|p| {
            let f = p.panels.remove(k);
            p.stack.retain(|id| id != &f.id)
        });
        self.view.active = k.saturating_sub(1)
    }
    pub fn history(&self) -> Result<Vec<manga_core::Version>, String> {
        self.project.history().map_err(|e| e.to_string())
    }
    pub fn restore(&mut self, rev: i64) {
        match self.project.snapshot(Some(rev)) {
            Ok(s) if !s.book.pages.is_empty() => {}
            _ => {
                self.error = "无法恢复空版本".into();
                return;
            }
        }
        if !self.checkpoint() {
            return;
        }
        match self.project.checkpoint(self.revision, rev, "恢复版本") {
            Ok(s) => {
                self.revision = s.revision;
                self.source.book = s.book;
                self.history.clear();
                self.reordered = true;
                self.generation += 1;
                self.navigate(Action::Goto(0));
            }
            Err(e) => self.error = e.to_string(),
        }
    }
    pub fn sync_artist(&mut self, r: manga_core::Recipe) {
        self.end_drag();
        let current = self.view.index;
        for i in 0..self.source.book.pages.len() {
            self.view.index = i;
            let old = self.page().clone();
            self.source.book.pages[i].artist = Some(r.clone());
            self.changed(old, false)
        }
        self.view.index = current;
    }
    pub fn checkpoint(&mut self) -> bool {
        if !self.save() {
            return false;
        }
        match self.project.checkpoint(
            self.revision,
            self.revision,
            &format!("手动版本 r{}", self.revision),
        ) {
            Ok(s) => {
                self.revision = s.revision;
                true
            }
            Err(e) => {
                self.error = e.to_string();
                false
            }
        }
    }
    pub fn save_in(&self) -> Option<Duration> {
        self.dirty_since.map(|t| {
            Duration::from_secs(self.autosave_minutes.clamp(1, 30) * 60)
                .saturating_sub(t.elapsed())
                .max(Duration::from_millis(100))
        })
    }
    pub fn due(&self) -> bool {
        self.dirty_since.is_some_and(|t| {
            t.elapsed() >= Duration::from_secs(self.autosave_minutes.clamp(1, 30) * 60)
        }) && !self.held()
    }
    pub fn save(&mut self) -> bool {
        self.end_drag();
        self.typing = None;
        if !self.dirty() {
            return true;
        }
        let operations = self
            .original
            .keys()
            .map(|i| Operation::ReplacePage {
                page: self.source.page(*i).clone(),
            })
            .collect();
        match self.project.save_draft(Patch {
            base_revision: self.revision,
            message: "CPUI 工作稿".into(),
            operations,
        }) {
            Ok(receipt) => {
                self.revision = receipt.revision;
                self.original.clear();
                self.dirty_since = None;
                self.error.clear();
                self.publish(false);
                true
            }
            Err(e) => {
                self.error = e.to_string();
                self.dirty_since = Some(Instant::now());
                false
            }
        }
    }
}

fn adopt(f: &mut Panel, t: Take) {
    if let Some(image) = f.image.replace(t.image) {
        f.candidates.insert(
            0,
            Take {
                image,
                crop: f.crop,
                generation: f.generation.take(),
                framing: f.framing,
            },
        )
    }
    f.crop = t.crop;
    f.framing = t.framing;
    f.generation = t.generation;
}

pub fn blank_panel(id: String, rect: [f64; 4]) -> Panel {
    Panel {
        id,
        rect,
        no_reference: false,
        reference: None,
        generation: None,
        anchors: vec![],
        polygon: vec![],
        border: None,
        candidates: vec![],
        framing: None,
        image: None,
        crop: None,
        prompt: String::new(),
        negative: String::new(),
    }
}
