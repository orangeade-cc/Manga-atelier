use crate::{
    Source,
    letters::{Layout, default_style},
    scene::{Action, Box2, View},
};
use manga_core::{
    Bubble, Operation, Patch, Project, Shape,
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
    past: Vec<Vec<Bubble>>,
    future: Vec<Vec<Bubble>>,
}
struct Drag {
    before: Vec<Bubble>,
    tail: bool,
    dx: f32,
    dy: f32,
}
type Publication = (usize, usize, Option<usize>, bool, u32, u64, i64);
pub struct Editor {
    pub source: Source,
    pub view: View,
    pub selected: Option<usize>,
    pub revision: i64,
    pub generation: u64,
    pub error: String,
    project: Project,
    _lock: File,
    live: Option<Live>,
    published: Option<Publication>,
    original: BTreeMap<usize, Vec<Bubble>>,
    history: HashMap<usize, History>,
    dirty_since: Option<Instant>,
    drag: Option<Drag>,
    typing: Option<(usize, usize, Instant)>,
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
        let source = Source::from_book(state.book)?;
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
            dirty_since: None,
            drag: None,
            typing: None,
            selected: None,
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
                    .or_else(|| p.panels.get(v.active).map(|f| f.id.clone()))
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
    fn changed(&mut self, old: Vec<Bubble>, group: bool) {
        let i = self.view.index;
        if old == self.page().bubbles {
            return;
        }
        self.original.entry(i).or_insert_with(|| old.clone());
        let h = self.history.entry(i).or_default();
        if !group {
            if h.past.len() == 100 {
                h.past.remove(0);
            }
            h.past.push(old);
        }
        h.future.clear();
        self.touch();
    }
    fn touch(&mut self) {
        let i = self.view.index;
        if self.original.get(&i) == Some(&self.page().bubbles) {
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
    pub fn undo(&mut self, redo: bool) {
        self.end_drag();
        self.typing = None;
        let i = self.view.index;
        let h = self.history.entry(i).or_default();
        let (from, to) = if redo {
            (&mut h.future, &mut h.past)
        } else {
            (&mut h.past, &mut h.future)
        };
        if let Some(prev) = from.pop() {
            let slot = &mut self.source.book.pages[i].bubbles;
            self.original.entry(i).or_insert_with(|| slot.clone());
            to.push(std::mem::replace(slot, prev));
            self.selected = self.selected.filter(|k| *k < slot.len());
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
        let before = p.bubbles.clone();
        f(&mut p.bubbles[index]);
        let join = typing
            && self.typing.is_some_and(|(j, k, time)| {
                i == j && k == index && time.elapsed() < Duration::from_millis(700)
            });
        self.typing = typing.then_some((i, index, Instant::now()));
        self.changed(before, join);
    }
    pub fn add(&mut self) {
        self.end_drag();
        self.typing = None;
        let p = &mut self.source.book.pages[self.view.index];
        let before = p.bubbles.clone();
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
        self.end_drag();
        self.typing = None;
        if !matches!(action, Action::Zoom(_) | Action::Fit) {
            self.selected = None
        }
        self.view.apply(action, self.source.book.pages.len());
    }
    pub fn select_at(&mut self, x: f32, y: f32) {
        self.end_drag();
        self.typing = None;
        if let Some(action) = self.view.action_at(x, y) {
            self.navigate(action)
        }
    }
    pub fn held(&self) -> bool {
        self.drag.is_some()
    }
    pub fn handles(&self) -> Option<(Box2, Option<(f32, f32)>)> {
        let (paper, _) = self.view.paper()?;
        let b = self.page().bubbles.get(self.selected?)?;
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
        if !tail {
            self.selected = self
                .page()
                .bubbles
                .iter()
                .enumerate()
                .rev()
                .find_map(|(id, b)| {
                    if b.hidden || b.locked || b.sticker.is_some() {
                        return None;
                    }
                    let l = Layout::new(b);
                    let k = paper.2 / self.page().width as f32;
                    let dx = x - paper.0 - paper.2 * b.center[0] as f32;
                    let dy = y - paper.1 - paper.3 * b.center[1] as f32;
                    (dx.abs() <= l.rx * k && dy.abs() <= l.ry * k).then_some(id)
                });
        }
        let Some(id) = self.selected else {
            return false;
        };
        let b = &self.page().bubbles[id];
        if b.locked {
            return false;
        }
        let target = if tail { b.tail } else { b.center };
        self.typing = None;
        self.drag = Some(Drag {
            before: self.page().bubbles.clone(),
            tail,
            dx: x - paper.0 - paper.2 * target[0] as f32,
            dy: y - paper.1 - paper.3 * target[1] as f32,
        });
        true
    }
    pub fn motion(&mut self, x: f32, y: f32) {
        let (Some(drag), Some(id), Some((paper, _))) =
            (&self.drag, self.selected, self.view.paper())
        else {
            return;
        };
        let i = self.view.index;
        let b = &mut self.source.book.pages[i].bubbles[id];
        let slot = if drag.tail {
            &mut b.tail
        } else {
            &mut b.center
        };
        let pos = [
            ((x - paper.0 - drag.dx) / paper.2).clamp(0., 1.) as f64,
            ((y - paper.1 - drag.dy) / paper.3).clamp(0., 1.) as f64,
        ];
        if (pos[0] - slot[0]).abs() + (pos[1] - slot[1]).abs() > 0.00001 {
            self.original
                .entry(i)
                .or_insert_with(|| drag.before.clone());
            *slot = pos;
            self.touch();
        }
    }
    pub fn end_drag(&mut self) {
        if let Some(d) = self.drag.take() {
            self.changed(d.before, false)
        }
    }
    pub fn due(&self) -> bool {
        self.dirty_since
            .is_some_and(|t| t.elapsed() >= Duration::from_secs(300))
            && !self.held()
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
            message: "CPUI 嵌字".into(),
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
