use super::*;

fn targets(page: &Page) -> &[Panel] {
    if page.whole {
        page.full.as_slice()
    } else {
        &page.panels
    }
}
fn matches_page(query: &str, n: usize, title: &str) -> bool {
    let q = query.trim().to_lowercase();
    let number = |part: &str| part.trim().trim_start_matches('p').parse::<usize>().ok();
    q.is_empty()
        || q.split([',', '，', '、']).any(|part| {
            let part = part.trim();
            if let Some((left, right)) = part.split_once(['-', '–', '—'])
                && let (Some(a), Some(b)) = (number(left), number(right))
            {
                return (a.min(b)..=a.max(b)).contains(&n);
            }
            if let Some(p) = number(part) {
                return p == n;
            }
            !part.is_empty() && title.to_lowercase().contains(part)
        })
}
#[test]
fn page_ranges() {
    for n in [2, 3, 4, 8, 12] {
        assert!(matches_page("P02-4，8、12", n, ""));
    }
    assert!(!matches_page("1,5-8", 10, ""));
    assert!(matches_page("雪", 18, "雪中"));
}
impl Studio {
    pub(crate) fn redraw_page(&mut self, page: &Page) {
        self.chosen.clear();
        self.toggle_page(page);
        self.section = Section::Batch;
    }
    pub fn toggle_page(&mut self, page: &Page) {
        let frames = targets(page);
        let remove = frames
            .iter()
            .all(|f| self.chosen.contains(&(page.id.clone(), f.id.clone())));
        for f in frames {
            let key = (page.id.clone(), f.id.clone());
            if remove {
                self.chosen.remove(&key);
            } else {
                self.chosen.insert(key);
            }
        }
    }
    pub fn batch_marks(&self, ed: &Editor, f: &mut Frame<'_>, clip: Rect) {
        for op in &ed.view.ops {
            if let Op::Pic(i, true, b, _) = op
                && b.0 >= ed.view.rail
            {
                let page = ed.source.page(*i);
                let frames = targets(page);
                let count = frames
                    .iter()
                    .filter(|v| self.chosen.contains(&(page.id.clone(), v.id.clone())))
                    .count();
                let blue = Color::hex(0x096edc);
                let Box2(x, y, w, h) = *b;
                if !page.whole {
                    for (j, panel) in frames.iter().enumerate() {
                        let hover = self.batch_hover == Some((*i, j));
                        if !hover
                            && (count == frames.len()
                                || !self.chosen.contains(&(page.id.clone(), panel.id.clone())))
                        {
                            continue;
                        }
                        let [a, c, d, e] = panel.rect.map(|n| n as f32);
                        let (left, top) = (x + a * w, y + c * h);
                        let color = if hover { Color::hex(0xeb791b) } else { blue };
                        f.rect(
                            Rect::new(left, top, d * w, e * h),
                            color.alpha(if hover { 0.27 } else { 0.13 }),
                        );
                        f.rounded(Rect::new(left, top, 18., 18.), 4., color);
                        f.text(
                            Font::ui(12.),
                            (left + 4., top + 13.),
                            &(j + 1).to_string(),
                            Color::hex(0xffffff),
                            clip,
                        );
                    }
                }
                if count == 0 {
                    continue;
                }
                for border in [
                    Box2(x - 2., y - 2., w + 4., 3.),
                    Box2(x - 2., y + h - 1., w + 4., 3.),
                    Box2(x - 2., y, 3., h),
                    Box2(x + w - 1., y, 3., h),
                ] {
                    f.rounded(rect(border), 1., blue)
                }
                f.rounded(Rect::new(x + w - 49., y + 4., 45., 23.), 6., blue);
                f.text(
                    Font::ui(13.),
                    (x + w - 42., y + 20.),
                    &format!("{count} / {}", frames.len()),
                    Color::hex(0xffffff),
                    clip,
                );
            }
        }
    }
    #[cfg(test)]
    pub(crate) fn check_batch_search(&mut self, ed: &Editor) {
        self.batch_query = "2-4, 38".into();
        assert_eq!(self.listed_pages(ed), vec![1, 2, 3, 37]);
        self.batch_selection = true;
        assert_eq!(self.listed_pages(ed), vec![1]);
        self.batch_selection = false;
        self.batch_query.clear();
    }
    fn listed_pages(&self, ed: &Editor) -> Vec<usize> {
        let start = ed.view.grid_start;
        let end = start + ed.view.capacity();
        ed.source
            .book
            .pages
            .iter()
            .enumerate()
            .filter(|(i, p)| {
                if self.batch_selection
                    && !targets(p)
                        .iter()
                        .any(|f| self.chosen.contains(&(p.id.clone(), f.id.clone())))
                {
                    return false;
                }
                if self.batch_query.trim().is_empty() {
                    self.batch_selection || (start..end).contains(i)
                } else {
                    matches_page(&self.batch_query, *i + 1, &p.title)
                }
            })
            .map(|(i, _)| i)
            .collect()
    }
    pub fn batch_header(&mut self, ed: &mut Editor, ui: &mut Ui<'_>) {
        self.chosen.retain(|(page, frame)| {
            ed.source
                .book
                .pages
                .iter()
                .any(|p| &p.id == page && targets(p).iter().any(|f| &f.id == frame))
        });
        let pages = self
            .chosen
            .iter()
            .map(|p| &p.0)
            .collect::<HashSet<_>>()
            .len();
        ui.row().w_fill().gap(6).items_center().children(|ui| {
            let search = ui
                .text_input(&mut self.batch_query)
                .placeholder("页码、标题或 2-5, 9")
                .w_fill()
                .response();
            self.batch_typing = search.focused();
            if !self.batch_query.is_empty() && mini(ui, "清空搜索", Icon::Close, false) {
                self.batch_query.clear();
            }
            if search.changed() || search.submitted() {
                if let Some(i) = self.listed_pages(ed).first() {
                    let cap = ed.view.capacity();
                    ed.view.grid_start = i / cap * cap;
                }
                ui.request_repaint();
            }
            let btn = ui.button(format!("已选 {pages} 页")).small();
            if (if self.batch_selection {
                btn.primary()
            } else {
                btn.outline()
            })
            .clicked()
            {
                self.batch_selection = !self.batch_selection;
            }
        });
        ui.row().gap(4).w_fill().children(|ui| {
            let searching = !self.batch_query.trim().is_empty();
            if ui
                .button(if searching {
                    "选匹配页"
                } else {
                    "选本组"
                })
                .small()
                .disabled(self.batch_selection)
                .w_fill()
                .clicked()
            {
                for i in self.listed_pages(ed) {
                    let p = ed.source.page(i);
                    for f in targets(p) {
                        self.chosen.insert((p.id.clone(), f.id.clone()));
                    }
                }
            }
            if ui.button("整话缺图").small().w_fill().clicked() {
                self.chosen.clear();
                self.batch_query.clear();
                for p in &ed.source.book.pages {
                    for f in targets(p) {
                        if f.image.is_none() {
                            self.chosen.insert((p.id.clone(), f.id.clone()));
                        }
                    }
                }
                self.batch_selection = !self.chosen.is_empty();
                if self.batch_selection
                    && let Some(i) = self.listed_pages(ed).first()
                {
                    let cap = ed.view.capacity();
                    ed.view.grid_start = i / cap * cap;
                }
            }
            if ui
                .button("清空")
                .small()
                .ghost()
                .disabled(self.chosen.is_empty())
                .clicked()
            {
                self.chosen.clear();
                self.batch_selection = false;
            }
        });
        if ui
            .button(format!("重绘所选   ·   {} 张", self.chosen.len()))
            .icon(Icon::Play)
            .primary()
            .w_fill()
            .disabled(self.chosen.is_empty())
            .clicked()
        {
            if !self.confirm.is_empty() {
                self.section = Section::Queue;
                return;
            }
            let waiting = self.queue.len();
            self.submit(ed, "chosen");
            if self.queue.len() > waiting || !self.confirm.is_empty() {
                self.chosen.clear();
                if self.section == Section::Batch {
                    self.section = Section::Queue
                }
            }
        }
    }
    pub fn batch(&mut self, ed: &mut Editor, ui: &mut Ui<'_>) {
        self.batch_hover = None;
        let bg = ui.theme().surface;
        let list = self.listed_pages(ed);
        if list.is_empty() {
            ui.text(if self.batch_selection {
                "未选中匹配页"
            } else {
                "没有匹配的页面"
            })
            .muted();
        }
        for i in list {
            let page = ed.source.page(i);
            let frames = targets(page);
            if frames.is_empty() {
                continue;
            }
            let count = frames
                .iter()
                .filter(|v| self.chosen.contains(&(page.id.clone(), v.id.clone())))
                .count();
            ui.column()
                .w_fill()
                .p(6)
                .gap(4)
                .bg(bg)
                .rounded_md()
                .children(|ui| {
                    ui.row().w_fill().items_center().gap(4).children(|ui| {
                        if mini(ui, "在总览中定位", Icon::Locate, false) {
                            let cap = ed.view.capacity();
                            ed.view.grid_start = i / cap * cap;
                            ui.request_repaint();
                        }
                        let label = format!(
                            "P{:02}   {}",
                            i + 1,
                            page.title.chars().take(10).collect::<String>()
                        );
                        let b = ui.button(label).w_fill().small();
                        if (if count == frames.len() {
                            b.primary()
                        } else {
                            b.ghost()
                        })
                        .clicked()
                        {
                            self.toggle_page(page)
                        }
                        ui.text(if page.whole {
                            "整页".to_string()
                        } else {
                            format!("{count}/{}", frames.len())
                        })
                        .muted();
                    });
                    if !page.whole && frames.len() > 1 {
                        ui.flow().gap(4).w_fill().children(|ui| {
                            for (j, frame) in frames.iter().enumerate() {
                                let key = (page.id.clone(), frame.id.clone());
                                let on = self.chosen.contains(&key);
                                let b = ui.button(j + 1).w(34).small();
                                let r = (if on { b.primary() } else { b }).response();
                                ui.tooltip(&r, &frame.prompt);
                                if r.hovered() {
                                    self.batch_hover = Some((i, j));
                                }
                                if r.clicked() {
                                    if on {
                                        self.chosen.remove(&key);
                                    } else {
                                        self.chosen.insert(key);
                                    }
                                }
                            }
                        });
                    }
                });
        }
    }
}
