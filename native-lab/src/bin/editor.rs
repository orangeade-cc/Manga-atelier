#![windows_subsystem = "windows"]
mod appearance;
mod commands;
mod context;
mod controls;
mod dock;
mod float_bar;
mod fonts;
mod gallery;
mod library;
mod overview;
mod reader_view;
mod shelf;
mod spec;
mod studio;
mod tags;
mod typeset;
mod workbench;
use atelier_native_lab::{editor::Editor, letters::default_style, scene::*, stream::Stream};
use controls::{Mode, Tools};
use cpui::IconName as Icon;
use cpui::{App, Color, Font, Frame, Key, Options, Rect, Shortcut, Sizing, Ui};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
use studio::{Section, Studio};
const WIDTH: f32 = 304.;
fn has_tail(s: &manga_core::Shape) -> bool {
    use manga_core::Shape::*;
    matches!(
        s,
        Soft | Oval | Rounded | Shout | Harsh | Thought | EllipseMind | Polygon
    )
}
fn shape_label(s: &manga_core::Shape) -> &'static str {
    use manga_core::Shape::*;
    match s {
        Box | Caption => "旁白方框",
        Soft => "蓬松对白",
        Oval => "标准椭圆",
        Rounded => "圆角方框",
        Shout => "爆裂吼叫",
        Harsh => "尖刺震惊",
        Thought => "思考云朵",
        EllipseMind => "椭圆独白",
        Polygon => "锐角多边",
        Concentration => "意识放射",
        Strokes => "手绘单线",
        DoubleStrokes => "心理双线",
        Text => "文字",
    }
}
fn mini(ui: &mut Ui<'_>, name: &str, icon: Icon, disabled: bool) -> bool {
    let response = ui
        .button(name)
        .small()
        .icon(icon)
        .icon_only()
        .icon_size(16)
        .ghost()
        .disabled(disabled)
        .response();
    ui.tooltip(&response, name);
    response.clicked()
}
struct Window {
    ed: Editor,
    cache: Stream,
    tools: Tools,
    bookcase: bool,
    reading: bool,
    gallery: gallery::Gallery,
    fonts: fonts::Fonts,
    studio: Studio,
    shapes: Vec<(manga_core::Shape, cpui::Bitmap)>,
    copied: Option<(Vec<manga_core::Bubble>, Option<manga_core::Panel>)>,
    focused: bool,
    input: bool,
    discard: bool,
    field_epoch: u64,
    action_index: usize,
    draft: typeset::Draft,
    inline: Option<(String, String)>,
    context_target: Option<Action>,
    advanced_text: bool,
    views: std::collections::HashMap<String, (f32, (f32, f32))>,
    overview: overview::Overview,
    dock: dock::Dock,
    picking: bool,
}
fn draw_outline(f: &mut Frame<'_>, points: &[(f32, f32); 9], blue: Color) {
    for k in 0..4 {
        let (x, y) = points[k];
        let (u, v) = points[(k + 1) % 4];
        let steps = (u - x).hypot(v - y).ceil().clamp(1., 4096.) as usize;
        for i in 0..steps {
            let t = i as f32 / steps as f32;
            f.rect(Rect::new(x + (u - x) * t, y + (v - y) * t, 1.3, 1.3), blue)
        }
    }
}
fn rect(b: Box2) -> Rect {
    Rect::new(b.0, b.1, b.2, b.3)
}
impl Window {
    fn new(path: &Path) -> Result<Self, String> {
        Ok(Self {
            ed: Editor::open(path)?,
            cache: Stream::new(path),
            tools: Tools::default(),
            bookcase: false,
            reading: false,
            gallery: Default::default(),
            fonts: Default::default(),
            studio: Studio::default(),
            shapes: atelier_native_lab::shapes::previews()
                .into_iter()
                .map(|(shape, img)| {
                    (
                        shape,
                        cpui::Bitmap::from_rgba(img.width(), img.height(), img.take()).unwrap(),
                    )
                })
                .collect(),
            copied: None,
            focused: false,
            input: false,
            discard: false,
            field_epoch: 0,
            action_index: 0,
            draft: Default::default(),
            inline: None,
            context_target: None,
            advanced_text: false,
            views: Default::default(),
            overview: Default::default(),
            dock: Default::default(),
            picking: false,
        })
    }
    fn inspector(&mut self, ui: &mut Ui<'_>, side: f32) {
        let narrow = side < 340.;
        let ed = &mut self.ed;
        if !ed.error.is_empty() {
            ui.text(&ed.error).text_color(Color::hex(0xb53f32));
            if ed.dirty()
                && ui
                    .button(if self.discard {
                        "确认放弃修改并退出"
                    } else {
                        "放弃修改…"
                    })
                    .danger()
                    .clicked()
            {
                if self.discard {
                    ui.quit()
                } else {
                    self.discard = true
                }
            }
        }

        self.studio.decide(ed, ui);
        if self.studio.section != Section::Main {
            self.input = false;

            match self.studio.section {
                Section::Fonts => self.fonts.ui(ed, &mut self.studio, ui, &mut self.input),
                Section::Settings => {}
                Section::Queue => self.studio.queue_view(ed, ui),
                Section::Batch => self.studio.batch(ed, ui),
                Section::Main => {}
                _ => self.studio.library(ui, ed, &mut self.input),
            }
            return;
        }
        if !ed.view.overview
            && self
                .tools
                .tabs(ui, ed, &mut self.input, self.field_epoch, &mut self.studio)
        {
            return;
        }
        if ed.view.overview {
            self.input = false;
            return;
        }
        ui.row().w_fill().items_center().children(|ui| {
            ui.text(if ed.selected.is_some() {
                "对象属性"
            } else {
                "编辑"
            })
            .font_semibold()
            .w_fill();
            if mini(ui, "图层", Icon::Layers, false) {
                self.dock.open = !self.dock.open;
            }
        });
        self.input = false;
        if ed.group.len() > 1 {
            let surface = ui.theme().surface;
            ui.column()
                .w_fill()
                .bg(surface)
                .rounded_lg()
                .p(10)
                .gap(8)
                .children(|ui| {
                    ui.row().w_fill().items_center().children(|ui| {
                        ui.text(format!("排列   ·   {} 个对象", ed.group.len()))
                            .font_semibold()
                            .w_fill();
                        if mini(ui, "创建副本", Icon::Files, false) {
                            ed.duplicate();
                            self.field_epoch += 1;
                        }
                        if mini(ui, "删除所选", Icon::Trash, false) {
                            ed.remove_bubble();
                        }
                        if mini(ui, "取消多选", Icon::Close, false) {
                            ed.group.clear();
                        }
                    });
                    for (axis, labels) in [
                        ["左对齐", "水平居中", "右对齐"],
                        ["顶对齐", "垂直居中", "底对齐"],
                    ]
                    .iter()
                    .enumerate()
                    {
                        ui.row().w_fill().gap(4).children(|ui| {
                            for (edge, label) in labels.iter().enumerate() {
                                if ui.button(label).small().w_fill().clicked() {
                                    ed.align_group(axis, edge as i32 - 1)
                                }
                            }
                        });
                    }
                    ui.row().w_fill().gap(4).children(|ui| {
                        for (axis, name) in ["水平分布", "垂直分布"].iter().enumerate() {
                            if ui
                                .button(name)
                                .small()
                                .w_fill()
                                .disabled(ed.group.len() < 3)
                                .clicked()
                            {
                                ed.distribute(axis)
                            }
                        }
                    });
                });
            if ed.group.len() > 1 {
                typeset::group_style(ui, ed, &mut self.input);
            }
            return;
        }
        if let Some(idx) = ed.selected {
            let b = ed.page().bubbles[idx].clone();
            let s = b.style.unwrap_or_else(default_style);
            if b.sticker.is_some() {
                let mut width = s.size;
                let mut angle = s.rotation;
                let mut opacity = b.opacity.unwrap_or(1.);
                ui.row().w_fill().items_center().children(|ui| {
                    ui.text("贴图宽度").font_semibold().w_fill();
                    self.input |= ui
                        .number_input(&mut width, 6..=16384)
                        .small()
                        .no_steppers()
                        .w(88)
                        .suffix(" px")
                        .response()
                        .focused();
                });
                ui.slider(
                    &mut width,
                    6..=ed.page().width.saturating_mul(2).clamp(7, 16384) as u16,
                )
                .w_fill();
                ui.row().w_fill().items_center().children(|ui| {
                    ui.text("旋转").w_fill();
                    if mini(ui, "重置旋转", Icon::Undo, false) {
                        angle = 0;
                    }
                    self.input |= ui
                        .number_input(&mut angle, -180..=180)
                        .small()
                        .no_steppers()
                        .w(88)
                        .suffix("°")
                        .response()
                        .focused();
                });
                ui.slider(&mut angle, -180..=180).w_fill();
                ui.row().w_fill().items_center().children(|ui| {
                    ui.text("不透明度").w_fill();
                    let mut percent = (opacity * 100.).round() as i32;
                    let r = ui
                        .number_input(&mut percent, 0..=100)
                        .small()
                        .no_steppers()
                        .w(88)
                        .suffix("%")
                        .response();
                    self.input |= r.focused();
                    if r.changed() {
                        opacity = percent as f64 / 100.;
                    }
                });
                ui.slider(&mut opacity, 0.0..=1.0).w_fill();
                if width != s.size || angle != s.rotation || opacity != b.opacity.unwrap_or(1.) {
                    ed.edit(false, |b| {
                        let st = b.style.get_or_insert_with(default_style);
                        st.size = width;
                        st.rotation = angle;
                        b.opacity = Some(opacity)
                    })
                }
                if ui.button("删除贴图").clicked() {
                    ed.remove_bubble()
                }
                return;
            }
            let mut step = None;
            let single = ed
                .page()
                .bubbles
                .iter()
                .filter(|v| v.sticker.is_none() && !v.hidden && !v.locked)
                .take(2)
                .count()
                < 2;
            ui.row().w_fill().items_center().gap(3).children(|ui| {
                ui.text(if s.shape == manga_core::Shape::Text {
                    "文字"
                } else {
                    "对白"
                })
                .font_semibold()
                .w_fill();
                if mini(ui, "上一句 · Ctrl + ↑", Icon::ChevronUp, single) {
                    step = Some(false)
                }
                if mini(ui, "下一句 · Ctrl + ↓", Icon::ChevronDown, single) {
                    step = Some(true)
                }
                if mini(ui, "创建副本", Icon::Files, false) {
                    ed.duplicate();
                    self.field_epoch += 1;
                }
            });
            if let Some(forward) = step {
                self.step_dialogue(forward);
                ui.request_repaint();
                return;
            }
            if self.inline.is_some() {
                self.draft.input(ui, ed, self.field_epoch);
                self.input = true;
            } else {
                let mut text = b.text.clone();
                let response = ui.key((ed.view.index, idx, self.field_epoch), |ui| {
                    ui.textarea(&mut text)
                        .h(90)
                        .placeholder("台词")
                        .w_fill()
                        .response()
                });
                self.input = response.focused();
                if text != b.text {
                    ed.edit(true, |t| t.text = text);
                }
            }
            let mut style = s.clone();
            let fill = ui.theme().surface;
            ui.column()
                .w_fill()
                .rounded_lg()
                .p(if narrow { 7 } else { 11 })
                .gap(9)
                .bg(fill)
                .children(|ui| {
                    ui.row().w_fill().items_center().gap(7).children(|ui| {
                        ui.text("字体").muted().w(if narrow { 28 } else { 38 });
                        let current = style.font.as_deref().unwrap_or("微软雅黑");
                        let trigger = ui
                            .button(current)
                            .icon(Icon::ChevronDown)
                            .small()
                            .w_fill()
                            .response();
                        ui.tooltip(&trigger, current);
                        ui.popover(&trigger).children(|ui| {
                            ui.column().w(222).gap(4).children(|ui| {
                                let mut fonts = self.studio.prefs.favorites.clone();
                                for name in ["微软雅黑", "宋体", "黑体", "楷体", "Arial"]
                                {
                                    if !fonts.iter().any(|n| n == name) {
                                        fonts.push(name.into());
                                    }
                                }
                                ui.scroll()
                                    .h((fonts.len() as f32 * 34.).min(270.))
                                    .w_fill()
                                    .children(|ui| {
                                        for name in fonts {
                                            ui.row().w_fill().items_center().gap(4).children(
                                                |ui| {
                                                    self.fonts.sample(ui, &name);
                                                    let b = ui.button(&name).small().w_fill();
                                                    if (if style
                                                        .font
                                                        .as_deref()
                                                        .unwrap_or("微软雅黑")
                                                        == name
                                                    {
                                                        b.primary()
                                                    } else {
                                                        b.ghost()
                                                    })
                                                    .clicked()
                                                    {
                                                        style.font = Some(name);
                                                        ui.close_popover()
                                                    }
                                                },
                                            );
                                        }
                                    });
                                if ui
                                    .button("管理字体…")
                                    .icon(Icon::Font)
                                    .w_fill()
                                    .small()
                                    .clicked()
                                {
                                    self.fonts.open();
                                    self.studio.section = Section::Fonts;
                                    ui.close_popover();
                                }
                            });
                        });
                        for (label, v) in [
                            ("B", &mut style.bold),
                            ("I", &mut style.italic),
                            ("U", &mut style.underline),
                        ] {
                            let b = ui.button(label).small().w(28);
                            if (if v.unwrap_or(false) {
                                b.primary()
                            } else {
                                b.ghost()
                            })
                            .clicked()
                            {
                                *v = Some(!v.unwrap_or(false));
                            }
                        }
                    });
                    ui.row().w_fill().items_center().gap(5).children(|ui| {
                        ui.text("字号").muted().w(if narrow { 28 } else { 38 });
                        if ui.button("A−").small().ghost().clicked() {
                            style.size = style.size.saturating_sub(1).max(6);
                        }
                        let mut size = style.size.min(120);
                        if ui.slider(&mut size, 6..=120).w_fill().changed() {
                            style.size = size;
                        }
                        if ui.button("A+").small().ghost().clicked() {
                            style.size = (style.size + 1).min(512);
                        }
                        self.input |= ui
                            .number_input(&mut style.size, 6..=512)
                            .small()
                            .no_steppers()
                            .suffix(" px")
                            .w(65)
                            .response()
                            .focused();
                    });
                    ui.row()
                        .w_fill()
                        .items_center()
                        .gap(if narrow { 3 } else { 6 })
                        .children(|ui| {
                            ui.text("排向").muted().w(if narrow { 28 } else { 38 });
                            ui.segmented(&mut style.horizontal).w_fill().children(|g| {
                                g.item(false, "竖排");
                                g.item(true, "横排");
                            });
                            let mut wrap = style.wrap.unwrap_or(9);
                            if mini(ui, "减少每行字数", Icon::Minus, wrap <= 1) {
                                wrap -= 1;
                            }
                            self.input |= ui
                                .number_input(&mut wrap, 1..=200)
                                .small()
                                .no_steppers()
                                .w(57)
                                .suffix(" 字")
                                .response()
                                .focused();
                            if mini(ui, "增加每行字数", Icon::Plus, wrap >= 200) {
                                wrap += 1;
                            }
                            if wrap != s.wrap.unwrap_or(9) {
                                style.wrap = Some(wrap);
                            }
                        });
                    ui.row()
                        .w_fill()
                        .items_center()
                        .gap(if narrow { 3 } else { 8 })
                        .children(|ui| {
                            typeset::swatch(ui, "字色", &mut style.color);
                            if style.shape != manga_core::Shape::Text {
                                typeset::swatch(ui, "填充", &mut style.fill);
                            }
                        });
                });
            ui.row().w_fill().items_center().children(|ui| {
                ui.text("气泡形状").font_semibold().w_fill();
                if has_tail(&style.shape) || style.tail && style.shape != manga_core::Shape::Text {
                    ui.switch(&mut style.tail, "尾巴").label_left();
                }
                let b = ui.button("纯文字").icon(Icon::Type).small();
                if (if style.shape == manga_core::Shape::Text {
                    b.primary()
                } else {
                    b.ghost()
                })
                .clicked()
                {
                    style.shape = manga_core::Shape::Text;
                }
            });
            for row in self.shapes.chunks(4) {
                ui.row().w_fill().gap(5).children(|ui| {
                    for (shape, img) in row {
                        let border = if shape == &style.shape {
                            Color::hex(0x1475ef)
                        } else {
                            ui.theme().border
                        };
                        let (_, hit) = ui
                            .column()
                            .w_fill()
                            .h(62)
                            .p(2)
                            .rounded_md()
                            .bg(border)
                            .children_with_response(|ui| {
                                ui.column()
                                    .fill()
                                    .p(0)
                                    .bg(Color::hex(0xffffff))
                                    .rounded_sm()
                                    .items_center()
                                    .justify_center()
                                    .children(|ui| {
                                        ui.image(img).size(43, 29);
                                        ui.text(shape_label(shape))
                                            .text_size(11)
                                            .text_color(Color::hex(0x344358));
                                    });
                            });
                        ui.tooltip(&hit, shape_label(shape));
                        if hit.clicked() {
                            style.shape = shape.clone();
                            style.tail = has_tail(shape);
                        }
                    }
                });
            }
            if ui
                .button("描边与旋转")
                .icon(if self.advanced_text {
                    Icon::ChevronDown
                } else {
                    Icon::ChevronRight
                })
                .ghost()
                .small()
                .clicked()
            {
                self.advanced_text = !self.advanced_text;
            }
            if self.advanced_text {
                ui.row().w_fill().items_center().gap(5).children(|ui| {
                    let mut edge = style.outline.unwrap_or(0);
                    let mut color = style.stroke.clone().unwrap_or("#101820".into());
                    typeset::swatch(ui, "描边", &mut color);
                    if color != s.stroke.as_deref().unwrap_or("#101820") {
                        style.stroke = Some(color);
                    }
                    if ui.slider(&mut edge, 0..=10).w_fill().changed() {
                        style.outline = Some(edge);
                    }
                    ui.text(format!("{edge} px"));
                });
                ui.row().w_fill().items_center().gap(8).children(|ui| {
                    ui.text("旋转");
                    ui.slider(&mut style.rotation, -180..=180).w_fill();
                    self.input |= ui
                        .number_input(&mut style.rotation, -180..=180)
                        .small()
                        .no_steppers()
                        .w(65)
                        .suffix("°")
                        .response()
                        .focused();
                    if mini(ui, "重置旋转", Icon::Undo, false) {
                        style.rotation = 0;
                    }
                });
            }
            if style != s {
                ed.edit(false, |b| b.style = Some(style.clone()));
            }
            ui.row().w_fill().items_center().children(|ui| {
                if ui
                    .button("设为默认样式")
                    .icon(Icon::Save)
                    .small()
                    .ghost()
                    .disabled(style.shape == manga_core::Shape::Text)
                    .clicked()
                {
                    self.studio.prefs.default_style = Some(style);
                    self.studio.save_settings();
                }
                ui.text("").w_fill();
                if mini(ui, "删除对象", Icon::Trash, false) {
                    ed.remove_bubble();
                }
            });
        } else {
            ui.text("添加气泡").font_semibold();
            for row in self.shapes.chunks(4) {
                ui.row().w_fill().gap(6).children(|ui| {
                    for (shape, img) in row {
                        let (_, hit) = ui
                            .column()
                            .w_fill()
                            .h(61)
                            .p(4)
                            .bg(Color::hex(0xffffff))
                            .rounded_md()
                            .bordered()
                            .items_center()
                            .justify_center()
                            .children_with_response(|ui| {
                                ui.image(img).size(44, 30);
                                ui.text(shape_label(shape))
                                    .text_size(11)
                                    .text_color(Color::hex(0x344358));
                            });
                        if hit.clicked() {
                            let mut style =
                                self.studio.prefs.default_style.clone().unwrap_or_else(|| {
                                    manga_core::Lettering {
                                        horizontal: true,
                                        ..default_style()
                                    }
                                });
                            style.shape = shape.clone();
                            style.tail &= has_tail(shape);
                            ed.add();
                            ed.edit(false, |b| b.style = Some(style));
                            self.field_epoch += 1;
                        }
                    }
                });
            }
        }
    }
}
impl App for Window {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let (w, h) = ui.window_size();
        if self.ed.selected.is_none() || self.tools.mode != Mode::Edit {
            self.ed.group.clear();
        }
        self.ed.autosave_minutes = self.studio.prefs.autosave.unwrap_or(5);
        let dark = appearance::theme(ui, &self.studio.prefs);
        self.ed.view.prefetch = self.studio.prefs.prefetch.unwrap_or(3).min(3);
        self.ed.view.dark = dark;
        let settings_open = self.overview.open
            || ui.is_dialog_open("preferences")
            || ui.is_dialog_open("palette")
            || ui.is_dialog_open("take-info")
            || ui.is_dialog_open("takes")
            || ui.is_dialog_open("versions")
            || ui.is_dialog_open("page-info");
        let side = self
            .studio
            .prefs
            .sidebar
            .unwrap_or(if w >= 1300. {
                398.
            } else if w >= 1150. {
                352.
            } else {
                WIDTH
            })
            .clamp(304., (w - 620.).clamp(304., 520.));
        self.ed.view.rows = self.studio.prefs.rows.unwrap_or(5).clamp(3, 9);
        self.ed.view.rail = self
            .studio
            .prefs
            .rail
            .unwrap_or_else(|| {
                if w >= 1150. {
                    (w * 0.14).round().clamp(180., 235.)
                } else {
                    158.
                }
            })
            .clamp(108., (w - side - 400.).clamp(158., 300.));
        self.ed.view.columns = self.studio.prefs.columns.unwrap_or(4).clamp(2, 6);
        let focused = ui.window_focused();
        let activate = focused && !self.focused;
        self.focused = focused;
        self.tools.tick(ui);
        self.studio.poll(&mut self.ed, &mut self.cache, ui);
        if self.gallery.open {
            if self.gallery.ui(ui, Some(&mut self.ed)) {
                self.tools.mode = Mode::Edit;
                self.studio.section = Section::Main
            }
            if self.ed.due() {
                self.ed.save();
            }
            self.ed.publish(activate);
            if !self.gallery.open {
                ui.request_repaint()
            }
            return;
        }
        if let Some(path) = self.tools.open.take()
            && self.ed.save()
        {
            match Window::new(&path) {
                Ok(new) => *self = new,
                Err(e) => self.ed.error = e,
            }
        }
        let previous_page = self.ed.page().id.clone();
        let previous_pose = (self.ed.view.zoom, self.ed.view.pan);
        if !settings_open
            && let Some(path) = ui
                .dropped_files()
                .first()
                .or_else(|| ui.file_dialog_result("replace").and_then(|v| v.first()))
        {
            self.tools.mode = Mode::Frames;
            self.ed.mask_mode = false;
            self.ed.selected = None;
            if let Err(e) = if ui.dropped_files().is_empty() {
                self.ed.import(path)
            } else {
                self.ed.import_many(ui.dropped_files())
            } {
                self.ed.error = e
            }
        }
        if !settings_open
            && !self.ed.view.overview
            && ui.input().command
            && ui.input().scroll != 0.
            && let Some((x, y)) = ui.pointer()
            && let Some((paper, clip)) = self.ed.view.paper()
            && clip.has(x, y)
        {
            let before = self.ed.view.zoom;
            self.ed.navigate(Action::Zoom(if ui.input().scroll < 0. {
                1.12
            } else {
                1. / 1.12
            }));
            let delta = self.ed.view.zoom / before - 1.;
            self.ed.view.pan.0 -= (x - paper.0 - paper.2 / 2.) * delta;
            self.ed.view.pan.1 -= (y - paper.1 - paper.3 / 2.) * delta;
        }

        if self.overview.open && ui.key_pressed(Key::Escape) {
            self.overview.open = false;
            self.overview.dragging = None;
            self.overview.movement = None;
            ui.clear_focus();
        }
        let save = ui.shortcut_pressed(Shortcut::command('s'));
        let editing = self.inline.is_some();
        self.type_events(ui);
        if !settings_open
            && !editing
            && self.dock.jump.is_none()
            && !self.studio.hints.iter().any(tags::Hints::suggesting)
            && ui.key_pressed(Key::Escape)
        {
            self.studio.section = Section::Main;
            self.ed.selected = None;
            self.input = false;
            ui.clear_focus()
        }
        if !settings_open && ui.shortcut_pressed(Shortcut::command('p').shift()) {
            self.action_index = 0;
            ui.open_dialog("palette");
            self.studio.search.clear();
            ui.clear_focus()
        }
        if ui.shortcut_pressed(Shortcut::command(',')) {
            self.studio.options = 1;
            self.studio.section = Section::Settings
        }
        if !settings_open
            && !self.input
            && self.tools.mode == Mode::Mask
            && self.dock.jump.is_none()
            && !editing
            && !self.ed.view.overview
            && self.studio.section == Section::Main
            && ((ui.input().command && ui.key_pressed(Key::Enter)) || ui.take_key(Key::Down))
        {
            self.ed.review(manga_core::ReviewState::Passed);
            ui.request_repaint()
        }

        if self.studio.section == Section::Batch && !settings_open && !self.studio.batch_typing {
            if ui.key_pressed(Key::PageDown)
                || ui.key_pressed(Key::Right)
                || ui.key_pressed(Key::Down)
            {
                self.ed.navigate(Action::Move(1));
            }
            if ui.key_pressed(Key::PageUp) || ui.key_pressed(Key::Left) || ui.key_pressed(Key::Up) {
                self.ed.navigate(Action::Move(-1));
            }
        } else if !settings_open
            && self.studio.section != Section::Batch
            && !self.input
            && self.dock.jump.is_none()
            && !editing
        {
            self.bound_action(ui);
            if ui.shortcut_pressed(Shortcut::command('c').shift()) {
                self.copy_picture(ui);
            } else if ui.key_pressed(Key::Copy) || ui.key_pressed(Key::Cut) {
                let b = self.ed.selected_objects();
                let f = if self.tools.mode == Mode::Frames && !self.ed.page().whole {
                    self.ed.panel().cloned()
                } else {
                    None
                };
                if !b.is_empty() || f.is_some() {
                    self.copied = Some((b, f));
                    if ui.key_pressed(Key::Cut) {
                        if self.ed.selected.is_some() {
                            self.ed.remove_bubble()
                        } else {
                            self.ed.delete_frame()
                        }
                    }
                }
            }
            if ui.shortcut_pressed(Shortcut::command('v').shift())
                && let Some(image) = ui.clipboard_image()
            {
                if let Err(e) = self.ed.import_bytes(image.png()) {
                    self.ed.error = e
                }
            } else if ui.shortcut_pressed(Shortcut::command('v'))
                && self.copied.is_none()
                && let Some(image) = ui.clipboard_image()
            {
                self.ed.mask_mode = false;
                self.tools.mode = Mode::Edit;
                if let Err(e) = self.ed.sticker_bytes(image.png(), image.size()) {
                    self.ed.error = e
                }
            } else if ui.shortcut_pressed(Shortcut::command('v'))
                && let Some((bubble, panel)) = self.copied.clone()
            {
                if !bubble.is_empty() {
                    self.tools.switch(&mut self.ed, Mode::Edit);
                    self.ed.paste_objects(bubble, false);
                    self.field_epoch += 1;
                } else if let Some(mut f) = panel
                    && !self.ed.page().whole
                {
                    self.tools.mode = Mode::Frames;
                    self.ed.mask_mode = false;
                    self.ed.selected = None;
                    self.ed.add_frame(false);
                    self.ed.frame_edit(|new| {
                        f.id = new.id.clone();
                        f.candidates.clear();
                        *new = f
                    });
                }
            }
            if ui.shortcut_pressed(Shortcut::command('d')) {
                if self.tools.mode == Mode::Frames {
                    self.ed.add_frame(true)
                } else {
                    self.ed.duplicate()
                }
                self.field_epoch += 1
            }
            if ui.key_pressed(Key::Delete) {
                if self.tools.mode == Mode::Frames {
                    self.ed.delete_frame()
                } else {
                    self.ed.remove_bubble()
                }
            }
            let n = self.ed.source.book.pages.len();
            for (k, act) in [
                (Key::Left, Action::Move(-1)),
                (Key::Right, Action::Move(1)),
                (Key::PageUp, Action::Move(-1)),
                (Key::PageDown, Action::Move(1)),
                (Key::Home, Action::Goto(0)),
                (Key::End, Action::Goto(n - 1)),
                (Key::Up, Action::Move(-1)),
                (Key::Down, Action::Move(1)),
                (Key::Enter, Action::Grid),
            ] {
                if ui.key_pressed(k) && !(k == Key::Enter && ui.input().command) {
                    if matches!(k, Key::Left | Key::Right | Key::Up | Key::Down)
                        && self.ed.selected.is_some()
                    {
                        let d = if ui.input().shift { 10. } else { 1. };
                        let p = self.ed.page();
                        let (dx, dy) = (d / p.width as f64, d / p.height as f64);
                        self.ed.nudge(match k {
                            Key::Left => [-dx, 0.],
                            Key::Right => [dx, 0.],
                            Key::Up => [0., -dy],
                            _ => [0., dy],
                        });
                    } else if matches!(k, Key::Left | Key::Right)
                        && self.tools.mode == Mode::Frames
                        && !self.ed.view.overview
                        && self.ed.panel().is_some_and(|f| !f.candidates.is_empty())
                    {
                        self.tools.cycle(&mut self.ed, k == Key::Right);
                    } else if matches!(act, Action::Grid) {
                        self.show_overview();
                    } else {
                        self.ed.navigate(act)
                    }
                }
            }
            if ui.input().forward {
                self.ed.navigate(Action::Move(1))
            }
            if ui.input().back {
                self.ed.navigate(Action::Move(-1))
            }
            if ui.key_pressed(Key::Undo) || ui.shortcut_pressed(Shortcut::command('z')) {
                self.ed.undo(false);
                self.field_epoch += 1
            }
            if ui.key_pressed(Key::Redo) || ui.shortcut_pressed(Shortcut::command('y')) {
                self.ed.undo(true);
                self.field_epoch += 1
            }
        }
        let batch = self.studio.section == Section::Batch;
        if batch && !self.ed.view.overview {
            self.ed.navigate(Action::Grid)
        }
        if self.picking && !batch && self.ed.view.overview {
            self.ed.navigate(Action::Grid)
        }
        if !batch && self.picking {
            self.studio.batch_query.clear();
            self.studio.batch_typing = false;
            self.studio.batch_selection = false;
            self.studio.batch_hover = None;
        }
        self.picking = batch;
        let epoch = self.ed.generation;
        ui.column().fill().gap(0).children(|ui| {
            self.header(ui);
            ui.row().w_fill().h_fill().gap(0).children(|ui| {
                ui.column().w_fill().h_fill().gap(0).children(|ui| {
                    self.toolbar(ui, w - side);
                    let footer = !self.ed.view.overview;
                    ui.column().w_fill().h_fill().gap(0).children(|ui| {
                        let hit = ui
                            .custom_area(0, Sizing::FILL, Sizing::FILL)
                            .opaque()
                            .response();
                        if self.overview.open || self.inline.is_some() {
                            return;
                        }
                        if hit.hovered()
                            && !settings_open
                            && !ui.input().command
                            && ui.input().scroll != 0.
                            && ui.pointer().is_some_and(|(x, _)| x < self.ed.view.rail)
                        {
                            let v = &mut self.ed.view;
                            let n = self.ed.source.book.pages.len();
                            let start = v.first_row(n);
                            v.rail_start = Some(
                                start
                                    .saturating_add_signed(if ui.input().scroll > 0. {
                                        1
                                    } else {
                                        -1
                                    })
                                    .min(n.saturating_sub(v.rows)),
                            );
                            return;
                        }
                        if self.ed.view.overview
                            && hit.hovered()
                            && ui.input().scroll != 0.
                            && !settings_open
                        {
                            self.ed.navigate(Action::Move(if ui.input().scroll > 0. {
                                1
                            } else {
                                -1
                            }));
                            return;
                        }
                        if batch {
                            if hit.clicked()
                                && let Some((x, y)) = ui.pointer()
                                && let Some(Action::Goto(i)) = self.ed.view.action_at(x, y)
                            {
                                self.studio.toggle_page(self.ed.source.page(i));
                            }
                            return;
                        }
                        if !settings_open
                            && self.tools.page_pointer(&mut self.ed, ui, hit.hovered())
                        {
                            return;
                        }
                        self.context(ui, &hit);
                        if self.tools.mode == Mode::Edit
                            && !self.ed.held()
                            && !ui.input().shift
                            && !settings_open
                            && (hit.pressed() && ui.input().pressed || hit.clicked())
                            && let Some((x, y)) = ui.pointer()
                            && let Some(Action::Panel(k)) = self.ed.action_at(x, y)
                            && !self.ed.grab(x, y)
                        {
                            self.tools.switch(&mut self.ed, Mode::Frames);
                            self.ed.navigate(Action::Panel(k));
                            self.studio.section = Section::Main;
                            self.studio.role = 0;
                            self.field_epoch += 1;
                            ui.clear_focus();
                            ui.request_repaint();
                        }
                        if self.tools.mode == Mode::Edit
                            && hit.double_clicked()
                            && let Some((x, y)) = ui.pointer()
                        {
                            self.ed.end_drag();
                            if self.ed.grab(x, y)
                                && let Some(i) = self.ed.selected
                                && self.ed.page().bubbles[i].sticker.is_none()
                            {
                                self.begin_type(Some((x, y)));
                            }
                            self.ed.end_drag();
                            return;
                        }
                        if self.tools.mode == Mode::Edit
                            && ui.input().shift
                            && !self.ed.held()
                            && hit.clicked()
                            && let Some((x, y)) = ui.pointer()
                        {
                            let prev = self.ed.selected;
                            let group = self.ed.group.clone();
                            let grabbed = self.ed.grab(x, y);
                            self.ed.end_drag();
                            if grabbed && let Some(idx) = self.ed.selected {
                                self.ed.selected = prev;
                                self.ed.group = group;
                                self.ed.select_object(idx, true);
                            }
                            return;
                        }
                        if self.tools.mode == Mode::Edit
                            && ui.input().shift
                            && !self.ed.held()
                            && hit.pressed()
                        {
                            return;
                        }
                        if self.tools.mode == Mode::Frames
                            && (hit.pressed() || hit.clicked())
                            && !self.tools.anchors(&self.ed).iter().any(|(_, a, b)| {
                                ui.pointer()
                                    .is_some_and(|(x, y)| (x - a).hypot(y - b) < 11.)
                            })
                            && (ui.input().pressed || hit.clicked())
                            && let Some((x, y)) = ui.pointer()
                            && self.ed.grab(x, y)
                        {
                            self.tools.mode = Mode::Edit;
                            if !hit.pressed() {
                                self.ed.end_drag();
                            }
                            self.field_epoch += 1;
                            ui.request_repaint();
                            return;
                        }
                        if self.tools.anchor_input(
                            &mut self.ed,
                            &mut self.studio,
                            ui,
                            hit.pressed(),
                        ) || self.tools.pointer(&mut self.ed, ui, hit.pressed())
                        {
                            ui.request_repaint();
                        } else if let Some((x, y)) = ui.pointer() {
                            if hit.pressed() {
                                if self.tools.mode == Mode::Edit && !self.ed.held() {
                                    self.ed.grab(x, y);
                                }
                                self.ed.drag_motion(
                                    x,
                                    y,
                                    self.studio.prefs.snap.unwrap_or(true) && !ui.input().command,
                                    ui.input().shift,
                                );
                            } else if self.ed.held() {
                                self.ed.drag_motion(
                                    x,
                                    y,
                                    self.studio.prefs.snap.unwrap_or(true) && !ui.input().command,
                                    ui.input().shift,
                                );
                                self.ed.end_drag();
                            } else if hit.clicked() {
                                if self.tools.mode != Mode::Edit || !self.ed.grab(x, y) {
                                    self.ed.select_at(x, y);
                                }
                                self.ed.end_drag();
                            }
                        } else if self.ed.held() {
                            self.ed.end_drag()
                        }
                    });
                    if footer {
                        self.bottom_tools(ui, w - side);
                    }
                });
                let bg = ui.theme().background;
                let surface = ui.theme().surface;
                ui.column().w(side).h_fill().gap(0).bg(bg).children(|ui| {
                    self.switcher(ui, side);
                    if self.studio.section == Section::Batch {
                        ui.column()
                            .w_fill()
                            .p(10)
                            .gap(7)
                            .bg(surface)
                            .children(|ui| {
                                self.studio.batch_header(&mut self.ed, ui);
                            });
                    }
                    let section = self.studio.section as usize;
                    ui.key(
                        (
                            "properties",
                            section,
                            self.tools.mode,
                            self.ed.view.overview,
                        ),
                        |ui| {
                            let frame = self.tools.mode == Mode::Frames
                                && self.studio.section == Section::Main
                                && !self.ed.view.overview;
                            self.studio.prompt_rect = None;
                            let mut jump = false;
                            if frame
                                && self.studio.prompt_pin
                                && let Some(panel) = self.ed.panel()
                            {
                                ui.row()
                                    .w_fill()
                                    .h(38)
                                    .px(10)
                                    .gap(6)
                                    .bg(surface)
                                    .items_center()
                                    .children(|ui| {
                                        ui.text(if self.ed.page().whole {
                                            "整页".to_owned()
                                        } else {
                                            format!("第 {} 格", self.ed.view.active + 1)
                                        })
                                        .font_semibold()
                                        .w(56);
                                        let summary = panel
                                            .prompt
                                            .split_whitespace()
                                            .collect::<Vec<_>>()
                                            .join(" ");
                                        let label = if summary.is_empty() {
                                            "画面描述"
                                        } else {
                                            &summary
                                        };
                                        let r =
                                            ui.button(label).small().w_fill().ghost().response();
                                        ui.tooltip(&r, label);
                                        jump = r.clicked()
                                            || mini(ui, "编辑画面描述", Icon::ChevronUp, false);
                                    });
                            }
                            let (_, area) = ui
                                .scroll()
                                .fill()
                                .p(if side < 340. || frame { 10 } else { 14 })
                                .gap(8)
                                .children_with_response(|ui| self.inspector(ui, side));
                            let mut pin = false;
                            if frame && let Some(r) = self.studio.prompt_rect {
                                let top = area.rect().y;
                                let distance = r.y - top;
                                if jump {
                                    ui.set_scroll_offset(
                                        &area,
                                        (ui.scroll_offset(&area) + distance - 48.).max(0.),
                                    );
                                    self.studio.prompt_focus = true;
                                    ui.request_repaint();
                                } else {
                                    pin = ui.scroll_offset(&area) > 0. && distance + r.h < 0.;
                                }
                            }
                            if self.studio.prompt_pin != pin {
                                self.studio.prompt_pin = pin;
                                ui.request_repaint();
                            }
                        },
                    );
                    if self.tools.mode == Mode::Frames
                        && self.studio.section == Section::Main
                        && !self.ed.view.overview
                    {
                        ui.column()
                            .w_fill()
                            .p(12)
                            .gap(7)
                            .bg(surface)
                            .children(|ui| {
                                if controls::candidates(
                                    ui,
                                    &mut self.ed,
                                    &mut self.tools,
                                    &mut self.studio,
                                ) {
                                    self.copied = None;
                                }
                                self.studio.actions(&self.ed, ui)
                            });
                    }
                });
            });
        });
        self.tools.take_info(ui, &mut self.ed, &mut self.studio);
        ui.dialog("takes").w(620).children(|ui| {
            ui.row().items_center().w_fill().children(|ui| {
                ui.heading("替换图片").w_fill();
                if ui
                    .button("全书生成记录")
                    .small()
                    .icon(Icon::Image)
                    .clicked()
                {
                    ui.close_dialog("takes");
                    self.gallery.project();
                    ui.request_repaint();
                }
                if mini(ui, "关闭", Icon::Close, false) {
                    ui.close_dialog("takes");
                }
            });
            if self.ed.panel().is_none_or(|p| p.candidates.is_empty()) {
                ui.text("当前没有其他候选图").muted();
            } else {
                controls::candidates(ui, &mut self.ed, &mut self.tools, &mut self.studio);
            }
        });
        if self.studio.section == Section::Settings {
            self.studio.section = Section::Main;
            self.studio.options = 0;
            ui.open_dialog("preferences");
        }
        self.versions_dialog(ui);
        self.page_dialog(ui);
        if !settings_open {
            self.studio.generation_badge(ui, w - side);
        }
        self.palette(ui);
        if !ui.is_dialog_open("palette") {
            self.floating(ui);
            if !settings_open {
                self.docking(ui, side);
            }
        }
        self.ed.view.visible_pages.clear();
        if self.overview.open {
            self.page_browser(ui);
        }
        if self
            .studio
            .preferences_dialog(ui, side, self.cache.cached_bytes())
        {
            self.cache = Stream::new(&self.ed.root);
            self.ed.source.clear_image_cache();
            self.tools.clear_thumbs();
            self.dock.images.clear();
            ui.request_repaint();
        }
        if save || self.ed.due() {
            self.ed.save();
            self.discard = false
        }
        if previous_page != self.ed.page().id {
            self.views.insert(previous_page, previous_pose);
            let (zoom, pan) = self
                .views
                .get(&self.ed.page().id)
                .copied()
                .unwrap_or((1., (0., 0.)));
            self.ed.view.zoom = zoom;
            self.ed.view.pan = pan;
            self.ed.view.rail_start = None;
            self.dock.images.clear();
            ui.request_repaint();
        }
        if self.tools.mode == Mode::Frames {
            self.studio.page_states(&mut self.ed)
        } else {
            self.ed.view.job_states.clear()
        }
        self.ed.view.canvas(
            &self.ed.source,
            w - side,
            h - if self.ed.view.overview { 0. } else { 68. },
        );
        if std::mem::take(&mut self.ed.reordered) {
            self.cache = Stream::new(&self.ed.root);
            self.field_epoch += 1;
        }
        if let Some(j) = self.ed.rebuild.take() {
            self.cache.invalidate_page(j)
        }
        let pending = self.poll_preview();
        self.tools.refresh(&self.ed, &self.cache);
        self.ed.publish(activate);
        if self.ed.generation != epoch {
            self.discard = false;
            ui.request_repaint()
        }
        if pending || self.tools.rendering() {
            ui.request_repaint_after(Duration::from_millis(8))
        }
        if let Some(interval) = self.ed.save_in() {
            ui.request_repaint_after(interval)
        }
    }
    fn close_requested(&mut self, _: cpui::Window) -> bool {
        self.finish_type(true);
        if self.studio.busy() {
            self.studio.message = "有任务未结束，可在队列停止后续任务".into();
            return false;
        }
        if self.tools.busy() {
            self.tools.notice = "导出中，完成后可退出".into();
            return false;
        }
        self.ed.save()
    }
    fn paint(&mut self, _tag: u32, f: &mut Frame<'_>, r: Rect) {
        if _tag == 83 {
            return;
        }
        if _tag == 84 {
            self.draw_overview(f, r);
            return;
        }
        if _tag == 82 {
            f.rounded(
                Rect::new(r.x + r.w / 2. - 20., r.y + 3., 40., 3.),
                1.5,
                Color::hex(0x919bad),
            );
            return;
        }
        if _tag == 81 {
            return;
        }
        if _tag == 73 {
            self.badge(f, r);
            return;
        }
        f.within(r, |f| {
            for op in &self.ed.view.ops {
                match op {
                    Op::Rect(b, c, k) => {
                        f.rounded(rect(*b), *k, Color::hex(*c));
                        if b.0 == self.ed.view.rail && b.1 == 94. && !self.ed.view.overview {
                            let dot = Color::hex(if self.ed.view.dark {
                                0x252c37
                            } else {
                                0xcdd1d9
                            });
                            for x in ((b.0 as i32 + 11)..(b.0 + b.2) as i32).step_by(22) {
                                for y in (106..(b.1 + b.3) as i32).step_by(22) {
                                    f.rounded(Rect::new(x as f32, y as f32, 1.5, 1.5), 0.75, dot)
                                }
                            }
                        }
                    }
                    Op::Text(x, y, s, c, t) => {
                        f.text(Font::ui(*s), (*x, *y + *s), t, Color::hex(*c), r);
                    }
                    Op::Pic(i, small, b, clip) => {
                        if !small {
                            f.within(rect(*clip), |f| {
                                for d in (1..=10).rev() {
                                    let mut shadow = b.expand(d as f32);
                                    shadow.1 += 3.;
                                    f.rounded(
                                        rect(shadow),
                                        d as f32,
                                        Color::hex(0x10203b).alpha(0.014),
                                    );
                                }
                            });
                        }
                        if let Some(img) = self
                            .tools
                            .preview
                            .as_ref()
                            .filter(|_| !*small)
                            .or_else(|| self.cache.get(*i, *small))
                        {
                            f.pixels_scaled(
                                rect(*b),
                                img.width(),
                                img.height(),
                                img.data(),
                                rect(*clip),
                            )
                        }
                        if !small && let Some((_, _, _, img)) = &self.tools.guide_layer {
                            f.pixels_scaled(
                                rect(*b),
                                img.width(),
                                img.height(),
                                img.data(),
                                rect(*clip),
                            );
                        }
                        if self.cache.missing(*i) {
                            f.text(
                                Font::ui(12.),
                                (b.0 + 6., b.1 + 24.),
                                "素材缺失",
                                Color::hex(0xab3023),
                                rect(*clip),
                            );
                        }
                    }
                }
            }
            if let Some((p, clip)) = self.ed.view.paper()
                && self.ed.held()
            {
                f.within(rect(clip), |f| {
                    let color = Color::hex(0xd54697);
                    if let Some(x) = self.ed.guides[0] {
                        f.rect(Rect::new((p.0 + x * p.2).round(), p.1, 1., p.3), color);
                    }
                    if let Some(y) = self.ed.guides[1] {
                        f.rect(Rect::new(p.0, (p.1 + y * p.3).round(), p.2, 1.), color);
                    }
                });
            }
            if self.picking {
                self.studio.batch_marks(&self.ed, f, r);
            }
            if let Some(Box2(x, y, w, h)) = self.tools.frame_bounds(&self.ed)
                && let Some((_, clip)) = self.ed.view.paper()
            {
                f.within(rect(clip), |f| {
                    let blue = Color::hex(0x126bea);
                    let panel = self.ed.panel().unwrap();
                    let corners = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]];
                    let polygon = if panel.polygon.is_empty() {
                        &corners[..]
                    } else {
                        &panel.polygon
                    };
                    let screen = |[u, v]: [f64; 2]| (x + w * u as f32, y + h * v as f32);
                    let mut prev = screen(*polygon.last().unwrap());
                    for &point in polygon {
                        let next = screen(point);
                        let (dx, dy) = (next.0 - prev.0, next.1 - prev.1);
                        let steps = dx.abs().max(dy.abs()).ceil().max(1.);
                        if dx == 0. || dy == 0. {
                            f.rect(
                                Rect::new(
                                    prev.0.min(next.0) - 1.,
                                    prev.1.min(next.1) - 1.,
                                    dx.abs() + 2.,
                                    dy.abs() + 2.,
                                ),
                                blue,
                            );
                        } else {
                            for j in 0..steps as usize {
                                let t = j as f32 / steps;
                                f.rect(
                                    Rect::new(
                                        (prev.0 + dx * t).round() - 1.,
                                        (prev.1 + dy * t).round() - 1.,
                                        2.,
                                        2.,
                                    ),
                                    blue,
                                );
                            }
                        }
                        prev = next;
                    }
                    for corner in corners {
                        let (cx, cy) = screen(corner);
                        f.rounded(Rect::new(cx - 5., cy - 5., 10., 10.), 2., blue);
                        f.rect(Rect::new(cx - 3., cy - 3., 6., 6.), Color::hex(0xffffff));
                    }
                    if w > 45. && h > 45. {
                        let n = (self.ed.view.active + 1).to_string();
                        f.rounded(Rect::new(x + 7., y + 7., 22., 20.), 4., blue);
                        f.text(
                            Font::ui(12.),
                            (x + 18. - n.len() as f32 * 3.5, y + 21.),
                            &n,
                            Color::hex(0xffffff),
                            rect(clip),
                        );
                    }
                })
            }
            for (k, x, y) in self.tools.anchors(&self.ed) {
                let active = k == self.studio.role;
                f.rounded(
                    Rect::new(x - 11., y - 11., 22., 22.),
                    11.,
                    Color::hex(0xffffff),
                );
                f.rounded(
                    Rect::new(x - 9., y - 9., 18., 18.),
                    9.,
                    Color::hex(if active { 0x1865da } else { 0x344459 }),
                );
                f.text(
                    Font::ui(12.),
                    (x - 3.5, y + 4.),
                    &(k + 1).to_string(),
                    Color::hex(0xffffff),
                    r,
                );
            }
            if let Some((x, y)) = self.tools.cursor {
                let rad = self.tools.radius(&self.ed);
                for n in 0..48 {
                    let a = n as f32 * std::f32::consts::TAU / 48.;
                    f.rect(
                        Rect::new(x + rad * a.cos(), y + rad * a.sin(), 1.6, 1.6),
                        Color::hex(if n % 2 == 0 { 0xffffff } else { 0x162738 }),
                    );
                }
            }
            if let Some((_, clip)) = self.ed.view.paper()
                && self.ed.group.len() > 1
            {
                f.within(rect(clip), |f| {
                    for (k, b) in self.ed.page().bubbles.iter().enumerate() {
                        if Some(k) != self.ed.selected
                            && self.ed.group.contains(&b.id)
                            && let Some(points) = self.ed.object_points(k)
                        {
                            draw_outline(f, &points, Color::hex(0x1686fa));
                        }
                    }
                });
            }
            if self.inline.is_some()
                && let Some((_, clip)) = self.ed.view.paper()
            {
                f.within(rect(clip), |f| self.draw_caret(f));
            } else if let Some((_, tail)) = self.ed.handles()
                && let Some((_, clip)) = self.ed.view.paper()
            {
                f.within(rect(clip), |f| {
                    let blue = Color::hex(0x1468dc);
                    if let Some(points) = self.ed.transform_points() {
                        draw_outline(f, &points, blue);
                        let sticker = self
                            .ed
                            .selected
                            .is_some_and(|k| self.ed.page().bubbles[k].sticker.is_some());
                        for (x, y) in points[..4]
                            .iter()
                            .chain(points[5..].iter().take(if sticker { 4 } else { 0 }))
                        {
                            f.rect(Rect::new(x - 4., y - 4., 8., 8.), blue);
                            f.rect(Rect::new(x - 3., y - 3., 6., 6.), Color::hex(0xffffff))
                        }
                        let (x, y) = points[4];
                        let (a, b) = points[1];
                        for k in 1..13 {
                            let t = k as f32 / 13.;
                            f.rect(Rect::new(a + (x - a) * t, b + (y - b) * t, 1.6, 1.6), blue);
                        }
                        f.rounded(Rect::new(x - 7., y - 7., 14., 14.), 7., blue);
                        f.rounded(Rect::new(x - 4., y - 4., 8., 8.), 4., Color::hex(0xffffff))
                    }
                    if let Some((x, y)) = tail {
                        f.rounded(
                            Rect::new(x - 7., y - 7., 14., 14.),
                            7.,
                            Color::hex(0xffffff),
                        );
                        f.rounded(Rect::new(x - 5., y - 5., 10., 10.), 5., blue);
                    }
                });
            }
        });
    }
}
fn app_icon() -> cpui::Bitmap {
    cpui::Bitmap::from_png(include_bytes!("../../cpu/atelier.png")).expect("app icon")
}
fn main() -> Result<(), cpui::Error> {
    let args = std::env::args_os().nth(1).map(PathBuf::from);
    let example = std::env::current_exe().unwrap().with_file_name("sample");
    let options = Options::new("Manga Atelier  /  CPUI · 18")
        .icon(app_icon())
        .size(1400, 900)
        .min_size(1020, 670)
        .appearance(cpui::Appearance::Light);
    cpui::run(options, shelf::Shelf::start(args, example))
}

#[cfg(test)]
fn exercise_workflow(ed: &mut Editor) {
    use atelier_native_lab::paint;
    use manga_core::{ReviewState, Stroke};
    let i = ed.view.index;
    let orig = ed.panel().unwrap().clone();
    let file = ed
        .root
        .join("assets")
        .join(ed.page().panels.last().unwrap().image.as_ref().unwrap());
    ed.import(&file).unwrap();
    assert_eq!(
        ed.panel().unwrap().candidates[0].image,
        orig.image.clone().unwrap()
    );
    ed.frame_edit(|f| f.prompt = "snow, train".into());
    ed.choose(0);
    assert_eq!(ed.panel().unwrap().image, orig.image);
    assert_eq!(ed.panel().unwrap().prompt, "snow, train");
    ed.mask_mode = true;
    let stroke = Stroke {
        size: 80.,
        points: vec![[0.35, 0.48], [0.82, 0.52]],
        color: None,
        erase: false,
    };
    ed.stroke(stroke.clone());
    ed.mask_mode = false;
    ed.stroke(stroke);
    ed.mask_mode = true;
    ed.undo(false);
    assert!(ed.page().mask.is_empty());
    assert_eq!(ed.page().ink.len(), 1);
    ed.undo(true);
    ed.mask_mode = false;
    ed.undo(false);
    assert!(ed.page().ink.is_empty());
    assert_eq!(ed.page().mask.len(), 1);
    ed.undo(true);
    assert_eq!(ed.page().ink.len(), 1);
    ed.undo(false);
    assert!(ed.page().ink.is_empty());
    ed.mask_mode = true;
    ed.review(ReviewState::Passed);
    assert_ne!(ed.view.index, i);
    ed.navigate(Action::Goto(i));
    assert_eq!(paint::status(ed.page()), Some(ReviewState::Passed));
    let out = ed.root.join("out");
    paint::export(&ed.source, i, i, &ed.root, &out).unwrap();
    let name = paint::filename(i, ed.page());
    let read = |sub: &str| {
        atelier_native_lab::read_png(out.join(sub).join(&name))
            .unwrap()
            .into_rgba8()
    };
    let a = read("原稿");
    let b = read("打码稿");
    assert_eq!(a.dimensions(), (ed.page().width, ed.page().height));
    assert!(a.enumerate_pixels().any(|(x, y, p)| p != b.get_pixel(x, y)));
    assert!(
        a.enumerate_pixels()
            .filter(|(_, y, _)| *y < a.height() / 3)
            .all(|(x, y, p)| p == b.get_pixel(x, y))
    );
    assert!(ed.checkpoint(), "{}", ed.error);
    assert_eq!(ed.enqueue(false).unwrap(), 1);
    assert_eq!(ed.enqueue(false).unwrap(), 0);
    assert!(Editor::open(&ed.root).is_err());

    assert!(Editor::open(&ed.root).is_err());
    ed.change(|p| p.grid = Some(16));
    assert!(paint::status(ed.page()).is_none());
    let before = ed.page().id.clone();
    ed.insert(false);
    assert_eq!(ed.page().panels.len(), 1);
    ed.add_frame(true);
    assert_eq!(ed.page().panels.len(), 2);
    ed.delete_frame();
    ed.move_page(i + 1, i);
    assert_eq!(ed.source.page(i + 1).id, before);
    ed.navigate(Action::Goto(i + 1));
    ed.mask_mode = false;
    ed.undo(false);
    assert!(ed.save());
}

#[cfg(test)]
mod tests {
    use super::*;
    fn snap(screen: &mut cpui::Offscreen, name: &str) {
        if let Ok(path) = std::env::var("ATELIER_LAB_SNAPSHOT") {
            let snap = screen.snapshot();
            let pixels = snap
                .pixels
                .iter()
                .flat_map(|v| [(*v >> 16) as u8, (*v >> 8) as u8, *v as u8, 255])
                .collect();
            atelier_native_lab::RgbaImage::from_raw(snap.width, snap.height, pixels)
                .unwrap()
                .save(Path::new(&path).with_file_name(name))
                .unwrap();
        }
    }
    #[test]
    fn sample_session() {
        let Ok(path) = std::env::var("LAB_EDIT_TEST") else {
            return;
        };
        let dir = Path::new(&path);
        assert!(
            dir.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("edit-")
        );
        assert!(std::env::var_os("MANGA_SESSION_DIR").is_some());
        let mut ctx0 = cpui::Context::new(cpui::Theme::light());
        let mut screen0 = cpui::Offscreen::new(1200., 760., 1.).unwrap();
        let mut home = shelf::Shelf::start(None, dir.to_owned());
        ctx0.frame(&mut screen0, &mut home);
        ctx0.frame(&mut screen0, &mut home);
        snap(&mut screen0, "shelf.png");
        home.test_resume(dir);
        let new = shelf::create(dir, "新书", None).unwrap();
        let mut empty = Editor::open(&new).unwrap();
        assert_eq!(empty.page().title, "封面");
        let file = dir.join("assets/station.png");
        empty.import(&file).unwrap();
        empty.sticker(&file).unwrap();
        empty.view.canvas(&empty.source, 896., 760.);
        let pt = empty.transform_points().unwrap()[2];
        let start = empty.page().bubbles[0].style.clone().unwrap();
        assert!(empty.grab(pt.0, pt.1));
        empty.motion(pt.0 + 38., pt.1 + 30.);
        empty.end_drag();
        assert!(empty.page().bubbles[0].style.as_ref().unwrap().size > start.size);
        let rotate = empty.transform_points().unwrap()[4];
        assert!(empty.grab(rotate.0, rotate.1));
        empty.motion(rotate.0, rotate.1 + 50.);
        empty.end_drag();
        assert_ne!(empty.page().bubbles[0].style.as_ref().unwrap().rotation, 0);
        empty.undo(false);
        empty.undo(false);
        assert_eq!(empty.page().bubbles[0].style.as_ref(), Some(&start));
        empty.edit(false, |b| b.style.as_mut().unwrap().rotation = 33);
        let edge = empty.transform_points().unwrap()[6];
        let anchor = empty.transform_points().unwrap()[8];
        assert!(empty.grab(edge.0, edge.1));
        empty.motion(edge.0 + 60., edge.1 + 10.);
        empty.end_drag();
        let fixed = empty.transform_points().unwrap()[8];
        assert!((anchor.0 - fixed.0).hypot(anchor.1 - fixed.1) < 2.);
        empty.undo(false);
        empty.add();
        empty.edit(false, |b| b.center = [0.25, 0.22]);
        empty.select_object(0, true);
        assert_eq!(empty.group.len(), 2);
        let old = empty.page().bubbles.clone();
        empty.duplicate();
        assert_eq!(empty.selected_objects().len(), 2);
        assert_eq!(empty.page().bubbles.len(), 4);
        empty.nudge([0.01, 0.02]);
        let moved = empty.page().bubbles.clone();
        assert_eq!(moved[..2], old);
        empty.remove_bubble();
        assert_eq!(empty.page().bubbles, old);
        empty.undo(false);
        assert_eq!(empty.page().bubbles, moved);
        empty.undo(false);
        empty.undo(false);
        assert_eq!(empty.page().bubbles, old);
        empty.select_object(1, false);
        empty.select_object(0, true);
        empty.align_group(0, 0);
        assert_eq!(
            empty.page().bubbles[0].center[0],
            empty.page().bubbles[1].center[0]
        );
        empty.undo(false);
        empty.undo(false);
        empty.undo(false);
        empty.selected = Some(0);
        assert!(empty.checkpoint());
        let target = empty.revision;
        empty.remove_bubble();
        empty.restore(target);
        assert_eq!(empty.page().bubbles.len(), 1);
        {
            let mut source = atelier_native_lab::Source::open_stream(&new).unwrap();
            let p = &mut source.book.pages[0];
            p.whole = false;
            p.ink.push(manga_core::Stroke {
                size: 24.,
                points: vec![[0.04, 0.05], [0.13, 0.05], p.bubbles[0].center],
                erase: false,
                color: Some("#eb1939".into()),
            });
            let ids: Vec<_> = atelier_native_lab::letters::stack(p)
                .into_iter()
                .map(str::to_owned)
                .collect();
            let before = atelier_native_lab::paint::render(&source, 0, 0, &new).unwrap();
            let draft = source
                .draft_preview(source.page(0), before.width(), before.height())
                .unwrap();
            assert!(
                draft.data() == before.data(),
                "live ink must be behind lettering"
            );
            let mut erased = source.page(0).clone();
            let mut erase = erased.ink.last().unwrap().clone();
            erase.erase = true;
            erase.size += 8.;
            erased.ink.push(erase);
            let cleaned = source
                .draft_preview(&erased, before.width(), before.height())
                .unwrap();
            assert!(
                cleaned.data() != before.data(),
                "live eraser removes existing ink"
            );
            source.book.pages[0].stack = ids;
            let after = atelier_native_lab::paint::render(&source, 0, 0, &new).unwrap();
            assert!(
                before.data() == after.data(),
                "explicit default stack keeps ink"
            );
            let mut stream = Stream::new(&new);
            let mut view = View::default();
            view.canvas(&source, 925., 780.);
            for _ in 0..150 {
                if !stream.poll(&source, &mut view) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(8));
            }
            assert!(
                stream.get(0, false).unwrap().data() == after.data(),
                "mixed preview differs from export"
            );
            source.book.pages[0].stack.reverse();
            let under = atelier_native_lab::paint::render(&source, 0, 0, &new).unwrap();
            assert!(
                under.data() != after.data(),
                "sticker should move below frame"
            );
        }
        let mut reader = reader_view::Reader::book(&empty);
        for _ in 0..36 {
            ctx0.frame(&mut screen0, &mut reader);
            std::thread::sleep(Duration::from_millis(10));
        }
        snap(&mut screen0, "reading.png");
        reader_view::test_local(dir, &file);
        let mut app = Window::new(dir).unwrap();
        assert!(app.ed.error.is_empty(), "{}", app.ed.error);
        let mut ctx = cpui::Context::new(cpui::Theme::light());
        let mut screen = cpui::Offscreen::new(1200., 1040., 1.).unwrap();
        if std::env::var_os("LAB_FULL_EXPORT").is_some() {
            let out = dir.join("complete");
            let n = app.ed.source.book.pages.len();
            let ids = (0..n).collect::<Vec<_>>();
            let mut fixture = app.ed.source.book.clone();
            let err = atelier_native_lab::paint::preflight(&app.ed.source, &ids, dir).unwrap_err();
            assert!(err.contains("P12 缺图") && err.contains("P56 缺图"));
            for page in &mut fixture.pages {
                for f in &mut page.panels {
                    if f.image.is_none() {
                        f.image = Some("station.png".into())
                    }
                }
            }
            let ready = atelier_native_lab::Source::from_book(fixture)
                .unwrap()
                .with_assets(dir);
            atelier_native_lab::paint::preflight(&ready, &ids, dir).unwrap();
            let start = std::time::Instant::now();
            for k in 0..n {
                atelier_native_lab::paint::export(&ready, k, k, dir, &out).unwrap()
            }
            for sub in ["原稿", "打码稿"] {
                assert_eq!(out.join(sub).read_dir().unwrap().count(), n)
            }
            eprintln!("{} pairs in {:.2}s", n, start.elapsed().as_secs_f32());
        }
        let i = app.ed.view.index;
        app.studio.mock(&app.ed);
        {
            let root = shelf::create(dir, "多图导入", None).unwrap();
            let mut book = Editor::open(&root).unwrap();
            let files =
                ["station.png", "snow.png", "whole.png"].map(|name| dir.join("assets").join(name));
            book.import_many(&files).unwrap();
            let first = book.panel().unwrap().image.clone();
            assert_eq!(book.panel().unwrap().candidates.len(), 2);
            book.import_many(&files[1..]).unwrap();
            assert_eq!(book.panel().unwrap().image, first);
            book.undo(false);
            assert_eq!(book.panel().unwrap().candidates.len(), 2);
            book.undo(false);
            assert!(book.panel().unwrap().image.is_none());
            book.import_many(&files).unwrap();
            let mut tools = Tools::default();
            assert_eq!(tools.strip(&book), vec![0, 1, 2]);
            let image = book.panel().unwrap().image.clone();
            tools.cycle(&mut book, true);
            assert_eq!(tools.strip(&book), vec![1, 0, 2]);
            tools.cycle(&mut book, true);
            assert_eq!(tools.strip(&book), vec![2, 1, 0]);
            tools.cycle(&mut book, true);
            assert_eq!(book.panel().unwrap().image, image);
            for kind in ["封面", "警告", "篇末关注"] {
                book.supplement(kind);
                assert_eq!(book.page().title, kind, "{}", book.error);
                assert_eq!(book.page().bubbles.len(), 2);
            }
            assert_eq!(book.source.book.pages[0].panels[0].image, image);
            assert_eq!(book.source.book.pages[1].title, "警告");
            book.view.canvas(&book.source, 900., 790.);
            book.select_object(0, false);
            book.select_object(1, true);
            let original = book.page().bubbles.clone();
            let paper = book.view.paper().unwrap().0;
            let x = paper.0 + paper.2 * 0.5;
            let y = paper.1 + paper.3 * 0.6;
            assert!(book.grab(x, y));
            book.drag_motion(x + 3., y + 18., true, false);
            assert_eq!(book.guides[0], None);
            book.motion(x + 20., y + 18.);
            book.end_drag();
            for (b, prev) in book.page().bubbles.iter().zip(&original) {
                assert!((b.center[0] - prev.center[0] - 20. / paper.2 as f64).abs() < 0.001);
            }
            book.undo(false);
            assert_eq!(book.page().bubbles, original);
            assert!(book.save());
        }
        app.gallery.project();
        for _ in 0..100 {
            ctx0.frame(&mut screen0, &mut app);
            if app.gallery.loaded() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        ctx0.frame(&mut screen0, &mut app);
        snap(&mut screen0, "materials.png");
        app.gallery.open = false;
        app.studio.section = Section::Templates;
        ctx0.frame(&mut screen0, &mut app);
        ctx0.frame(&mut screen0, &mut app);
        for _ in 0..100 {
            ctx0.frame(&mut screen0, &mut app);
            if app.cache.ready(1) && (0..5).all(|i| app.cache.get(i, true).is_some()) {
                break;
            }
            std::thread::sleep(Duration::from_millis(10))
        }
        snap(&mut screen0, "templates.png");
        app.studio.section = Section::Main;
        gallery::verify(dir, &app.ed);
        {
            let art = app.ed.page().panels[0].clone();
            let mut draft = Editor::open(&shelf::create(dir, "返稿", None).unwrap()).unwrap();
            let result = manga_core::Take {
                image: art.image.clone().unwrap(),
                generation: None,
                framing: None,
                crop: None,
            };
            draft.panel_prompt(false, "a".into());
            draft.panel_prompt(false, "ab".into());
            draft.panel_prompt(true, "c".into());
            draft.undo(false);
            assert_eq!(draft.panel().unwrap().prompt, "ab");
            draft.undo(false);
            assert_eq!(draft.panel().unwrap().prompt, "");
            draft.add();
            draft.view.canvas(&draft.source, 930., 880.);
            let (b, _) = draft.handles().unwrap();
            let (x, y) = (b.0 + b.2 / 2., b.1 + b.3 / 2.);
            assert!(draft.grab(x, y));
            draft.motion(x + 15., y + 17.);
            draft.receive("page-1", "frame-1", result.clone()).unwrap();
            draft.receive("page-1", "frame-1", result.clone()).unwrap();
            draft.end_drag();
            draft.undo(false);
            assert_eq!(draft.panel().unwrap().candidates.len(), 1);
            assert!(draft.panel().unwrap().image.is_some());
            draft.undo(false);
            assert_eq!(draft.panel().unwrap().candidates.len(), 1);
            draft.insert(false);
            let active = draft.page().id.clone();
            draft.receive("page-1", "frame-1", result.clone()).unwrap();
            draft.receive("page-1", "frame-1", result).unwrap();
            assert_eq!(draft.page().id, active);
            assert_eq!(draft.source.page(0).panels[0].candidates.len(), 3);
            assert!(draft.save());
            let mut db = manga_core::Project::open(&draft.root, true).unwrap();
            let mut p = draft.page().clone();
            p.title = "外部改稿".into();
            db.apply(
                manga_core::Patch {
                    base_revision: draft.revision,
                    message: "update".into(),
                    operations: vec![manga_core::Operation::ReplacePage { page: p }],
                },
                false,
            )
            .unwrap();
            assert!(draft.refresh_external().unwrap());
            assert_eq!(draft.page().title, "外部改稿")
        }
        let rev = app.ed.revision;
        app.ed.add();
        assert!(
            app.ed
                .page()
                .bubbles
                .last()
                .unwrap()
                .style
                .as_ref()
                .unwrap()
                .horizontal
        );
        let orig_tail = app.ed.page().bubbles.last().unwrap().tail;
        for _ in 0..100 {
            ctx.frame(&mut screen, &mut app);
            if app.cache.ready(i) && (0..5).all(|j| app.cache.get(j, true).is_some()) {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(app.cache.get(i, false).is_some());
        let (b, _) = app.ed.handles().unwrap();
        let x = b.0 + b.2 / 2.;
        let y = b.1 + b.3 / 2.;
        let original = app.ed.page().bubbles.last().unwrap().center;
        ctx.input.pointer = Some((x, y));
        ctx.input.down = true;
        ctx.input.pressed = true;
        ctx.frame(&mut screen, &mut app);
        ctx.input.pointer = Some((x + 65., y + 25.));
        ctx.frame(&mut screen, &mut app);
        ctx.input.down = false;
        ctx.input.released = true;
        ctx.frame(&mut screen, &mut app);
        assert_ne!(app.ed.page().bubbles.last().unwrap().center, original);
        assert_ne!(app.ed.page().bubbles.last().unwrap().tail, orig_tail);
        app.ed.undo(false);
        assert_eq!(app.ed.page().bubbles.last().unwrap().center, original);
        app.ed.undo(true);
        let (tx, ty) = app.ed.handles().unwrap().1.unwrap();
        let b = app.ed.page().bubbles.last().unwrap().clone();
        assert!(app.ed.grab(tx, ty));
        app.ed.motion(tx + 14., ty + 40.);
        app.ed.end_drag();
        assert_ne!(app.ed.page().bubbles.last().unwrap().tail, b.tail);
        assert_eq!(app.ed.page().bubbles.last().unwrap().center, b.center);

        ctx.input.pointer = Some((968., 296.));
        ctx.input.down = true;
        ctx.input.pressed = true;
        ctx.frame(&mut screen, &mut app);
        ctx.input.down = false;
        ctx.input.released = true;
        ctx.frame(&mut screen, &mut app);
        let count_before = app.ed.page().bubbles.len();
        assert!(app.input);
        ctx.input.push_shortcut(Shortcut::new('b'));
        ctx.input.text.push('雪');
        ctx.frame(&mut screen, &mut app);
        assert!(app.ed.page().bubbles.last().unwrap().text.contains("雪"));
        assert_eq!(count_before, app.ed.page().bubbles.len());
        app.field_epoch += 1;
        app.ed.edit(true, |b| {
            b.text = "下雪了，\n一起走吧。".into();
            b.style.as_mut().unwrap().horizontal = false;
        });
        ctx.frame(&mut screen, &mut app);
        ctx.frame(&mut screen, &mut app);
        if let Ok(path) = std::env::var("ATELIER_LAB_SNAPSHOT") {
            let snap = screen.snapshot();
            let pixels = snap
                .pixels
                .iter()
                .flat_map(|v| [(*v >> 16) as u8, (*v >> 8) as u8, *v as u8, 255])
                .collect();
            atelier_native_lab::RgbaImage::from_raw(snap.width, snap.height, pixels)
                .unwrap()
                .save(path)
                .unwrap();
        }
        app.begin_type(None);
        for _ in 0..3 {
            ctx.frame(&mut screen, &mut app);
        }
        ctx.input.preedit = "hao".into();
        ctx.input.preedit_cursor = Some((3, 3));
        ctx.input.push_key(Key::Escape);
        ctx.frame(&mut screen, &mut app);
        assert!(app.inline.is_some());
        assert!(app.draft.preview().0.ends_with("hao"));
        assert!(!app.ed.page().bubbles.last().unwrap().text.contains("hao"));
        ctx.input.preedit.clear();
        ctx.input.preedit_cursor = None;
        ctx.input.text.push('好');
        ctx.frame(&mut screen, &mut app);
        ctx.frame(&mut screen, &mut app);
        snap(&mut screen, "vertical.png");
        ctx.input.shift = true;
        ctx.input.push_key(Key::Up);
        for _ in 0..3 {
            ctx.frame(&mut screen, &mut app);
        }
        ctx.input.shift = false;
        let (text, range) = app.draft.preview();
        assert_eq!(&text[range.clone()], "好");
        ctx.input.push_key(Key::Escape);
        ctx.frame(&mut screen, &mut app);
        assert_eq!(
            app.ed.page().bubbles.last().unwrap().text,
            "下雪了，\n一起走吧。"
        );
        app.begin_type(None);
        for _ in 0..3 {
            ctx.frame(&mut screen, &mut app);
        }
        ctx.input.text.push('好');
        ctx.frame(&mut screen, &mut app);
        ctx.input.command = true;
        ctx.input.push_key(Key::Enter);
        ctx.frame(&mut screen, &mut app);
        ctx.input.command = false;
        assert!(app.inline.is_none());
        assert!(app.ed.page().bubbles.last().unwrap().text.ends_with('好'));
        app.ed.undo(false);
        assert_eq!(
            app.ed.page().bubbles.last().unwrap().text,
            "下雪了，\n一起走吧。"
        );
        app.ed.selected = Some(app.ed.page().bubbles.len() - 1);
        ctx.frame(&mut screen, &mut app);
        for (mode, name) in [(Mode::Draw, "draw.png"), (Mode::Mask, "review.png")] {
            app.tools.switch(&mut app.ed, mode);
            for _ in 0..4 {
                ctx.frame(&mut screen, &mut app);
            }
            snap(&mut screen, name);
        }
        let reviewed = app.ed.view.index;
        ctx.input.push_key(Key::Down);
        ctx.frame(&mut screen, &mut app);
        assert_eq!(
            atelier_native_lab::paint::status(app.ed.source.page(reviewed)),
            Some(manga_core::ReviewState::Passed)
        );
        assert_ne!(app.ed.view.index, reviewed);
        app.ed.navigate(Action::Goto(reviewed));
        app.tools.switch(&mut app.ed, Mode::Edit);
        app.ed.selected = Some(app.ed.page().bubbles.len() - 1);
        ctx.frame(&mut screen, &mut app);
        let cli = std::env::var("LAB_CLI").unwrap();
        let out = std::process::Command::new(cli)
            .arg("context")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{:?}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(String::from_utf8_lossy(&out.stdout).contains("一起走吧"));
        let live = manga_core::live::context(None, false).unwrap();
        assert_eq!(live["dirty"], true);
        assert_eq!(
            live["selected_id"],
            app.ed.page().bubbles.last().unwrap().id
        );
        assert_eq!(
            manga_core::Project::open(dir, false)
                .unwrap()
                .snapshot(None)
                .unwrap()
                .revision,
            rev
        );
        ctx.input.push_shortcut(Shortcut::command('s'));
        ctx.frame(&mut screen, &mut app);
        assert!(!app.ed.dirty(), "{}", app.ed.error);
        app.tools.mode = Mode::Frames;
        app.ed.selected = None;
        if std::env::var_os("ATELIER_LAB_SNAPSHOT").is_some() {
            let mut wide = cpui::Offscreen::new(1440., 900., 1.).unwrap();

            for (dark, name) in [(true, "night.png"), (false, "workbench.png")] {
                app.studio.prefs.dark = dark;
                let mut desk = cpui::Context::new(appearance::palette(dark));
                for _ in 0..4 {
                    desk.frame(&mut wide, &mut app);
                }
                // Wait for the local dictionary before capturing the bilingual inspector.
                std::thread::sleep(Duration::from_millis(155));
                for _ in 0..5 {
                    desk.frame(&mut wide, &mut app);
                    std::thread::sleep(Duration::from_millis(15));
                }
                snap(&mut wide, name);
                if !dark {
                    let bubble = app.ed.page().bubbles[1].clone();
                    let (paper, _) = app.ed.view.paper().unwrap();
                    let point = (
                        paper.0 + paper.2 * bubble.center[0] as f32,
                        paper.1 + paper.3 * bubble.center[1] as f32,
                    );
                    desk.input.pointer = Some(point);
                    desk.frame(&mut wide, &mut app);
                    desk.input.down = true;
                    desk.input.pressed = true;
                    desk.frame(&mut wide, &mut app);
                    desk.input.down = false;
                    desk.input.released = true;
                    desk.frame(&mut wide, &mut app);
                    assert_eq!(app.ed.selected, Some(1), "bubble over frame");
                    assert!(app.tools.mode == Mode::Edit);
                    for _ in 0..3 {
                        desk.frame(&mut wide, &mut app);
                    }
                    snap(&mut wide, "bubble.png");
                    let p = app.ed.page().panels[0].rect;
                    let point = (
                        paper.0 + paper.2 * (p[0] + p[2] * 0.2) as f32,
                        paper.1 + paper.3 * (p[1] + p[3] * 0.25) as f32,
                    );
                    desk.input.pointer = Some(point);
                    desk.frame(&mut wide, &mut app);
                    desk.input.down = true;
                    desk.input.pressed = true;
                    desk.frame(&mut wide, &mut app);
                    desk.input.down = false;
                    desk.input.released = true;
                    desk.frame(&mut wide, &mut app);
                    assert!(app.tools.mode == Mode::Frames);
                    assert_eq!(app.ed.view.active, 0);
                    assert!(app.ed.selected.is_none());
                    app.dock.open = true;
                    for _ in 0..3 {
                        desk.frame(&mut wide, &mut app);
                    }
                    snap(&mut wide, "layers.png");
                    app.tools.switch(&mut app.ed, Mode::Edit);
                    app.ed.select_object(0, false);
                    app.ed.select_object(1, true);
                    app.ed.select_object(2, true);
                    for _ in 0..3 {
                        desk.frame(&mut wide, &mut app);
                    }
                    std::thread::sleep(Duration::from_millis(250));
                    desk.frame(&mut wide, &mut app);
                    snap(&mut wide, "selection.png");
                    let prior = app.ed.page().bubbles.clone();
                    app.ed.style_selection(|st| {
                        st.size = 36;
                        st.italic = Some(true)
                    });
                    assert_eq!(
                        app.ed
                            .page()
                            .bubbles
                            .iter()
                            .filter(|b| b
                                .style
                                .as_ref()
                                .is_some_and(|s| s.size == 36 && s.italic == Some(true)))
                            .count(),
                        3
                    );
                    app.ed.undo(false);
                    assert_eq!(app.ed.page().bubbles, prior);
                    app.ed.select_object(0, false);
                    app.begin_type(None);
                    for _ in 0..3 {
                        desk.frame(&mut wide, &mut app);
                    }
                    desk.input.command = true;
                    desk.input.push_key(Key::Down);
                    desk.frame(&mut wide, &mut app);
                    desk.input.command = false;
                    assert_eq!(app.ed.selected, Some(1));
                    assert!(app.inline.is_some());
                    app.finish_type(false);
                    app.tools.switch(&mut app.ed, Mode::Frames);
                    for _ in 0..3 {
                        desk.frame(&mut wide, &mut app);
                    }
                    for (from, to) in [
                        ((202., 350.), (222., 350.)),
                        ((1042., 450.), (990., 450.)),
                        ((840., 128.), (350., 240.)),
                    ] {
                        desk.input.pointer = Some(from);
                        desk.frame(&mut wide, &mut app);
                        desk.input.down = true;
                        desk.input.pressed = true;
                        desk.frame(&mut wide, &mut app);
                        desk.input.pointer = Some(to);
                        desk.frame(&mut wide, &mut app);
                        desk.input.down = false;
                        desk.input.released = true;
                        desk.frame(&mut wide, &mut app);
                        desk.frame(&mut wide, &mut app);
                    }
                    snap(&mut wide, "moved.png");
                    let top = app.ed.page().bubbles.last().unwrap().id.clone();
                    desk.input.pointer = Some((357., 278.));
                    desk.frame(&mut wide, &mut app);
                    desk.input.down = true;
                    desk.input.pressed = true;
                    desk.frame(&mut wide, &mut app);
                    desk.input.down = false;
                    desk.input.released = true;
                    desk.frame(&mut wide, &mut app);
                    desk.frame(&mut wide, &mut app);
                    snap(&mut wide, "dialogue-layers.png");
                    desk.input.pointer = Some((305., 311.));
                    desk.frame(&mut wide, &mut app);
                    desk.input.down = true;
                    desk.input.pressed = true;
                    desk.frame(&mut wide, &mut app);
                    desk.input.pointer = Some((300., 381.));
                    desk.frame(&mut wide, &mut app);
                    desk.input.down = false;
                    desk.input.released = true;
                    desk.frame(&mut wide, &mut app);
                    assert_eq!(app.ed.page().stack.iter().rev().nth(2), Some(&top));
                    app.ed.undo(false);
                    assert_eq!(app.ed.view.rail, 222.);
                    assert_eq!(app.studio.prefs.sidebar, Some(450.));
                    assert!(app.studio.prefs.layer_pos.is_some());
                    app.dock.open = false;
                    app.studio.prefs.rail = None;
                    app.studio.prefs.sidebar = None;
                    app.studio.prefs.columns = Some(5);
                    app.ed.navigate(Action::Grid);
                    for _ in 0..4 {
                        desk.frame(&mut wide, &mut app);
                    }
                    assert_eq!(app.ed.view.capacity(), 20);
                    for start in [0, 20, 40, 20, 0] {
                        app.ed.view.grid_start = start;
                        let ready = |app: &Window| {
                            (start..start + 20).all(|i| app.cache.get(i, true).is_some())
                        };
                        for _ in 0..220 {
                            desk.frame(&mut wide, &mut app);
                            if ready(&app) {
                                break;
                            }
                            std::thread::sleep(Duration::from_millis(8));
                        }
                        assert!(ready(&app), "missing thumbnail in group {start}");
                        desk.frame(&mut wide, &mut app);
                    }
                    snap(&mut wide, "grid.png");
                    app.ed.navigate(Action::Grid);
                    app.studio.prefs.columns = None;
                    for _ in 0..3 {
                        desk.frame(&mut wide, &mut app);
                    }
                    app.show_overview();
                    for _ in 0..12 {
                        desk.frame(&mut wide, &mut app);
                    }
                    snap(&mut wide, "overview.png");
                    assert!(!app.ed.view.visible_pages.is_empty());
                    desk.input.push_key(Key::Escape);
                    desk.frame(&mut wide, &mut app);
                    assert!(!app.overview.open);
                    app.ed.navigate(Action::Zoom(2.));
                    app.ed.view.pan = (32., 55.);
                    desk.input.push_key(Key::Down);
                    desk.frame(&mut wide, &mut app);
                    assert_eq!(app.ed.view.zoom, 1.);
                    desk.input.push_key(Key::Up);
                    desk.frame(&mut wide, &mut app);
                    assert_eq!(app.ed.view.zoom, 2.);
                    assert_eq!(app.ed.view.pan, (32., 55.));
                    app.ed.navigate(Action::Fit);
                    app.test_browser(&mut desk, &mut wide);
                    let previous = app.ed.view.index;
                    for (down, pressed, released) in [
                        (false, false, false),
                        (true, true, false),
                        (false, false, true),
                    ] {
                        desk.input.pointer = Some((63., 73.));
                        desk.input.down = down;
                        desk.input.pressed = pressed;
                        desk.input.released = released;
                        desk.frame(&mut wide, &mut app);
                    }
                    assert!(app.dock.jump.is_some());
                    desk.frame(&mut wide, &mut app);
                    desk.input.text.push_str("38");
                    desk.frame(&mut wide, &mut app);
                    desk.input.push_key(Key::Enter);
                    desk.frame(&mut wide, &mut app);
                    assert_eq!(app.ed.view.index, 37, "page field should navigate on Enter");
                    app.ed.navigate(Action::Goto(previous));
                    for _ in 0..3 {
                        desk.frame(&mut wide, &mut app);
                    }
                    let rail = app.ed.view.rail;
                    for (y, down, pressed) in [
                        (116., true, true),
                        (890., true, false),
                        (890., false, false),
                    ] {
                        desk.input.pointer = Some((rail - 7., y));
                        desk.input.down = down;
                        desk.input.pressed = pressed;
                        desk.input.released = !down;
                        desk.frame(&mut wide, &mut app);
                    }
                    assert_eq!(app.ed.view.first_row(60), 60 - app.ed.view.rows);
                    assert_eq!(app.ed.view.index, previous);
                    app.ed.view.rail_start = None;
                    desk.input.pointer = None;
                    desk.frame(&mut wide, &mut app);
                    let mut saved = app.ed.page().artist.clone().unwrap();
                    for (title, file) in [
                        ("雪国 · 朱红", "snow.png"),
                        ("冬日车站", "station.png"),
                        ("墨线分镜", "whole.png"),
                    ] {
                        use base64::Engine;
                        saved.name = title.into();
                        let pic = atelier_native_lab::media::cover(&dir.join("assets").join(file))
                            .unwrap();
                        app.studio.prefs.covers.insert(
                            title.into(),
                            base64::engine::general_purpose::STANDARD.encode(pic),
                        );
                        app.studio.prefs.artists.push(saved.clone());
                    }
                    app.studio.prefs.default_artist = Some("雪国 · 朱红".into());
                    app.studio.section = Section::Styles;
                    for _ in 0..3 {
                        desk.frame(&mut wide, &mut app);
                    }
                    snap(&mut wide, "artists.png");
                    desk.input.pointer = Some((1210., 125.));
                    desk.input.down = true;
                    desk.input.pressed = true;
                    desk.frame(&mut wide, &mut app);
                    desk.input.down = false;
                    desk.input.released = true;
                    for _ in 0..7 {
                        desk.frame(&mut wide, &mut app);
                        std::thread::sleep(Duration::from_millis(26));
                    }
                    snap(&mut wide, "picker.png");
                    desk.input.push_key(Key::Down);
                    desk.frame(&mut wide, &mut app);
                    assert_eq!(app.studio.artist_cursor, Some(1));
                    desk.input.push_key(Key::Enter);
                    desk.frame(&mut wide, &mut app);
                    assert_eq!(app.ed.page().artist.as_ref().unwrap().name, "冬日车站");
                    app.ed.undo(false);
                    desk = cpui::Context::new(appearance::palette(false));
                    for _ in 0..3 {
                        desk.frame(&mut wide, &mut app);
                    }
                    desk.input.pointer = Some((1210., 125.));
                    desk.input.down = true;
                    desk.input.pressed = true;
                    desk.frame(&mut wide, &mut app);
                    desk.input.down = false;
                    desk.input.released = true;
                    for _ in 0..7 {
                        desk.frame(&mut wide, &mut app);
                        std::thread::sleep(Duration::from_millis(25));
                    }
                    desk.input.pointer = Some((1240., 315.));
                    desk.input.down = true;
                    desk.input.pressed = true;
                    desk.frame(&mut wide, &mut app);
                    desk.input.down = false;
                    desk.input.released = true;
                    desk.frame(&mut wide, &mut app);
                    assert_eq!(app.ed.page().artist.as_ref().unwrap().name, "冬日车站");
                    app.ed.undo(false);
                    desk = cpui::Context::new(appearance::palette(false));
                    app.studio.section = Section::Main;
                    let here = app.ed.view.index;
                    let whole = app
                        .ed
                        .source
                        .book
                        .pages
                        .iter()
                        .position(|p| p.whole && !p.panels.is_empty())
                        .unwrap();
                    app.ed.navigate(Action::Goto(whole));
                    app.ed.change(|p| p.guide = Some(0.45));
                    app.tools.guide_mode = 1;
                    desk.frame(&mut wide, &mut app);
                    let page = app.ed.page();
                    let spec = spec::preview(page, app.ed.panel().unwrap()).unwrap();
                    let expected =
                        atelier_native_lab::guide(page, spec.width, spec.height).unwrap();
                    assert_eq!(
                        app.tools
                            .guide_layer
                            .as_ref()
                            .unwrap()
                            .3
                            .encode_png()
                            .unwrap(),
                        expected
                    );
                    app.tools.guide_mode = 2;
                    for _ in 0..18 {
                        desk.frame(&mut wide, &mut app);
                        std::thread::sleep(Duration::from_millis(12));
                    }
                    snap(&mut wide, "guide.png");
                    app.tools.guide_mode = 0;
                    app.ed.undo(false);
                    app.ed.navigate(Action::Goto(here));
                    desk.input.push_shortcut(Shortcut::command('p').shift());
                    for _ in 0..7 {
                        desk.frame(&mut wide, &mut app);
                        std::thread::sleep(Duration::from_millis(25));
                    }
                    snap(&mut wide, "commands.png");
                    desk = cpui::Context::new(appearance::palette(false));
                    app.studio.section = Section::Batch;
                    app.studio.toggle_page(app.ed.page());
                    for _ in 0..38 {
                        desk.frame(&mut wide, &mut app);
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    assert!(app.ed.view.overview);
                    app.studio.check_batch_search(&app.ed);
                    snap(&mut wide, "batch.png");
                    app.studio.toggle_page(app.ed.page());
                    app.studio.preview_queue(&app.ed);
                    for _ in 0..3 {
                        desk.frame(&mut wide, &mut app);
                    }
                    snap(&mut wide, "jobs.png");
                    assert_eq!(
                        app.ed.view.job_states.get(&app.ed.page().id).map(|v| v.0),
                        Some("待确认")
                    );
                    app.studio.clear_preview();
                    app.studio.section = Section::Settings;
                    for _ in 0..8 {
                        desk.frame(&mut wide, &mut app);
                        std::thread::sleep(Duration::from_millis(30));
                    }
                    snap(&mut wide, "settings.png");
                    for (idx, name) in [
                        (1, "general.png"),
                        (5, "layout.png"),
                        (6, "presets.png"),
                        (4, "shortcuts.png"),
                    ] {
                        app.studio.options = idx;
                        for _ in 0..4 {
                            desk.frame(&mut wide, &mut app);
                        }
                        snap(&mut wide, name);
                    }
                    let original = app.ed.page().panels.len();
                    desk.input.push_shortcut(Shortcut::command('d'));
                    desk.frame(&mut wide, &mut app);
                    assert_eq!(original, app.ed.page().panels.len());
                    desk = cpui::Context::new(appearance::palette(false));
                    for _ in 0..3 {
                        desk.frame(&mut wide, &mut app);
                    }
                    let mut compact = cpui::Offscreen::new(1020., 670., 1.).unwrap();
                    let mut small = cpui::Context::new(appearance::palette(false));
                    for _ in 0..3 {
                        small.frame(&mut compact, &mut app);
                    }
                    snap(&mut compact, "compact.png");
                    app.tools.switch(&mut app.ed, Mode::Edit);
                    app.ed.select_object(0, false);
                    for _ in 0..4 {
                        small.frame(&mut compact, &mut app);
                    }
                    snap(&mut compact, "type-small.png");
                    app.tools.switch(&mut app.ed, Mode::Frames);
                    for _ in 0..4 {
                        desk.frame(&mut wide, &mut app);
                    }
                    for (x, mode) in [(1380., Mode::Edit), (1230., Mode::Frames)] {
                        desk.input.pointer = Some((x, 73.));
                        desk.input.down = true;
                        desk.input.pressed = true;
                        desk.frame(&mut wide, &mut app);
                        desk.input.down = false;
                        desk.input.released = true;
                        desk.frame(&mut wide, &mut app);
                        assert!(app.tools.mode == mode, "tab at {x}");
                    }
                }
            }
            ctx.frame(&mut screen, &mut app);
        }
        let file = dir
            .join("assets")
            .join(app.ed.page().panels.last().unwrap().image.as_ref().unwrap());
        app.ed.import(&file).unwrap();
        for _ in 0..24 {
            ctx.frame(&mut screen, &mut app);
            std::thread::sleep(Duration::from_millis(10));
        }
        if let Ok(path) = std::env::var("ATELIER_LAB_SNAPSHOT") {
            let snap = screen.snapshot();
            let pixels = snap
                .pixels
                .iter()
                .flat_map(|v| [(*v >> 16) as u8, (*v >> 8) as u8, *v as u8, 255])
                .collect();
            atelier_native_lab::RgbaImage::from_raw(snap.width, snap.height, pixels)
                .unwrap()
                .save(Path::new(&path).with_file_name("frames.png"))
                .unwrap();
        }
        for (y, down, press) in [
            (779., true, true),
            (730., true, false),
            (730., false, false),
        ] {
            ctx.input.pointer = Some((1024., y));
            ctx.input.down = down;
            ctx.input.pressed = press;
            ctx.input.released = !down;
            ctx.frame(&mut screen, &mut app);
        }
        assert_eq!(app.studio.prefs.picks, Some(185.));
        for _ in 0..3 {
            ctx.frame(&mut screen, &mut app);
        }
        snap(&mut screen, "candidates.png");
        let num = app.ed.generation;
        ctx.input.pointer = app.tools.candidate_point;
        ctx.input.down = true;
        ctx.input.pressed = true;
        ctx.frame(&mut screen, &mut app);
        ctx.input.down = false;
        ctx.input.released = true;
        ctx.frame(&mut screen, &mut app);
        assert!(app.ed.generation > num, "candidate click");
        app.tools.scene_open = true;
        app.tools.negatives[1] = true;
        for _ in 0..4 {
            ctx.frame(&mut screen, &mut app);
        }
        snap(&mut screen, "scene.png");
        app.tools.negatives = [true; 4];
        app.tools.composite = true;
        ctx.input.pointer = Some((852., 355.));
        for _ in 0..4 {
            ctx.frame(&mut screen, &mut app);
        }
        for _ in 0..4 {
            ctx.input.scroll = 300.;
            ctx.frame(&mut screen, &mut app);
        }
        for _ in 0..12 {
            ctx.frame(&mut screen, &mut app);
            std::thread::sleep(Duration::from_millis(15));
        }
        snap(&mut screen, "pinned.png");
        assert!(
            app.studio.prompt_pin,
            "prompt should remain visible on scroll"
        );
        ctx.input.pointer = Some((1001., 112.));
        ctx.input.down = true;
        ctx.input.pressed = true;
        ctx.frame(&mut screen, &mut app);
        ctx.input.down = false;
        ctx.input.released = true;
        for _ in 0..6 {
            ctx.frame(&mut screen, &mut app);
        }
        assert!(!app.studio.prompt_pin && app.input, "pin returns to prompt");
        let original = app.ed.panel().unwrap().prompt.clone();
        app.studio.hints[1].test_options();
        ctx.input.push_key(Key::Down);
        ctx.frame(&mut screen, &mut app);
        ctx.frame(&mut screen, &mut app);
        snap(&mut screen, "completion.png");
        ctx.input.push_key(Key::Enter);
        for _ in 0..3 {
            ctx.frame(&mut screen, &mut app);
        }
        assert!(
            app.ed.panel().unwrap().prompt.contains("station clock"),
            "keyboard completion"
        );
        assert!(!app.overview.open);
        app.ed.panel_prompt(false, original);
        app.field_epoch += 1;
        ctx.frame(&mut screen, &mut app);
        let f = app.ed.panel().unwrap();
        let mut g = spec::preview(app.ed.page(), f).unwrap();
        g.seed = 280014;
        let before = f.clone();
        app.tools.take_detail = Some((app.ed.page().id.clone(), f.id.clone(), g));
        app.tools.show_take = true;
        for _ in 0..8 {
            ctx.frame(&mut screen, &mut app);
            std::thread::sleep(Duration::from_millis(24));
        }
        assert!(app.tools.take_detail.is_some());
        snap(&mut screen, "take-info.png");
        ctx.input.push_key(Key::Escape);
        ctx.frame(&mut screen, &mut app);
        assert_eq!(app.ed.panel(), Some(&before));
        app.tools.negatives = [false; 4];
        app.tools.composite = false;
        ctx = cpui::Context::new(appearance::palette(false));
        app.tools.scene_open = false;
        app.tools.negatives[1] = false;
        let actors = app.ed.page().panels[app.ed.view.active].anchors.clone();
        app.studio.add_role(&mut app.ed, spec::recipe());
        assert_eq!(app.studio.role, actors.len());
        assert_eq!(
            app.ed.page().panels[app.ed.view.active].anchors.len(),
            actors.len() + 1
        );
        app.tools.hide_markers = true;
        assert!(app.tools.anchors(&app.ed).is_empty());
        app.tools.hide_markers = false;
        app.ed.undo(false);
        assert_eq!(app.ed.page().panels[app.ed.view.active].anchors, actors);
        app.studio.role = 0;
        for _ in 0..4 {
            ctx.frame(&mut screen, &mut app);
        }
        let r = app.tools.frame_bounds(&app.ed).unwrap();
        let old = app.ed.panel().unwrap().rect;
        ctx.input.pointer = Some((r.0 + 45., r.1 + 45.));
        ctx.input.down = true;
        ctx.input.pressed = true;
        ctx.frame(&mut screen, &mut app);
        ctx.input.pointer = Some((r.0 + 60., r.1 + 60.));
        for _ in 0..120 {
            ctx.frame(&mut screen, &mut app);
            if app.tools.preview.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(8));
        }
        assert!(app.tools.preview.is_some(), "live frame preview");
        assert_eq!(app.ed.panel().unwrap().rect, old);
        snap(&mut screen, "drag.png");
        ctx.input.down = false;
        ctx.input.released = true;
        ctx.frame(&mut screen, &mut app);
        assert_ne!(app.ed.panel().unwrap().rect, old);
        app.ed.undo(false);
        assert_eq!(app.ed.panel().unwrap().rect, old);
        app.ed.undo(true);
        app.tools.mode = Mode::Mask;
        app.ed.mask_mode = true;
        ctx.input.pointer = Some((510., 360.));
        ctx.input.pressed = true;
        ctx.input.down = true;
        ctx.frame(&mut screen, &mut app);
        ctx.input.pointer = Some((580., 401.));
        ctx.frame(&mut screen, &mut app);
        ctx.input.down = false;
        ctx.input.released = true;
        ctx.frame(&mut screen, &mut app);
        assert_eq!(app.ed.page().mask.len(), 1);
        assert!(app.ed.page().mask[0].points.len() > 1);
        drop(app);
        let mut reopened = Editor::open(dir).unwrap();
        assert!(
            reopened
                .page()
                .bubbles
                .last()
                .unwrap()
                .text
                .contains("一起走吧")
        );
        reopened.add();
        reopened.navigate(Action::Move(1));
        reopened.add();
        reopened.undo(false);
        assert!(reopened.dirty());
        reopened.navigate(Action::Move(-1));
        reopened.undo(false);
        assert!(!reopened.dirty());
        exercise_workflow(&mut reopened);
        let mut page = reopened.page().clone();
        page.title.push_str(" 远端");
        manga_core::Project::open(dir, true)
            .unwrap()
            .save_draft(manga_core::Patch {
                base_revision: reopened.revision,
                message: "external".into(),
                operations: vec![manga_core::Operation::ReplacePage { page }],
            })
            .unwrap();
        reopened.add();
        assert!(!reopened.save());
        assert!(reopened.dirty());
    }
}
