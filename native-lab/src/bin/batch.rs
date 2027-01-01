use super::*;

fn targets(page: &Page) -> &[Panel] {
    if page.whole {
        page.full.as_slice()
    } else {
        &page.panels
    }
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
                if count == 0 {
                    continue;
                }
                let blue = Color::hex(0x096edc);
                let Box2(x, y, w, h) = *b;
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
    pub fn batch(&mut self, ed: &mut Editor, ui: &mut Ui<'_>) {
        let n = ed.source.book.pages.len();
        let start = ed.view.grid_start.min(n - 1);
        let end = (start + ed.view.capacity()).min(n);
        ui.heading("选页重绘");
        ui.row().w_fill().items_center().children(|ui| {
            if mini(ui, "上一组", Icon::ChevronLeft, start == 0) {
                ed.navigate(Action::Move(-1))
            }
            ui.text(format!("{} – {}   /   {n}", start + 1, end))
                .w_fill();
            if mini(ui, "下一组", Icon::ChevronRight, end == n) {
                ed.navigate(Action::Move(1))
            }
        });
        ui.row().gap(4).w_fill().children(|ui| {
            if ui.button("选本组").small().w_fill().clicked() {
                for p in &ed.source.book.pages[start..end] {
                    for f in targets(p) {
                        self.chosen.insert((p.id.clone(), f.id.clone()));
                    }
                }
            }
            if ui.button("只选缺图").small().w_fill().clicked() {
                self.chosen.clear();
                for p in &ed.source.book.pages {
                    for f in targets(p) {
                        if f.image.is_none() {
                            self.chosen.insert((p.id.clone(), f.id.clone()));
                        }
                    }
                }
            }
            if ui.button("清空").small().ghost().clicked() {
                self.chosen.clear()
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
            self.submit(ed, "chosen");
            if !self.queue.is_empty() || !self.confirm.is_empty() {
                self.chosen.clear();
                if self.section == Section::Batch {
                    self.section = Section::Queue
                }
            }
        }
        let bg = ui.theme().surface;
        for i in start..end {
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
                        let label = format!(
                            "P{:02}   {}",
                            i + 1,
                            page.title.chars().take(12).collect::<String>()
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
