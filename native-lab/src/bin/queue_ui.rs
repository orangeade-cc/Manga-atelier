use super::*;

pub(super) struct ResultRow {
    page: String,
    id: String,
    label: String,
    info: String,
    seconds: f32,
    pub(super) error: Option<String>,
    thumb: Option<cpui::Bitmap>,
}
fn detail(j: &Job) -> String {
    format!(
        "{}  ·  {} × {}",
        library::model_name(&j.spec.model),
        j.spec.width,
        j.spec.height
    )
}
impl Studio {
    pub(crate) fn generation_badge(&self, ui: &mut Ui<'_>, right: f32) {
        let Some(job) = &self.running else { return };
        let elapsed = self.started.elapsed().as_secs_f32();
        let samples = self
            .log
            .iter()
            .filter(|r| r.error.is_none() && r.seconds > 0.2)
            .take(8)
            .map(|r| r.seconds)
            .collect::<Vec<_>>();
        let mean = if samples.is_empty() {
            7.
        } else {
            samples.iter().sum::<f32>() / samples.len() as f32
        };
        let remain = (mean - elapsed).max(0.) + mean * self.queue.len() as f32;
        let bg = ui.theme().surface;
        ui.overlay(cpui::Place::At(right - 252., 105.))
            .w(240)
            .rounded_md()
            .bordered()
            .bg(bg)
            .p(10)
            .gap(5)
            .children(|ui| {
                ui.row().w_fill().items_center().children(|ui| {
                    ui.text(job.label.chars().take(15).collect::<String>())
                        .w_fill()
                        .font_semibold();
                    ui.text(format!("{elapsed:.0}s")).muted();
                });
                ui.progress(Some((elapsed / mean).min(0.96) as f64))
                    .w_fill();
                ui.text(if remain > 0. {
                    format!(
                        "生成中 · 待处理 {} · 预计还需 {:.0} 秒",
                        self.queue.len(),
                        remain.ceil()
                    )
                } else {
                    "生成中 · 等待返回".into()
                })
                .text_size(12)
                .muted();
            });
        ui.request_repaint_after(Duration::from_millis(250));
    }
    pub(super) fn record(
        &mut self,
        j: &Job,
        result: Result<String, String>,
        image: Option<atelier_native_lab::RgbaImage>,
    ) {
        let error = result.err();
        self.message = format!("{} · {}", j.label, error.as_deref().unwrap_or("已完成"));
        self.log.push_front(ResultRow {
            page: j.page.clone(),
            id: j.id.clone(),
            label: j.label.clone(),
            info: detail(j),
            seconds: self.started.elapsed().as_secs_f32(),
            error,
            thumb: image.and_then(|v| cpui::Bitmap::from_rgba(v.width(), v.height(), v.into_raw())),
        });
        self.log.truncate(80);
    }
    pub fn page_states(&self, ed: &mut Editor) {
        let states = &mut ed.view.job_states;
        states.clear();
        let mut seen = std::collections::HashSet::new();
        for r in &self.log {
            if !seen.insert((&r.page, &r.id)) {
                continue;
            }
            if r.error.is_some() {
                states.insert(r.page.clone(), ("失败", 0xd04a34));
            } else {
                states.entry(r.page.clone()).or_insert(("已出图", 0x16805b));
            }
        }
        for j in &self.queue {
            states.insert(j.page.clone(), ("排队中", 0x637698));
        }
        for (id, _) in &self.paused {
            states.insert(id.clone(), ("待同步", 0xc17112));
        }
        for j in &self.confirm {
            states.insert(j.page.clone(), ("待确认", 0xc17112));
        }
        if let Some(j) = &self.running {
            states.insert(j.page.clone(), ("生成中", 0x1475df));
        }
    }
    pub fn queue_view(&mut self, ed: &mut Editor, ui: &mut Ui<'_>) {
        let surface = ui.theme().surface;
        let accent = ui.theme().accent;
        let failed = self.log.iter().filter(|v| v.error.is_some()).count();
        let done = self.log.len() - failed;
        ui.row().w_fill().items_center().children(|ui| {
            ui.heading("生成队列");
            ui.text("").w_fill();
            if !self.queue.is_empty() && ui.button("停止后续任务").small().outline().clicked()
            {
                self.queue.clear();
                self.paused.clear();
            }
        });
        if let Some(j) = &self.running {
            ui.column()
                .w_fill()
                .p(12)
                .rounded_md()
                .bg(surface)
                .gap(8)
                .children(|ui| {
                    ui.row().w_fill().items_center().children(|ui| {
                        ui.text(&j.label).font_semibold().w_fill();
                        ui.text(format!(
                            "生成中  {:.1}s",
                            self.started.elapsed().as_secs_f32()
                        ))
                        .text_color(accent);
                    });
                    ui.text(detail(j)).muted();
                    ui.progress(None).w_fill();
                });
        }
        self.approvals(ed, ui);
        ui.segmented(&mut self.queue_filter)
            .small()
            .w_fill()
            .children(|g| {
                g.item(0, "全部");
                g.item(1, format!("排队 {}", self.queue.len()));
                g.item(2, format!("完成 {done}"));
                g.item(3, format!("失败 {failed}"));
            });
        let mut go = None;
        let mut cancel = None;
        if self.queue_filter <= 1 {
            for (i, j) in self.queue.iter().enumerate() {
                ui.row()
                    .p(8)
                    .bg(surface)
                    .w_fill()
                    .gap(6)
                    .rounded_md()
                    .items_center()
                    .children(|ui| {
                        ui.text(format!("{:02}", i + 1)).muted();
                        ui.column().w_fill().gap(3).children(|ui| {
                            ui.text(&j.label).font_semibold();
                            ui.text(detail(j)).muted().text_size(12);
                        });
                        if self.paused.contains(&(j.page.clone(), j.id.clone())) {
                            ui.text("改词").muted();
                        }
                        if mini(ui, "定位画格", Icon::Locate, false) {
                            go = Some((j.page.clone(), j.id.clone()));
                        }
                        if mini(ui, "取消这张", Icon::Trash, false) {
                            cancel = Some(i);
                        }
                    });
            }
        }
        if let Some(index) = cancel
            && let Some(j) = self.queue.remove(index)
            && !self.queue.iter().any(|v| v.id == j.id && v.page == j.page)
        {
            self.paused.remove(&(j.page, j.id));
        }
        for r in self.log.iter().filter(|r| {
            self.queue_filter == 0 || self.queue_filter == if r.error.is_none() { 2 } else { 3 }
        }) {
            ui.column()
                .w_fill()
                .p(10)
                .gap(6)
                .rounded_md()
                .bg(surface)
                .children(|ui| {
                    ui.row().w_fill().gap(8).items_center().children(|ui| {
                        if let Some(img) = &r.thumb
                            && ui.image(img).size(52, 52).response().clicked()
                        {
                            go = Some((r.page.clone(), r.id.clone()))
                        }
                        ui.column().w_fill().gap(3).children(|ui| {
                            ui.text(&r.label).font_semibold();
                            ui.text(&r.info).muted().text_size(12);
                            let (label, color) = if r.error.is_some() {
                                ("失败", ui.theme().danger)
                            } else {
                                ("已完成", ui.theme().success)
                            };
                            ui.text(format!("{label}   {:.1} s", r.seconds))
                                .text_size(12)
                                .text_color(color);
                        });
                        if mini(ui, "定位画格", Icon::Locate, false) {
                            go = Some((r.page.clone(), r.id.clone()))
                        }
                    });
                    if let Some(msg) = &r.error {
                        ui.text(msg).muted();
                    }
                });
        }
        let empty = match self.queue_filter {
            1 if self.queue.is_empty() => Some("没有等待中的任务"),
            2 if done == 0 => Some("暂无已完成任务"),
            3 if failed == 0 => Some("没有失败任务"),
            0 if self.log.is_empty() && self.waiting() == 0 => Some("暂无生成任务"),
            _ => None,
        };
        if let Some(label) = empty {
            ui.column()
                .w_fill()
                .items_center()
                .p(16)
                .gap(9)
                .children(|ui| {
                    ui.text(label).muted();
                    if self.queue_filter != 0 && ui.button("全部任务").small().outline().clicked()
                    {
                        self.queue_filter = 0;
                    }
                });
        }
        if let Some((page, id)) = go {
            if let Some((i, p)) = ed
                .source
                .book
                .pages
                .iter()
                .enumerate()
                .find(|(_, p)| p.id == page)
            {
                let k = p.panels.iter().position(|f| f.id == id);
                ed.navigate(Action::Goto(i));
                if let Some(k) = k {
                    ed.navigate(Action::Panel(k))
                }
                self.section = Section::Main
            } else {
                self.message = "对应页面已移除".into();
                self.section = Section::Main
            }
        }
    }
}
