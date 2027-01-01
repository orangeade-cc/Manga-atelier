use super::*;
use cpui::Theme;

pub(super) fn palette(dark: bool) -> Theme {
    let base = if dark { Theme::dark() } else { Theme::light() };
    let pair = |light, night| Color::hex(if dark { night } else { light });
    Theme {
        background: pair(0xf6f8fc, 0x20252f),
        surface: pair(0xffffff, 0x282f3a),
        foreground: pair(0x1c2a41, 0xebeff8),
        muted_foreground: pair(0x5e7089, 0xa5b4cb),
        muted: pair(0xe9eef6, 0x161c26),
        border: pair(0xdde4ef, 0x353e4c),
        border_strong: pair(0xcbd5e3, 0x48566b),
        secondary: pair(0xe9eff7, 0x353f50),
        secondary_foreground: pair(0x354b67, 0xe0eafb),
        font_size: 14.,
        font_size_sm: 13.,
        font_size_heading: 16.,
        accent_foreground: Color::hex(0xffffff),
        radius_sm: 6.,
        radius: 8.,
        control_height_sm: 27.,
        control_height: 33.,
        ..base.with_accent(pair(0x056ed5, 0x1267be))
    }
}
pub(super) fn theme(ui: &mut Ui<'_>, dark: bool) {
    let t = palette(dark);
    if ui.theme() != t {
        ui.set_theme(t)
    }
}

fn tool(ui: &mut Ui<'_>, label: &str, icon: Icon) -> bool {
    ui.button(label)
        .ghost()
        .small()
        .icon(icon)
        .icon_size(16)
        .icon_gap(5)
        .clicked()
}
impl Window {
    pub(super) fn badge(&self, f: &mut Frame<'_>, r: Rect) {
        if let Some((left, max)) = self.studio.allowance().filter(|v| v.1 > 0.) {
            let ratio = (left / max).clamp(0., 1.) as f32;
            let col = Color::hex(if ratio < 0.1 {
                0xe45046
            } else if ratio < 0.3 {
                0xe39513
            } else {
                0x0b9979
            });
            for n in 0..128 {
                let a = n as f32 * std::f32::consts::TAU / 128.;
                f.rounded(
                    Rect::new(
                        r.x + 15.5 + 15. * a.sin(),
                        r.y + 15.5 - 15. * a.cos(),
                        3.,
                        3.,
                    ),
                    1.5,
                    if (n as f32) < 128. * ratio {
                        col
                    } else {
                        Color::hex(0xbac6d7)
                    },
                );
            }
            let s = format!("{:.0}", ratio * 100.);
            f.text(
                Font::ui(12.),
                (r.x + 17. - 3.5 * s.len() as f32, r.y + 21.),
                &s,
                col,
                r,
            );
        } else {
            f.rounded(
                Rect::new(r.x + 1., r.y + 1., 32., 32.),
                9.,
                Color::hex(0x097ce9),
            );
            for (x, y, w, h) in [(7., 7., 9., 20.), (18., 7., 9., 8.), (18., 17., 9., 10.)] {
                f.rounded(Rect::new(r.x + x, r.y + y, w, h), 1.6, Color::hex(0xffffff))
            }
        }
    }
    pub(super) fn header(&mut self, ui: &mut Ui<'_>) {
        let bg = ui.theme().muted;
        ui.row()
            .w_fill()
            .h(52)
            .items_center()
            .px(12)
            .gap(6)
            .bg(bg)
            .children(|ui| {
                let busy = self.tools.busy() || self.studio.busy();
                let q = ui.custom_area(73, 34, 34).opaque().response();
                ui.tooltip(
                    &q,
                    self.studio
                        .allowance()
                        .map(|(n, m)| format!("可用额度  {n:.1} / {m:.1}"))
                        .unwrap_or_else(|| "生图渠道".into()),
                );
                if q.clicked() {
                    self.studio.options = 0;
                    ui.open_dialog("preferences")
                }
                if ui.button("书架").small().ghost().disabled(busy).clicked() {
                    self.bookcase = true
                }
                ui.text(
                    self.ed
                        .source
                        .book
                        .title
                        .chars()
                        .take(16)
                        .collect::<String>(),
                )
                .font_semibold()
                .text_size(15);
                if tool(ui, "版本", Icon::History) {
                    self.studio.section = Section::Versions
                }
                ui.text("").w_fill();
                let mut flow = match self.tools.mode {
                    Mode::Mask => 1,
                    Mode::Export => 2,
                    _ => 0,
                };
                if ui.segmented(&mut flow).children(|g| {
                    g.item(0, "漫画编辑").icon(Icon::PenTool);
                    g.item(1, "打码").icon(Icon::Eraser);
                    g.item(2, "导出 PNG").icon(Icon::Download);
                }) {
                    self.studio.section = Section::Main;
                    self.tools.switch(
                        &mut self.ed,
                        match flow {
                            1 => Mode::Mask,
                            2 => Mode::Export,
                            _ => Mode::Frames,
                        },
                    );
                }
                ui.text("").w_fill();
                if tool(ui, "素材", Icon::Image) {
                    self.gallery.project();
                    ui.request_repaint()
                }
                if mini(ui, "工作台设置", Icon::Gear, false) {
                    self.studio.options = 1;
                    ui.open_dialog("preferences")
                }
                let dirty = self.ed.dirty();
                if ui
                    .button(if dirty { "保存" } else { "已保存" })
                    .icon(if dirty { Icon::Save } else { Icon::Check })
                    .small()
                    .ghost()
                    .disabled(!dirty)
                    .clicked()
                {
                    self.ed.save();
                }
            });
    }
    pub(super) fn toolbar(&mut self, ui: &mut Ui<'_>, width: f32) {
        let bg = ui.theme().surface;
        ui.row()
            .w_fill()
            .h(42)
            .px(10)
            .gap(3)
            .items_center()
            .bg(bg)
            .children(|ui| {
                let ed = &mut self.ed;
                let i = ed.view.index;
                let n = ed.source.book.pages.len();
                if ed.view.overview {
                    let first = ed.view.grid_start;
                    let last = (first + ed.view.capacity()).min(n);
                    if mini(ui, "上一组", Icon::ChevronLeft, first == 0) {
                        ed.navigate(Action::Move(-1))
                    }
                    ui.text(format!("{} – {last}  /  {n}", first + 1))
                        .font_semibold();
                    if mini(ui, "下一组", Icon::ChevronRight, last == n) {
                        ed.navigate(Action::Move(1))
                    }
                    ui.text("").w_fill();
                    for (step, icon, label) in [
                        (1, Icon::Minus, "缩小缩略图"),
                        (-1, Icon::Plus, "放大缩略图"),
                    ] {
                        let c = ed.view.columns.saturating_add_signed(step).clamp(2, 6);
                        if mini(ui, label, icon, c == ed.view.columns) {
                            ed.view.columns = c;
                            ed.view.grid_start = first / ed.view.capacity() * ed.view.capacity();
                            self.studio.prefs.columns = Some(c);
                            self.studio.save_settings();
                        }
                    }
                    if tool(ui, "返回编辑", Icon::ChevronLeft) {
                        if self.picking {
                            self.studio.section = Section::Main
                        } else {
                            ed.navigate(Action::Grid)
                        }
                    }
                    return;
                }
                if mini(ui, "上一页", Icon::ChevronLeft, i == 0) {
                    ed.navigate(Action::Move(-1))
                }
                ui.text(format!("{:02}  /  {n}", i + 1)).font_semibold();
                if mini(ui, "下一页", Icon::ChevronRight, i + 1 == n) {
                    ed.navigate(Action::Move(1))
                }
                if width > 760. {
                    ui.text(
                        ed.page()
                            .title
                            .chars()
                            .take(((width - 630.) / 16.) as usize)
                            .collect::<String>(),
                    )
                    .font_semibold();
                }
                ui.text("").w_fill();
                for (redo, icon, label) in [
                    (false, Icon::Undo, "撤销  Ctrl+Z"),
                    (true, Icon::Redo, "重做  Ctrl+Y"),
                ] {
                    if mini(ui, label, icon, false) {
                        ed.undo(redo);
                        self.field_epoch += 1
                    }
                }
                if tool(ui, "图层", Icon::Layers) {
                    self.dock.open = !self.dock.open
                }
                if mini(ui, "缩小", Icon::Minus, false) {
                    ed.navigate(Action::Zoom(0.85))
                }
                if ui
                    .button(format!("{:.0}%", ed.view.zoom * 100.))
                    .ghost()
                    .small()
                    .clicked()
                {
                    ed.navigate(Action::Fit)
                }
                if mini(ui, "放大", Icon::Plus, false) {
                    ed.navigate(Action::Zoom(1. / 0.85))
                }
                if tool(
                    ui,
                    if ed.view.overview { "单页" } else { "总览" },
                    Icon::Files,
                ) {
                    ed.navigate(Action::Grid)
                }
                if ui
                    .button("阅读")
                    .icon(Icon::Eye)
                    .ghost()
                    .small()
                    .disabled(self.tools.busy() || self.studio.busy())
                    .clicked()
                {
                    self.reading = true
                }
            });
    }
    pub(super) fn switcher(&mut self, ui: &mut Ui<'_>, side: f32) {
        let bg = ui.theme().surface;
        ui.row()
            .w_fill()
            .h(42)
            .items_center()
            .bg(bg)
            .children(|ui| {
                if self.studio.section != Section::Main && self.studio.section != Section::Styles {
                    if tool(ui, "返回编辑", Icon::ChevronLeft) {
                        self.studio.section = Section::Main
                    }
                } else if matches!(self.tools.mode, Mode::Mask | Mode::Export) {
                    ui.heading(if self.tools.mode == Mode::Mask {
                        "  打码检查"
                    } else {
                        "  导出 PNG"
                    });
                } else {
                    let mut tab = if self.studio.section == Section::Styles {
                        0
                    } else if self.tools.mode == Mode::Frames {
                        1
                    } else {
                        2
                    };
                    let old = tab;
                    ui.tabs(&mut tab, &[(0, "画风设定"), (1, "分镜生图"), (2, "编辑")])
                        .line()
                        .icons(&[Icon::Palette, Icon::Film, Icon::PenTool])
                        .tab_min_w((side - 10.) / 3.);
                    if tab != old {
                        if tab == 0 {
                            self.studio.section = Section::Styles
                        } else {
                            self.studio.section = Section::Main;
                            self.tools.switch(
                                &mut self.ed,
                                if tab == 1 { Mode::Frames } else { Mode::Edit },
                            )
                        }
                    }
                }
            });
        if self.studio.section == Section::Main
            && matches!(self.tools.mode, Mode::Edit | Mode::Draw)
            && !self.ed.view.overview
        {
            ui.row()
                .w_fill()
                .px(14)
                .h(40)
                .items_center()
                .children(|ui| {
                    let mut draw = self.tools.mode == Mode::Draw;
                    if ui.segmented(&mut draw).w_fill().children(|g| {
                        g.item(false, "气泡与文字").icon(Icon::Callout);
                        g.item(true, "手绘").icon(Icon::Brush);
                    }) {
                        self.tools
                            .switch(&mut self.ed, if draw { Mode::Draw } else { Mode::Edit })
                    }
                });
        }
    }
}
