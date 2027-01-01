use super::*;
use manga_core::ReviewState;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Filter {
    #[default]
    All,
    Missing,
    Pending,
    Rework,
    Passed,
}
#[derive(Default)]
struct PageState {
    missing: usize,
    review: Option<ReviewState>,
}
impl PageState {
    fn matches(&self, filter: Filter) -> bool {
        match filter {
            Filter::All => true,
            Filter::Missing => self.missing > 0,
            Filter::Pending => self.review.is_none(),
            Filter::Rework => self.review == Some(ReviewState::Rework),
            Filter::Passed => self.review == Some(ReviewState::Passed),
        }
    }
}

#[derive(Default)]
pub(super) struct Overview {
    pub open: bool,
    position: Option<(f32, f32)>,
    size: Option<(f32, f32)>,
    pub(super) movement: Option<(f32, f32, bool)>,
    query: String,
    filter: Filter,
    generation: Option<u64>,
    states: Vec<PageState>,
    cells: Vec<(usize, Box2)>,
    pub(super) dragging: Option<(String, f32, f32)>,
    context: Option<String>,
    marker: Option<Box2>,
    ghost: Option<(usize, f32, f32)>,
    jump: bool,
    resizing: bool,
}

fn filtered(ed: &Editor, q: &str, filter: Filter, states: &[PageState]) -> Vec<usize> {
    let q = q.trim().to_lowercase();
    let number = q
        .strip_prefix('p')
        .unwrap_or(&q)
        .trim()
        .parse::<usize>()
        .ok();
    ed.source
        .book
        .pages
        .iter()
        .enumerate()
        .filter(|(i, p)| {
            states[*i].matches(filter)
                && (if let Some(n) = number {
                    *i + 1 == n
                } else {
                    q.is_empty()
                        || p.title.to_lowercase().contains(&q)
                        || p.bubbles.iter().any(|b| b.text.to_lowercase().contains(&q))
                })
        })
        .map(|(i, _)| i)
        .collect()
}

impl Window {
    pub(super) fn show_overview(&mut self) {
        self.overview.open = true;
        self.overview.jump = true;
        self.overview.query.clear();
        self.finish_type(true);
        self.overview.filter = Filter::All;
        self.overview.generation = None;
        self.ed.end_drag();
    }
    pub(super) fn page_browser(&mut self, ui: &mut Ui<'_>) {
        let (w, h) = ui.window_size();
        let v = &mut self.overview;
        let ed = &mut self.ed;
        let (mut width, mut height) = v.size.unwrap_or((w - 76., h - 72.));
        let (mut x, mut y) = v.position.unwrap_or((38., 36.));
        if let Some((dx, dy, size)) = v.movement
            && let Some((px, py)) = ui.pointer()
        {
            if size {
                width = px - dx;
                height = py - dy;
            } else {
                x = px - dx;
                y = py - dy;
            }
        }
        width = width.clamp(680., w.max(680.));
        height = height.clamp(380., h.max(380.));
        x = x.clamp(0., (w - width).max(0.));
        y = y.clamp(0., (h - height).max(0.));
        if v.movement.is_some() {
            v.position = Some((x, y));
            v.size = Some((width, height));
            if !ui.input().down {
                v.movement = None
            }
        }
        let bg = ui.theme().background;
        let surface = ui.theme().surface;
        let mut tile = self.studio.prefs.tile.unwrap_or(174.).clamp(108., 300.);
        let mut go = None;
        let mut reorder = None;
        let mut close = false;
        ui.key("overview-shade", |ui| {
            ui.overlay(cpui::Place::At(0., 0.))
                .w(w)
                .h(h)
                .p(0)
                .bg(Color::hex(0x101a2c).alpha(0.32))
                .children(|ui| {
                    close = ui
                        .custom_area(83, Sizing::FILL, Sizing::FILL)
                        .opaque()
                        .clicked();
                });
        });
        ui.key("overview-box", |ui| {
            ui.overlay(cpui::Place::At(x, y))
                .w(width)
                .h(height)
                .bg(bg)
                .bordered()
                .rounded_lg()
                .p(10)
                .gap(9)
                .children(|ui| {
                    ui.row().items_center().w_fill().gap(10).children(|ui| {
                        let title = ui
                            .button(format!("总览   ·   {} 页", ed.source.book.pages.len()))
                            .ghost()
                            .icon(Icon::Files)
                            .w_fill()
                            .response();
                        if title.hovered() {
                            ui.set_cursor(cpui::CursorIcon::Move);
                        }
                        if title.pressed()
                            && ui.input().pressed
                            && let Some((px, py)) = ui.pointer()
                        {
                            v.movement = Some((px - x, py - y, false));
                        }
                        if title.double_clicked() {
                            v.size = None;
                            v.position = None;
                            v.movement = None;
                            ui.request_repaint();
                        }
                        if mini(ui, "查看生成记录", Icon::Image, false) {
                            self.gallery.project();
                            close = true;
                        }
                        let search = ui
                            .text_input(&mut v.query)
                            .placeholder("页码、标题或台词")
                            .w((width * 0.32).min(360.))
                            .response();
                        ui.focus_on_open(&search);
                        if search.changed() {
                            v.jump = true;
                        }
                        if !v.query.is_empty() && mini(ui, "清空搜索", Icon::Close, false) {
                            v.query.clear();
                            v.jump = true;
                        }
                        if ui
                            .slider(&mut tile, 108.0..=300.0)
                            .w((width * 0.24).min(300.))
                            .changed()
                        {
                            self.studio.prefs.tile = Some(tile);
                            v.resizing = true;
                            v.jump = true;
                        }
                        if v.resizing && !ui.input().down {
                            self.studio.save_settings();
                            v.resizing = false;
                        }
                        if mini(ui, "关闭总览", Icon::Close, false) {
                            close = true;
                        }
                    });
                    if v.generation != Some(ed.generation) {
                        v.states = ed
                            .source
                            .book
                            .pages
                            .iter()
                            .map(|p| {
                                let panels = if p.whole {
                                    p.full.as_slice()
                                } else {
                                    &p.panels
                                };
                                PageState {
                                    missing: panels.iter().filter(|f| f.image.is_none()).count(),
                                    review: atelier_native_lab::paint::status(p),
                                }
                            })
                            .collect();
                        v.generation = Some(ed.generation);
                    }
                    let mut list = filtered(ed, &v.query, v.filter, &v.states);
                    ui.row().items_center().w_fill().gap(10).children(|ui| {
                        let old = v.filter;
                        ui.segmented(&mut v.filter).small().children(|g| {
                            for (kind, label) in [
                                (Filter::All, "全部"),
                                (Filter::Missing, "缺图"),
                                (Filter::Pending, "未检查"),
                                (Filter::Rework, "返修"),
                                (Filter::Passed, "通过"),
                            ] {
                                let count = v.states.iter().filter(|p| p.matches(kind)).count();
                                g.item(kind, format!("{label}  {count}"));
                            }
                        });
                        if old != v.filter {
                            v.jump = true;
                            list = filtered(ed, &v.query, v.filter, &v.states);
                        }
                        ui.text("").w_fill();
                        if !v.query.trim().is_empty() {
                            ui.text(format!("找到 {} 页", list.len())).muted();
                        }
                        ui.text(format!("P{:02}", ed.view.index + 1)).muted();
                        if mini(ui, "定位当前页", Icon::Locate, false) {
                            v.query.clear();
                            v.filter = Filter::All;
                            list = filtered(ed, "", v.filter, &v.states);
                            v.jump = true;
                        }
                    });
                    if !v.query.trim().is_empty()
                        && ui.input().preedit.is_empty()
                        && ui.key_pressed(Key::Enter)
                    {
                        go = list.first().copied();
                    }
                    // Leave room for the page rail within the thumbnail cache, even on 4K displays.
                    let min_tile = (((width - 48.) * height / 68. / 1.46).sqrt() - 6.).max(108.);
                    let tile = tile.max(min_tile);
                    let cols = (((width - 48.) / (tile + 14.)).floor() as usize).max(1);
                    let cw = ((width - 48.) / cols as f32).floor();
                    let ph = ((cw - 22.).min(tile) * 1.46).floor();
                    let row = ph + 44.;
                    let rows = list.len().div_ceil(cols);
                    let total = (rows as f32 * row).max(height - 135.);
                    let mut content = None;
                    let (_, scroll) = ui
                        .scroll()
                        .w_fill()
                        .h_fill()
                        .p(0)
                        .gap(0)
                        .children_with_response(|ui| {
                            content =
                                Some(ui.custom_area(84, Sizing::FILL, total).opaque().response());
                        });
                    let offset = ui.scroll_offset(&scroll);
                    let area = scroll.rect();
                    if v.jump && area.h > 1. {
                        let target =
                            list.iter().position(|i| *i == ed.view.index).unwrap_or(0) / cols;
                        ui.set_scroll_offset(
                            &scroll,
                            if v.query.trim().is_empty() {
                                (target as f32 * row - (area.h - row) * 0.5).max(0.)
                            } else {
                                0.
                            },
                        );
                        v.jump = false;
                        ui.request_repaint();
                    }
                    let hit = content.unwrap();
                    let rect = hit.rect();
                    v.cells.clear();
                    v.marker = None;
                    v.ghost = None;
                    let first = (offset / row) as usize;
                    for (j, &i) in list
                        .iter()
                        .enumerate()
                        .skip(first * cols)
                        .take(((area.h / row).ceil() as usize + 1) * cols)
                    {
                        let cell = Box2(
                            rect.x + (j % cols) as f32 * cw + 4.,
                            rect.y + (j / cols) as f32 * row + 4.,
                            cw - 8.,
                            row - 8.,
                        );
                        v.cells.push((i, cell));
                        ed.view.visible_pages.push(i);
                    }
                    if ui.input().secondary {
                        v.context = None;
                    }
                    if let Some((px, py)) = ui.pointer()
                        && hit.hovered()
                        && let Some(&(i, cell)) = v.cells.iter().find(|(_, r)| r.has(px, py))
                    {
                        if ui.input().secondary {
                            v.context = Some(ed.source.page(i).id.clone());
                        }
                        let after = px > cell.0 + cell.2 * 0.5;
                        if ui.input().pressed {
                            v.dragging = Some((ed.source.page(i).id.clone(), px, py));
                        }
                        if let Some((ref id, sx, sy)) = v.dragging {
                            if (px - sx).hypot(py - sy) > 5. {
                                v.marker = Some(Box2(
                                    if after {
                                        cell.0 + cell.2 + 2.
                                    } else {
                                        cell.0 - 4.
                                    },
                                    cell.1,
                                    3.,
                                    cell.3,
                                ));
                                if ui.input().released
                                    && let Some(from) =
                                        ed.source.book.pages.iter().position(|p| p.id == *id)
                                    && from != i
                                {
                                    reorder = Some((
                                        from,
                                        i + usize::from(after) - usize::from(from < i),
                                    ));
                                }
                            } else if ui.input().released && ed.source.page(i).id == *id {
                                go = Some(i);
                            }
                        }
                    }
                    ui.context_menu(&hit).children(|ui| {
                        if let Some(id) = &v.context
                            && let Some(i) = ed.source.book.pages.iter().position(|p| &p.id == id)
                        {
                            close |=
                                context::page_menu(ui, ed, &mut self.tools, &mut self.studio, i);
                        }
                    });
                    if v.dragging.is_some()
                        && ui.input().down
                        && let Some((_, py)) = ui.pointer()
                    {
                        if let Some((ref id, sx, sy)) = v.dragging
                            && let Some((px, _)) = ui.pointer()
                            && (px - sx).hypot(py - sy) > 5.
                            && let Some(i) = ed.source.book.pages.iter().position(|p| &p.id == id)
                        {
                            v.ghost = Some((i, px, py));
                        }
                        let dy = if py < area.y + 24. {
                            -10.
                        } else if py > area.y + area.h - 24. {
                            10.
                        } else {
                            0.
                        };
                        if dy != 0. {
                            ui.set_scroll_offset(&scroll, (offset + dy).max(0.));
                            ui.request_repaint_after(Duration::from_millis(16));
                        }
                    }
                    if !ui.input().down {
                        v.dragging = None;
                    }
                    ui.row()
                        .w_fill()
                        .items_center()
                        .bg(surface)
                        .gap(5)
                        .p(4)
                        .rounded_md()
                        .children(|ui| {
                            let mut title = ed.page().title.clone();
                            ui.text(format!("  {:02}", ed.view.index + 1)).muted();
                            if ui.key(&ed.page().id, |ui| {
                                ui.text_input(&mut title).w_fill().changed()
                            }) {
                                ed.change(|p| p.title = title);
                            }
                            if mini(ui, "新页", Icon::Plus, false) {
                                ed.insert(false);
                                v.jump = true;
                            }
                            if mini(ui, "复制此页", Icon::Files, false) {
                                ed.insert(true);
                                v.jump = true;
                            }
                            if mini(
                                ui,
                                "留版并删除当前页",
                                Icon::Trash,
                                ed.source.book.pages.len() < 2,
                            ) {
                                ed.remove_page();
                                v.jump = true;
                            }
                            for name in ["封面", "警告", "篇末关注"] {
                                if ui
                                    .button(name)
                                    .small()
                                    .ghost()
                                    .disabled(
                                        name == "封面"
                                            && ed.panel().is_none_or(|p| p.image.is_none()),
                                    )
                                    .clicked()
                                {
                                    ed.supplement(name);
                                    v.jump = true;
                                }
                            }
                            let resize = ui.button("◢").small().ghost().response();
                            if resize.pressed()
                                && ui.input().pressed
                                && let Some((px, py)) = ui.pointer()
                            {
                                v.movement = Some((px - width, py - height, true));
                            }
                        });
                });
        });
        if let Some((from, to)) = reorder {
            ed.move_page(from, to);
            ui.request_repaint();
        }
        if let Some(i) = go {
            ed.navigate(Action::Goto(i));
            close = true;
        }
        if close {
            v.open = false;
            v.dragging = None;
            v.movement = None;
            ui.clear_focus();
            ui.request_repaint();
        }
    }
    pub(super) fn draw_overview(&self, f: &mut Frame<'_>, r: Rect) {
        let ed = &self.ed;
        let v = &self.overview;
        let blue = Color::hex(0x1778ea);
        let ink = Color::hex(if ed.view.dark { 0xe0e6ef } else { 0x1b2b44 });
        if v.cells.is_empty() {
            f.text(
                Font::ui(14.),
                (r.x + 20., r.y + 37.),
                "没有匹配的页面",
                ink,
                r,
            );
        }
        for &(i, cell) in &v.cells {
            let Some(page) = ed.source.book.pages.get(i) else {
                continue;
            };
            let ratio = page.width as f32 / page.height as f32;
            let h = (cell.3 - 36.).min((cell.2 - 12.) / ratio);
            let w = h * ratio;
            let b = Box2(cell.0 + (cell.2 - w) * 0.5, cell.1 + 6., w, h);
            let active = ed.view.index == i;
            if active {
                f.rounded(rect(cell), 7., blue.alpha(0.12));
            }
            f.rounded(
                rect(b.expand(if active { 2. } else { 1. })),
                2.,
                if active { blue } else { ink.alpha(0.13) },
            );
            if let Some(img) = self.cache.get(i, true) {
                f.pixels_scaled(rect(b), img.width(), img.height(), img.data(), r);
            }
            if let Some(state) = v.states.get(i) {
                let badge = match (&state.review, state.missing) {
                    (Some(ReviewState::Rework), _) => Some(("返修".to_string(), 0xc4423a)),
                    (_, n) if n > 0 => Some((format!("缺 {n}"), 0xa45a0b)),
                    (Some(ReviewState::Passed), _) => Some(("通过".to_string(), 0x137d61)),
                    _ => None,
                };
                if let Some((label, color)) = badge {
                    let pill = Rect::new(b.0 + 5., b.1 + 5., 44., 21.);
                    f.rounded(pill, 5., Color::hex(color));
                    f.text(
                        Font::ui(12.),
                        (pill.x + 9., pill.y + 15.),
                        &label,
                        Color::hex(0xffffff),
                        pill,
                    );
                }
            }
            let title: String = page
                .title
                .chars()
                .take(((cell.2 - 42.) / 13.) as usize)
                .collect();
            f.text(
                Font::ui(13.),
                (cell.0 + 8., cell.1 + cell.3 - 9.),
                &format!("{:02}    {title}", i + 1),
                if active { blue } else { ink },
                rect(cell),
            );
        }
        if let Some(b) = v.marker {
            f.rounded(rect(b), 1., blue);
        }
        if let Some((i, x, y)) = v.ghost
            && let Some(img) = self.cache.get(i, true)
        {
            let w = 94.;
            let h = w * img.height() as f32 / img.width() as f32;
            let b = Box2(x - w * 0.5, y - h * 0.32, w, h);
            f.rounded(rect(b.expand(3.)), 4., blue);
            f.pixels_scaled(rect(b), img.width(), img.height(), img.data(), r);
        }
    }
}

#[cfg(test)]
impl Window {
    pub(super) fn test_browser(&mut self, ctx: &mut cpui::Context, screen: &mut cpui::Offscreen) {
        let index = self.ed.view.index;
        self.show_overview();
        for _ in 0..4 {
            ctx.frame(screen, self);
        }
        let tap =
            |app: &mut Window, ctx: &mut cpui::Context, screen: &mut cpui::Offscreen, from, to| {
                for (pos, down, pressed, released) in [
                    (from, false, false, false),
                    (from, true, true, false),
                    (to, true, false, false),
                    (to, false, false, true),
                ] {
                    ctx.input.pointer = Some(pos);
                    ctx.input.pressed = pressed;
                    ctx.input.down = down;
                    ctx.input.released = released;
                    ctx.frame(screen, app);
                }
            };
        tap(self, ctx, screen, (230., 62.), (255., 77.));
        assert_eq!(self.overview.position, Some((63., 51.)));
        let a = self.ed.source.page(0).id.clone();
        tap(self, ctx, screen, (140., 180.), (440., 180.));
        assert_eq!(self.ed.source.page(1).id, a);
        tap(self, ctx, screen, (395., 180.), (105., 180.));
        assert_eq!(self.ed.source.page(0).id, a);
        ctx.input.pointer = Some((335., 280.));
        let initial_tile = self.studio.prefs.tile;
        for (size, delta, target) in [(108., 50000., 59), (300., -50000., 0)] {
            self.studio.prefs.tile = Some(size);
            for _ in 0..4 {
                ctx.frame(screen, self);
            }
            ctx.input.scroll = delta;
            for _ in 0..10 {
                ctx.frame(screen, self);
            }
            assert!(
                self.overview.cells.iter().any(|(i, _)| *i == target),
                "scroll to {target}"
            );
            for _ in 0..350 {
                if self
                    .overview
                    .cells
                    .iter()
                    .all(|(i, _)| self.cache.get(*i, true).is_some())
                {
                    break;
                }
                std::thread::sleep(Duration::from_millis(4));
                ctx.frame(screen, self);
            }
            assert!(
                self.overview
                    .cells
                    .iter()
                    .all(|(i, _)| self.cache.get(*i, true).is_some())
            );
        }
        self.studio.prefs.tile = initial_tile;
        for _ in 0..4 {
            ctx.frame(screen, self);
        }
        ctx.input.scroll = 620.;
        for _ in 0..4 {
            ctx.frame(screen, self);
        }
        let (target, b) = self
            .overview
            .cells
            .iter()
            .copied()
            .find(|(_, r)| r.1 >= 120. && r.1 < 500.)
            .unwrap();
        assert!(target >= 7);
        let pt = (b.0 + 30., b.1 + 30.);
        tap(self, ctx, screen, pt, pt);
        assert_eq!(self.ed.view.index, target);
        self.show_overview();
        ctx.frame(screen, self);
        assert_eq!(
            filtered(&self.ed, "P01", Filter::All, &self.overview.states),
            vec![0]
        );
        assert_eq!(
            filtered(&self.ed, "1", Filter::All, &self.overview.states),
            vec![0]
        );
        assert!(filtered(&self.ed, "", Filter::Missing, &self.overview.states).contains(&11));
        self.overview.query = "60".into();
        for _ in 0..3 {
            ctx.frame(screen, self);
        }
        assert_eq!(self.ed.view.visible_pages, vec![59]);
        tap(self, ctx, screen, (145., 180.), (145., 180.));
        assert_eq!(self.ed.view.index, 59);
        assert!(!self.overview.open);
        self.ed.navigate(Action::Goto(index));
        for _ in 0..3 {
            ctx.frame(screen, self);
        }
    }
}
