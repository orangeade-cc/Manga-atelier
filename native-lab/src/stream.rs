//! Bounded, session-local rendering for the CPUI reader.
//! Only the background thread decodes assets. Its requests never contain live lettering.
use crate::{
    Source, draw_frame,
    scene::{Op, View},
};
use manga_core::Panel;
use std::{
    collections::{HashMap, VecDeque},
    hash::Hash,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, Sender},
    },
};
use tiny_skia::{Color, FilterQuality, Pixmap, PixmapPaint, Transform};

const MIB: usize = 1024 * 1024;
const BASE: usize = 32 * MIB;
const MINI: usize = 12 * MIB;
const DECODE: usize = 24 * MIB;
type Key = (usize, bool);

pub(crate) struct Lru<K> {
    pub(crate) pixels: HashMap<K, Pixmap>,
    order: VecDeque<K>,
    bytes: usize,
    limit: usize,
}
impl<K: Clone + Hash + Eq> Lru<K> {
    pub(crate) fn new(limit: usize) -> Self {
        Self {
            pixels: HashMap::new(),
            order: VecDeque::new(),
            bytes: 0,
            limit,
        }
    }
    pub(crate) fn touch(&mut self, k: &K) -> bool {
        if !self.pixels.contains_key(k) {
            return false;
        }
        self.order.retain(|x| x != k);
        self.order.push_back(k.clone());
        true
    }
    pub(crate) fn put(&mut self, k: K, p: Pixmap) {
        self.invalidate(&k);
        let len = p.data().len();
        if len > self.limit {
            return;
        }
        while self.bytes + len > self.limit {
            let old = self.order.pop_front().unwrap();
            self.bytes -= self.pixels.remove(&old).unwrap().data().len()
        }
        self.bytes += len;
        self.order.push_back(k.clone());
        self.pixels.insert(k, p);
    }
}

struct Job {
    key: Key,
    epoch: u64,
    size: (u32, u32),
    panels: Vec<Panel>,
}
struct Finished {
    key: Key,
    image: Option<Pixmap>,
    missing: bool,
    decodes: usize,
    asset_bytes: usize,
}

fn dimensions(w: u32, h: u32, small: bool) -> (u32, u32) {
    let (w, h) = (w as f64, h as f64);
    let k = if small {
        (160. / w).min(240. / h)
    } else {
        1f64.min((2_000_000. / (w * h)).sqrt())
            .min(4096. / w)
            .min(4096. / h)
    };
    (
        (w * k).round().max(1.) as u32,
        (h * k).round().max(1.) as u32,
    )
}
pub(crate) fn decode(dir: &Path, name: &str) -> Option<Pixmap> {
    let file = dir.join(name).canonicalize().ok()?;
    if file.parent() != Some(dir) {
        return None;
    }
    if crate::media::is_svg(&file) {
        return crate::media::raster(&file);
    }
    let mut reader = image::ImageReader::open(file)
        .ok()?
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(96 * 1024 * 1024);
    reader.limits(limits);
    let img = reader.decode().ok()?.into_rgba8();
    let size = tiny_skia::IntSize::from_wh(img.width(), img.height())?;
    let mut data = img.into_raw();
    for px in data.as_chunks_mut::<4>().0 {
        let a = px[3] as u16;
        if a < 255 {
            for c in &mut px[..3] {
                *c = ((*c as u16 * a + 127) / 255) as u8;
            }
        }
    }
    Pixmap::from_vec(data, size)
}
fn worker(dir: PathBuf, rx: Receiver<Job>, tx: Sender<Finished>, epoch: Arc<AtomicU64>) {
    let mut assets = Lru::new(DECODE);
    let mut decodes = 0;
    while let Ok(job) = rx.recv() {
        let mut image = Pixmap::new(job.size.0, job.size.1).unwrap();
        image.fill(Color::WHITE);
        let mut missing = false;
        let mut cancelled = false;
        for f in &job.panels {
            if epoch.load(Ordering::Relaxed) != job.epoch {
                cancelled = true;
                break;
            }
            if let Some(name) = &f.image {
                if assets.touch(name) {
                    draw_frame(&mut image, f, assets.pixels.get(name))
                } else if let Some(raw) = decode(&dir, name) {
                    decodes += 1;
                    draw_frame(&mut image, f, Some(&raw));
                    assets.put(name.clone(), raw);
                } else {
                    missing = true;
                    draw_frame(&mut image, f, None)
                }
            } else {
                draw_frame(&mut image, f, None)
            }
        }
        if tx
            .send(Finished {
                key: job.key,
                image: (!cancelled).then_some(image),
                missing,
                decodes,
                asset_bytes: assets.bytes,
            })
            .is_err()
        {
            break;
        }
    }
}

fn plan(v: &View, count: usize, direction: isize) -> Vec<Key> {
    let mut jobs = Vec::with_capacity(18);
    if !v.overview {
        for delta in [0, direction, -direction, direction * 2]
            .into_iter()
            .take(1 + v.prefetch.min(3))
        {
            if let Some(i) = v.index.checked_add_signed(delta).filter(|i| *i < count) {
                jobs.push((i, false))
            }
        }
    }
    for &i in &v.visible_pages {
        if i < count {
            jobs.push((i, true));
        }
    }
    for op in &v.ops {
        if let Op::Pic(i, true, ..) = *op
            && !jobs.contains(&(i, true))
        {
            jobs.push((i, true))
        }
    }
    jobs
}

pub struct Stream {
    queue: Sender<Job>,
    replies: Receiver<Finished>,
    epoch: Arc<AtomicU64>,
    busy: Option<Key>,
    last: Option<usize>,
    direction: isize,
    base: Lru<usize>,
    thumb: Lru<usize>,
    display: Option<(usize, Pixmap)>,
    reject: bool,
    previous: Vec<manga_core::Bubble>,
    pub updated_pixels: usize,
    missing: std::collections::HashSet<usize>,
    pub decodes: usize,
    pub asset_bytes: usize,
    pub discarded: usize,
}
impl Stream {
    pub fn new(root: &Path) -> Self {
        let dir = root
            .join("assets")
            .canonicalize()
            .unwrap_or_else(|_| root.join("assets"));
        let (queue, rx) = mpsc::channel();
        let (tx, replies) = mpsc::channel();
        let epoch = Arc::new(AtomicU64::new(0));
        let flag = epoch.clone();
        std::thread::spawn(move || worker(dir, rx, tx, flag));
        Self {
            queue,
            replies,
            epoch,
            busy: None,
            last: None,
            direction: 1,
            base: Lru::new(BASE),
            thumb: Lru::new(MINI),
            display: None,
            reject: false,
            previous: vec![],
            updated_pixels: 0,
            missing: Default::default(),
            decodes: 0,
            asset_bytes: 0,
            discarded: 0,
        }
    }
    pub fn invalidate_page(&mut self, i: usize) {
        self.base.invalidate(&i);
        self.thumb.invalidate(&i);
        self.missing.remove(&i);
        if self.display.as_ref().is_some_and(|(k, _)| *k == i) {
            self.display = None
        }
        if self.busy.is_some_and(|(k, _)| k == i) {
            self.epoch.fetch_add(1, Ordering::Relaxed);
            self.reject = true;
        }
    }
    pub fn cached_bytes(&self) -> usize {
        self.base.bytes
            + self.thumb.bytes
            + self.asset_bytes
            + self.display.as_ref().map_or(0, |(_, p)| p.data().len())
    }
    pub fn ready(&self, i: usize) -> bool {
        self.base.pixels.contains_key(&i)
    }
    pub fn missing(&self, i: usize) -> bool {
        self.missing.contains(&i)
    }
    pub fn get(&self, i: usize, small: bool) -> Option<&Pixmap> {
        if !small
            && let Some((page, image)) = &self.display
            && *page == i
        {
            return Some(image);
        }
        self.thumb.pixels.get(&i)
    }
    fn thumbnail(&mut self, src: &Source, i: usize) {
        let p = src.page(i);
        let (w, h) = dimensions(p.width, p.height, true);
        let full = &self.base.pixels[&i];
        let mut mini = Pixmap::new(w, h).unwrap();
        let transform = Transform::from_scale(
            w as f32 / full.width() as f32,
            h as f32 / full.height() as f32,
        );
        mini.draw_pixmap(
            0,
            0,
            full.as_ref(),
            &PixmapPaint {
                quality: FilterQuality::Bilinear,
                ..Default::default()
            },
            transform,
            None,
        );
        src.lettering(i, &mut mini);
        self.thumb.put(i, mini)
    }
    // Only one job may be in flight. Rebuild priorities from the current viewport
    // instead of appending obsolete work as the user scrolls.
    pub fn poll(&mut self, src: &Source, v: &mut View) -> bool {
        let i = v.index;
        if let Some(old) = self.last.replace(i)
            && old != i
        {
            self.direction = if i > old { 1 } else { -1 };
        }
        let jobs = plan(v, src.book.pages.len(), self.direction);
        if let Some(active) = self.busy
            && (!jobs.contains(&active) || (!v.overview && !self.ready(i) && active != (i, false)))
        {
            self.epoch.fetch_add(1, Ordering::Relaxed);
        }
        if let Ok(done) = self.replies.try_recv() {
            self.busy = None;
            self.decodes = done.decodes;
            self.asset_bytes = done.asset_bytes;
            let (j, small) = done.key;
            if !std::mem::take(&mut self.reject)
                && let Some(mut pix) = done.image
                && jobs.contains(&done.key)
            {
                if done.missing {
                    self.missing.insert(j);
                } else {
                    self.missing.remove(&j);
                }
                crate::paint::draw_ink(&mut pix, src.page(j));
                if small {
                    src.lettering(j, &mut pix);
                    self.thumb.put(j, pix);
                } else {
                    self.base.put(j, pix);
                    self.thumbnail(src, j)
                }
            } else {
                self.discarded += 1
            }
        }
        if let Some(j) = v.dirty.take() {
            if self.base.pixels.contains_key(&j) {
                self.thumbnail(src, j)
            } else if j != i || v.overview {
                self.thumb.invalidate(&j)
            }
            if let Some((id, image)) = &mut self.display
                && *id == j
                && let Some(base) = self.base.pixels.get(&j)
            {
                let (w, h) = (base.width(), base.height());
                if let Some([x, y, x2, y2]) =
                    crate::letters::damage(&self.previous, src.page(j), w, h)
                    && let Some(area) =
                        tiny_skia::IntRect::from_ltrb(x as i32, y as i32, x2 as i32, y2 as i32)
                    && let Some(mut patch) = base.clone_rect(area)
                {
                    self.updated_pixels = (patch.width() * patch.height()) as usize;
                    src.letter_region(j, &mut patch, [w, h], [x, y]);
                    image.draw_pixmap(
                        x as i32,
                        y as i32,
                        patch.as_ref(),
                        &PixmapPaint::default(),
                        Transform::identity(),
                        None,
                    );
                }
                self.previous.clone_from(&src.page(j).bubbles);
            }
        }
        if v.overview {
            self.display = None
        } else if self.display.as_ref().map(|x| x.0) != Some(i) {
            self.display = self.base.pixels.get(&i).map(|image| {
                self.previous.clone_from(&src.page(i).bubbles);
                let mut composed = image.clone();
                src.lettering(i, &mut composed);
                (i, composed)
            })
        }
        let mut next = None;
        for &(j, small) in jobs.iter().rev() {
            let hit = if small {
                self.thumb.touch(&j)
            } else {
                self.base.touch(&j)
            };
            if !hit {
                next = Some((j, small))
            }
        }
        if self.busy.is_none()
            && let Some((j, small)) = next
        {
            let page = src.page(j);
            let panels = if let Some(full) = page.full.as_ref().filter(|_| page.whole) {
                vec![full.clone()]
            } else {
                page.panels.clone()
            };
            let job = Job {
                key: (j, small),
                size: dimensions(page.width, page.height, small),
                panels,
                epoch: self.epoch.load(Ordering::Relaxed),
            };
            if self.queue.send(job).is_ok() {
                self.busy = next
            }
        }
        self.busy.is_some()
    }
}
impl<K: Clone + Hash + Eq> Lru<K> {
    fn invalidate(&mut self, k: &K) {
        if let Some(p) = self.pixels.remove(k) {
            self.order.retain(|x| x != k);
            self.bytes -= p.data().len()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{Action, Box2};
    use std::time::{Duration, Instant};

    #[test]
    fn prioritizes_current_then_direction() {
        let mut v = View::default();
        v.index = 7;
        assert_eq!(
            plan(&v, 10, 1),
            vec![(7, false), (8, false), (6, false), (9, false)]
        );
        assert_eq!(
            plan(&v, 10, -1),
            vec![(7, false), (6, false), (8, false), (5, false)]
        );
        v.index = 0;
        assert_eq!(plan(&v, 10, -1), vec![(0, false), (1, false)]);
        v.overview = true;
        let r = Box2(0., 0., 160., 200.);
        v.ops.push(Op::Pic(9, true, r, r));
        v.ops.push(Op::Pic(9, true, r, r));
        assert_eq!(plan(&v, 10, 1), vec![(9, true)]);
    }
    #[test]
    fn bounded_lru_respects_access_and_replacement() {
        let mut bank = Lru::new(80);
        for i in 0..2 {
            bank.put(i, Pixmap::new(2, 5).unwrap())
        }
        assert!(bank.touch(&0));
        bank.put(2, Pixmap::new(2, 4).unwrap());
        assert_eq!(bank.bytes, 72);
        assert!(!bank.touch(&1));
        bank.put(2, Pixmap::new(1, 4).unwrap());
        assert_eq!(bank.bytes, 56);
        bank.put(5, Pixmap::new(6, 5).unwrap());
        assert_eq!(bank.bytes, 56);
        assert!(!bank.touch(&5));
    }
    fn drain(queue: &mut Stream, src: &Source, v: &mut View) {
        let start = Instant::now();
        while queue.poll(src, v) {
            assert!(start.elapsed() < Duration::from_secs(30));
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    #[test]
    fn rotated_overlay_and_interleaved_frames_match_full_render() {
        let Ok(root) = std::env::var("LAB_DEMO") else {
            return;
        };
        let dir = Path::new(&root);
        let mut src = Source::open_stream(dir).unwrap();
        let mut queue = Stream::new(dir);
        let mut v = View::default();
        v.apply(Action::Goto(1), src.book.pages.len());
        let p = &mut src.book.pages[1];
        p.stack = crate::letters::stack(p)
            .into_iter()
            .map(str::to_owned)
            .collect();
        let b = &mut p.bubbles[0];
        b.text = "「等一下……」\n雪停了——".into();
        b.style = Some(manga_core::Lettering {
            rotation: 32,
            outline: Some(4),
            size: 32,
            ..crate::letters::default_style()
        });
        v.layout(&src, 1200., 760., "test");
        drain(&mut queue, &src, &mut v);
        let before = queue.decodes;
        src.book.pages[1].bubbles[0].center = [0.28, 0.23];
        v.dirty = Some(1);
        drain(&mut queue, &src, &mut v);
        assert_eq!(queue.decodes, before);
        let actual = queue.get(1, false).unwrap();
        assert!(
            queue.updated_pixels > 0
                && queue.updated_pixels < (actual.width() * actual.height()) as usize
        );
        let mut expected = queue.base.pixels[&1].clone();
        src.lettering(1, &mut expected);
        let diff = expected
            .data()
            .iter()
            .zip(actual.data())
            .filter(|(a, b)| a.abs_diff(**b) > 2)
            .count();
        assert!(diff < 300, "rotated patch differs at {diff} channels");
        let p = &mut src.book.pages[1];
        let bubble = p.stack.remove(p.panels.len());
        p.stack.insert(0, bubble);
        queue.invalidate_page(1);
        assert!(queue.get(1, true).is_none());
        drain(&mut queue, &src, &mut v);
        let export = crate::paint::render(&src, 1, 1, dir).unwrap();
        let display = queue.get(1, false).unwrap();
        assert_eq!(export.width(), display.width());
        assert!(export.data() == display.data());
        assert!(expected.data() != display.data());
    }
    #[test]
    fn late_reply_does_not_replace_page_and_edit_reuses_base() {
        let Ok(root) = std::env::var("LAB_DEMO") else {
            return;
        };
        let dir = Path::new(&root);
        let mut src = Source::open_stream(dir).unwrap();
        assert!(src.files.is_empty() && src.font.get().is_none());
        let mut queue = Stream::new(dir);
        let mut v = View::default();
        let n = src.book.pages.len();
        assert!(n >= 10);
        v.layout(&src, 1200., 760., "test");
        assert!(queue.poll(&src, &mut v));
        v.apply(Action::Goto(n - 2), n);
        v.layout(&src, 1200., 760., "test");
        drain(&mut queue, &src, &mut v);
        assert_eq!(queue.display.as_ref().unwrap().0, n - 2);
        assert!(!queue.ready(1));
        assert!(queue.discarded >= 1);
        v.apply(Action::Goto(1), n);
        v.layout(&src, 1200., 760., "test");
        drain(&mut queue, &src, &mut v);
        let before = queue.decodes;
        let rendered = queue.get(1, false).unwrap().clone();
        src.book.pages[1].bubbles[0].center = [0.47, 0.35];
        v.dirty = Some(1);
        drain(&mut queue, &src, &mut v);
        assert_eq!(queue.decodes, before);
        assert!((1..832 * 1216).contains(&queue.updated_pixels));
        let mut full = queue.base.pixels[&1].clone();
        src.lettering(1, &mut full);
        let diff = full
            .data()
            .iter()
            .zip(queue.get(1, false).unwrap().data())
            .filter(|(a, b)| a.abs_diff(**b) > 2)
            .count();
        assert!(diff < 150, "difference {diff}");
        assert_ne!(rendered.data(), queue.get(1, false).unwrap().data());
        assert!(queue.cached_bytes() <= BASE + MINI + DECODE + 8 * MIB);
    }
}
