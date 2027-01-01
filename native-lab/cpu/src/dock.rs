use super::*;

#[derive(Default)]
pub(super) struct Dock {
    pub open: bool,
    filter: Option<usize>,
    last_class: usize,
    pub(super) jump: Option<String>,
    pub images: std::collections::HashMap<String, cpui::Bitmap>,
    followed: Option<(String, String, usize)>,
    split: Option<bool>,
    drag: Option<(f32, f32)>,
    resize: Option<(f32, f32)>,
}
struct Layer(String, String);

impl Window {
    pub(super) fn docking(&mut self, ui: &mut Ui<'_>, side: f32) {
        let (w, h) = ui.window_size();
        for (left, x) in [(true, self.ed.view.rail), (false, w - side)] {
            ui.key(("split", left), |ui| {
                ui.overlay(cpui::Place::At(x - 4., 94.))
                    .w(8)
                    .h(h - 94.)
                    .gap(0)
                    .p(0)
                    .children(|ui| {
                        let grip = ui
                            .custom_area(81, Sizing::FILL, Sizing::FILL)
                            .opaque()
                            .response();
                        if grip.hovered() || self.dock.split == Some(left) {
                            ui.set_cursor(cpui::CursorIcon::ResizeHorizontal);
                        }
                        if grip.double_clicked() {
                            if left {
                                self.studio.prefs.rail = None
                            } else {
                                self.studio.prefs.sidebar = None
                            }
                            self.dock.split = None;
                            self.studio.save_settings();
                            ui.request_repaint();
                        } else if grip.pressed() && ui.input().pressed {
                            self.dock.split = Some(left)
                        }
                    });
            });
        }
        if let Some(left) = self.dock.split {
            if let Some((x, _)) = ui.pointer() {
                if left {
                    self.studio.prefs.rail = Some(x.round().clamp(108., 300.))
                } else {
                    self.studio.prefs.sidebar = Some((w - x).round().clamp(304., 520.))
                }
            }
            if !ui.input().down {
                self.dock.split = None;
                self.studio.save_settings()
            }
            ui.request_repaint();
        }
        if !self.dock.open || self.ed.view.overview {
            self.dock.drag = None;
            self.dock.resize = None;
            self.dock.followed = None;
            self.dock.filter = None;
            return;
        }
        let ed = &mut self.ed;
        let page = ed.page();
        let ids: Vec<_> = atelier_native_lab::letters::stack(page)
            .into_iter()
            .map(str::to_owned)
            .collect();
        let mut edit_text = false;
        let mut follow = None;
        let class = |id: &str| match page.bubbles.iter().find(|b| b.id == id) {
            None => 1,
            Some(b) if b.sticker.is_some() => 3,
            Some(_) => 2,
        };
        let default = if let Some(b) = ed.selected.and_then(|i| page.bubbles.get(i)) {
            class(&b.id)
        } else if page.whole {
            0
        } else {
            1
        };
        if self.dock.last_class != default && self.dock.filter != Some(0) {
            self.dock.filter = None;
        }
        self.dock.last_class = default;
        let current = self.dock.filter.unwrap_or(default);
        let count = ids
            .iter()
            .filter(|id| current == 0 || class(id) == current)
            .count();
        let natural = (322., (132. + count as f32 * 35.).clamp(232., 515.));
        let (mut width, mut height) = self.studio.prefs.layer_size.unwrap_or(natural);
        width = width.clamp(300., w.max(300.));
        height = height.clamp(210., (h - 52.).max(210.));
        let (mut x, mut y) = self
            .studio
            .prefs
            .layer_pos
            .unwrap_or((w - side - width - 12., 108.));
        if let Some((dx, dy)) = self.dock.resize {
            if let Some((cx, cy)) = ui.pointer() {
                width = (cx - x + dx).clamp(300., (w - x).max(300.));
                height = (cy - y + dy).clamp(136., (h - y).max(136.));
                self.studio.prefs.layer_size = Some((width, height));
            }
            if !ui.input().down {
                self.dock.resize = None;
                self.studio.save_settings();
            }
            ui.request_repaint();
        }
        if let Some((dx, dy)) = self.dock.drag
            && let Some((px, py)) = ui.pointer()
        {
            x = px - dx;
            y = py - dy;
        }
        x = x.clamp(0., (w - width).max(0.));
        y = y.clamp(52., (h - height).max(52.));
        if self.dock.drag.is_some() {
            self.studio.prefs.layer_pos = Some((x, y));
            if !ui.input().down {
                self.dock.drag = None;
                self.studio.save_settings()
            }
        }
        let bg = ui.theme().surface;
        let selected = Color::hex(if ed.view.dark { 0x214264 } else { 0xdceaff });
        ui.key("layers-float", |ui| {
            ui.overlay(cpui::Place::At(x, y))
                .w(width)
                .h(height)
                .p(7)
                .gap(4)
                .bg(bg)
                .rounded_md()
                .bordered()
                .children(|ui| {
                    ui.row().w_fill().items_center().gap(4).children(|ui| {
                        let title = ui
                            .button("图层")
                            .icon(Icon::Layers)
                            .ghost()
                            .w_fill()
                            .response();
                        if title.hovered() {
                            ui.set_cursor(cpui::CursorIcon::Move)
                        }
                        if title.double_clicked() {
                            self.studio.prefs.layer_size = None;
                            self.studio.prefs.layer_pos = None;
                            self.dock.drag = None;
                            self.studio.save_settings();
                        } else if title.pressed()
                            && ui.input().pressed
                            && let Some((px, py)) = ui.pointer()
                        {
                            self.dock.drag = Some((px - x, py - y))
                        }
                        if !ed.group.is_empty()
                            && ui
                                .button(format!("取消多选 {}", ed.group.len()))
                                .small()
                                .clicked()
                        {
                            ed.group.clear();
                        }
                        if mini(ui, "关闭", Icon::Close, false) {
                            self.dock.open = false;
                        }
                    });
                    let class = |id: &str| match ed.page().bubbles.iter().find(|b| b.id == id) {
                        None => 1,
                        Some(b) if b.sticker.is_some() => 3,
                        Some(_) => 2,
                    };

                    let filter = self.dock.filter.get_or_insert(default);
                    ui.segmented(filter).small().w_fill().children(|g| {
                        for (i, name) in ["全部", "画格", "文字", "贴图"].iter().enumerate()
                        {
                            let n = ids.iter().filter(|id| i == 0 || class(id) == i).count();
                            g.item(i, format!("{name} {n}"));
                        }
                    });
                    let shown: Vec<_> = ids
                        .iter()
                        .enumerate()
                        .rev()
                        .filter(|(_, id)| *filter == 0 || class(id) == *filter)
                        .map(|(k, _)| k)
                        .collect();
                    if shown.is_empty() {
                        ui.text("此页没有这类图层").muted();
                    }
                    let (_, area) =
                        ui.scroll()
                            .w_fill()
                            .h_fill()
                            .gap(3)
                            .children_with_response(|ui| {
                                for (row, &k) in shown.iter().enumerate() {
                                    let id = &ids[k];
                                    let page = ed.page();
                                    let bubble = page.bubbles.iter().position(|v| v.id == *id);
                                    let frame = page.panels.iter().position(|v| v.id == *id);
                                    let (icon, label, active, hidden, locked) = if let Some(i) =
                                        bubble
                                    {
                                        let b = &page.bubbles[i];
                                        let (icon, label) = if b.sticker.is_some() {
                                            (Icon::Image, "贴图".to_owned())
                                        } else {
                                            (
                                                if b.style.as_ref().is_some_and(|s| {
                                                    s.shape == manga_core::Shape::Text
                                                }) {
                                                    Icon::Type
                                                } else {
                                                    Icon::Callout
                                                },
                                                {
                                                    let text = b
                                                        .text
                                                        .split_whitespace()
                                                        .collect::<Vec<_>>()
                                                        .join(" ");
                                                    let n = ((width - 216.) / 14.).floor().max(4.)
                                                        as usize;
                                                    if text.is_empty() {
                                                        "空白".into()
                                                    } else if text.chars().count() > n {
                                                        format!(
                                                            "{}…",
                                                            text.chars()
                                                                .take(n - 1)
                                                                .collect::<String>()
                                                        )
                                                    } else {
                                                        text
                                                    }
                                                },
                                            )
                                        };
                                        (icon, label, ed.selected == Some(i), b.hidden, b.locked)
                                    } else if let Some(i) = frame {
                                        (
                                            Icon::Film,
                                            format!("画格 {}", i + 1),
                                            self.tools.mode == Mode::Frames
                                                && ed.selected.is_none()
                                                && ed.view.active == i,
                                            false,
                                            false,
                                        )
                                    } else {
                                        continue;
                                    };
                                    if active {
                                        follow = Some((page.id.clone(), id.clone(), row));
                                    }
                                    let asset = if let Some(i) = bubble {
                                        page.bubbles[i].sticker.as_ref().map(|n| (n, None))
                                    } else {
                                        frame.and_then(|i| {
                                            page.panels[i]
                                                .image
                                                .as_ref()
                                                .map(|n| (n, page.panels[i].crop))
                                        })
                                    };
                                    let thumb = asset.and_then(|(name, crop)| {
                                        let key = format!("{name}:{crop:?}");
                                        if self.dock.images.len() < 48
                                            && !self.dock.images.contains_key(&key)
                                            && let Some(img) =
                                                atelier_native_lab::thumbnail(&ed.root, name, crop)
                                            && let Some(bitmap) = cpui::Bitmap::from_rgba(
                                                img.width(),
                                                img.height(),
                                                img.into_raw(),
                                            )
                                        {
                                            self.dock.images.insert(key.clone(), bitmap);
                                        }
                                        self.dock.images.get(&key)
                                    });
                                    let thumb = thumb.or_else(|| {
                                        let b = &page.bubbles[bubble?];
                                        if b.sticker.is_some() {
                                            return None;
                                        }
                                        let shape = b.style.as_ref().map_or_else(
                                            || default_style().shape,
                                            |v| v.shape.clone(),
                                        );
                                        self.shapes
                                            .iter()
                                            .find(|(v, _)| *v == shape)
                                            .map(|(_, img)| img)
                                    });
                                    let full = bubble
                                        .map(|i| page.bubbles[i].text.clone())
                                        .unwrap_or_default();
                                    let page_id = page.id.clone();
                                    ui.key(id, |ui| {
                                        ui.row()
                                            .w_fill()
                                            .h(32)
                                            .items_center()
                                            .gap(1)
                                            .rounded_md()
                                            .bg(if active || ed.group.contains(id) {
                                                selected
                                            } else {
                                                bg
                                            })
                                            .children(|ui| {
                                                if let Some(i) = bubble {
                                                    let mut chosen = ed.group.contains(id);
                                                    if ui
                                                        .checkbox(&mut chosen, "")
                                                        .disabled(hidden || locked)
                                                        .changed()
                                                    {
                                                        self.studio.section = Section::Main;
                                                        self.tools.switch(ed, Mode::Edit);
                                                        if chosen {
                                                            ed.group.insert(id.clone());
                                                            ed.selected = Some(i)
                                                        } else {
                                                            ed.group.remove(id);
                                                            ed.selected =
                                                                ed.page().bubbles.iter().position(
                                                                    |v| ed.group.contains(&v.id),
                                                                );
                                                        }
                                                        self.field_epoch += 1;
                                                    }
                                                } else {
                                                    ui.text(format!(
                                                        "{:02}",
                                                        frame.unwrap_or_default() + 1
                                                    ))
                                                    .muted()
                                                    .text_size(11)
                                                    .w(26);
                                                }
                                                let button = ui.button(&label);
                                                let r = if let Some(img) = thumb {
                                                    button.icon(img).icon_size(28)
                                                } else {
                                                    button.icon(icon).icon_size(15)
                                                }
                                                .small()
                                                .ghost()
                                                .w_fill()
                                                .response();
                                                if !full.is_empty() && full != label {
                                                    ui.tooltip(&r, &full);
                                                }
                                                ui.drag_source(&r, || {
                                                    Layer(page_id.clone(), id.clone())
                                                });
                                                if r.clicked() && !hidden && !locked {
                                                    self.studio.section = Section::Main;
                                                    if let Some(i) = bubble {
                                                        self.tools.switch(ed, Mode::Edit);
                                                        ed.select_object(i, ui.input().shift);
                                                        edit_text = r.double_clicked()
                                                            && !ui.input().shift
                                                            && ed.page().bubbles[i]
                                                                .sticker
                                                                .is_none();
                                                    } else if let Some(i) = frame {
                                                        self.tools.switch(ed, Mode::Frames);
                                                        ed.view.active = i;
                                                    }
                                                    self.field_epoch += 1;
                                                }
                                                let mut target = ui.drop_target::<Layer>(&r);
                                                let mut dest = None;
                                                if let Some(Layer(pid, from)) = target.drop()
                                                    && pid == page_id
                                                    && from != *id
                                                    && let Some(old) =
                                                        ids.iter().position(|v| v == &from)
                                                {
                                                    dest = Some((old, k))
                                                }
                                                if let Some(i) = bubble {
                                                    if mini(
                                                        ui,
                                                        if hidden { "显示" } else { "隐藏" },
                                                        if hidden {
                                                            Icon::EyeOff
                                                        } else {
                                                            Icon::Eye
                                                        },
                                                        false,
                                                    ) {
                                                        ed.layer_flag(i, false)
                                                    }
                                                    if mini(
                                                        ui,
                                                        if locked { "解锁" } else { "锁定" },
                                                        if locked {
                                                            Icon::Lock
                                                        } else {
                                                            Icon::Unlock
                                                        },
                                                        false,
                                                    ) {
                                                        ed.layer_flag(i, true)
                                                    }
                                                } else {
                                                    ui.text("").w(55);
                                                }
                                                if mini(ui, "上移", Icon::ChevronUp, row == 0) {
                                                    dest = Some((k, shown[row - 1]))
                                                }
                                                if mini(
                                                    ui,
                                                    "下移",
                                                    Icon::ChevronDown,
                                                    row + 1 == shown.len(),
                                                ) {
                                                    dest = Some((k, shown[row + 1]))
                                                }
                                                if let Some((old, new)) = dest {
                                                    ed.place_layer(&ids[old], new);
                                                }
                                            });
                                    });
                                }
                            });
                    if area.rect().h > 1. && self.dock.followed != follow {
                        if let Some((_, _, index)) = &follow {
                            let top = *index as f32 * 35.;
                            let offset = ui.scroll_offset(&area);
                            let h = area.rect().h;
                            if top < offset || top + 32. > offset + h {
                                ui.set_scroll_offset(&area, (top - (h - 32.) * 0.5).max(0.));
                                ui.request_repaint();
                            }
                        }
                        self.dock.followed = follow;
                    }
                    ui.row().w_fill().items_center().gap(3).children(|ui| {
                        let summary = if ed.group.len() > 1 {
                            format!("已选 {} 层", ed.group.len())
                        } else if let Some(b) = ed.selected.and_then(|i| ed.page().bubbles.get(i)) {
                            let style = b.style.clone().unwrap_or_else(default_style);
                            let kind = if b.sticker.is_some() {
                                "贴图"
                            } else if style.horizontal {
                                "横排"
                            } else {
                                "竖排"
                            };
                            format!("{kind}  {} px   {}°", style.size, style.rotation)
                        } else if self.tools.mode == Mode::Frames
                            && !ed.page().whole
                            && ed.panel().is_some()
                        {
                            format!("画格 {}/{}", ed.view.active + 1, ed.page().panels.len())
                        } else {
                            String::new()
                        };
                        ui.text(format!("P{:02}   {summary}", ed.view.index + 1))
                            .muted()
                            .w_fill();
                        let frame = self.tools.mode == Mode::Frames
                            && !ed.page().whole
                            && ed.panel().is_some();
                        let disabled = ed.selected.is_none() && !frame;
                        if mini(ui, "创建副本", Icon::Files, disabled) {
                            if frame {
                                ed.add_frame(true)
                            } else {
                                ed.duplicate()
                            }
                            self.field_epoch += 1;
                        }
                        if mini(ui, "删除所选", Icon::Trash, disabled) {
                            if frame {
                                ed.delete_frame()
                            } else {
                                ed.remove_bubble()
                            }
                            self.field_epoch += 1;
                        }
                        let resize = ui.button("◢").small().ghost().response();
                        ui.tooltip(&resize, "调整图层窗口大小");
                        if resize.pressed()
                            && ui.input().pressed
                            && let Some((cx, cy)) = ui.pointer()
                        {
                            self.studio.prefs.layer_pos = Some((x, y));
                            self.dock.resize = Some((x + width - cx, y + height - cy));
                        }
                    });
                });
        });
        if edit_text {
            self.begin_type(None);
            ui.request_repaint();
        }
        ui.drag_preview(|ui| {
            if let Some(Layer(_, id)) = ui.drag_payload::<Layer>()
                && let Some(k) = ids.iter().position(|s| s == id)
            {
                ui.text(format!("图层 {}", k + 1));
            }
        });
    }
}
