use super::*;

#[derive(Default)]
pub(super) struct Dock {
    pub open: bool,
    split: Option<bool>,
    drag: Option<(f32, f32)>,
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
            return;
        }
        let ed = &mut self.ed;
        let page = ed.page();
        let mut ids = if page.whole {
            vec![]
        } else {
            page.stack.clone()
        };
        for id in page
            .panels
            .iter()
            .filter(|_| !page.whole)
            .map(|v| &v.id)
            .chain(page.bubbles.iter().map(|v| &v.id))
        {
            if !ids.contains(id) {
                ids.push(id.clone())
            }
        }
        let width = 270.;
        let height = (56. + ids.len() as f32 * 35.).clamp(95., (h - 118.).clamp(95., 440.));
        let (mut x, mut y) = self
            .studio
            .prefs
            .layer_pos
            .unwrap_or((w - side - width - 12., 108.));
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
                            .button(format!("图层    ·    {}", ids.len()))
                            .icon(Icon::Layers)
                            .ghost()
                            .w_fill()
                            .response();
                        if title.hovered() {
                            ui.set_cursor(cpui::CursorIcon::Move)
                        }
                        if title.pressed()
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
                    ui.scroll().w_fill().h_fill().gap(3).children(|ui| {
                        for (k, id) in ids.iter().enumerate().rev() {
                            let page = ed.page();
                            let bubble = page.bubbles.iter().position(|v| v.id == *id);
                            let frame = page.panels.iter().position(|v| v.id == *id);
                            let (icon, label, active, hidden, locked) = if let Some(i) = bubble {
                                let b = &page.bubbles[i];
                                let (icon, label) = if b.sticker.is_some() {
                                    (Icon::Image, "贴图".to_owned())
                                } else {
                                    (
                                        if b.style
                                            .as_ref()
                                            .is_some_and(|s| s.shape == manga_core::Shape::Text)
                                        {
                                            Icon::Type
                                        } else {
                                            Icon::Callout
                                        },
                                        b.text
                                            .chars()
                                            .take(8)
                                            .collect::<String>()
                                            .replace(['\r', '\n'], " "),
                                    )
                                };
                                (icon, label, ed.selected == Some(i), b.hidden, b.locked)
                            } else if let Some(i) = frame {
                                (
                                    Icon::Film,
                                    format!("画格 {}", i + 1),
                                    ed.selected.is_none() && ed.view.active == i,
                                    false,
                                    false,
                                )
                            } else {
                                continue;
                            };
                            let page_id = page.id.clone();
                            ui.key(id, |ui| {
                                ui.row()
                                    .w_fill()
                                    .h(32)
                                    .items_center()
                                    .gap(1)
                                    .rounded_md()
                                    .bg(if active { selected } else { bg })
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
                                                    ed.selected = ed
                                                        .page()
                                                        .bubbles
                                                        .iter()
                                                        .position(|v| ed.group.contains(&v.id));
                                                }
                                                self.field_epoch += 1;
                                            }
                                        }
                                        let r = ui
                                            .button(&label)
                                            .icon(icon)
                                            .icon_size(15)
                                            .small()
                                            .ghost()
                                            .w_fill()
                                            .response();
                                        ui.drag_source(&r, || Layer(page_id.clone(), id.clone()));
                                        if r.clicked() && !hidden && !locked {
                                            self.studio.section = Section::Main;
                                            if let Some(i) = bubble {
                                                self.tools.switch(ed, Mode::Edit);
                                                ed.select_object(i, ui.input().shift)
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
                                            && let Some(old) = ids.iter().position(|v| v == &from)
                                        {
                                            dest = Some((old, k))
                                        }
                                        if let Some(i) = bubble {
                                            if mini(
                                                ui,
                                                if hidden { "显示" } else { "隐藏" },
                                                if hidden { Icon::EyeOff } else { Icon::Eye },
                                                false,
                                            ) {
                                                ed.selected = None;
                                                ed.change(|p| p.bubbles[i].hidden = !hidden)
                                            }
                                            if mini(
                                                ui,
                                                if locked { "解锁" } else { "锁定" },
                                                if locked { Icon::Lock } else { Icon::Unlock },
                                                false,
                                            ) {
                                                ed.selected = None;
                                                ed.change(|p| p.bubbles[i].locked = !locked)
                                            }
                                        }
                                        if mini(ui, "上移", Icon::ChevronUp, k + 1 >= ids.len()) {
                                            dest = Some((k, k + 1))
                                        }
                                        if mini(ui, "下移", Icon::ChevronDown, k == 0) {
                                            dest = Some((k, k - 1))
                                        }
                                        if let Some((old, new)) = dest {
                                            if ed.page().whole {
                                                let chosen = ed
                                                    .selected
                                                    .map(|n| ed.page().bubbles[n].id.clone());
                                                ed.change(|p| {
                                                    let row = p.bubbles.remove(old);
                                                    p.bubbles.insert(new, row);
                                                });
                                                ed.selected = chosen.and_then(|id| {
                                                    ed.page()
                                                        .bubbles
                                                        .iter()
                                                        .position(|b| b.id == id)
                                                });
                                                return;
                                            }
                                            ed.change(|p| {
                                                p.stack = ids.clone();
                                                let layer = p.stack.remove(old);
                                                p.stack.insert(new, layer);
                                            });
                                        }
                                    });
                            });
                        }
                    });
                });
        });
        ui.drag_preview(|ui| {
            if let Some(Layer(_, id)) = ui.drag_payload::<Layer>()
                && let Some(k) = ids.iter().position(|s| s == id)
            {
                ui.text(format!("图层 {}", k + 1));
            }
        });
    }
}
