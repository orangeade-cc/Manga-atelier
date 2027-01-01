use super::*;
use manga_core::Shape;

fn position(
    object: Box2,
    clip: Box2,
    tail: Option<(f32, f32)>,
    size: (f32, f32),
    inline: bool,
) -> (f32, f32) {
    let Box2(x, y, w, h) = object;
    let (width, height) = size;
    let left = clip.0 + 6.;
    let top = clip.1 + 6.;
    let right = (clip.0 + clip.2 - width - 6.).max(left);
    let bottom = (clip.1 + clip.3 - height - 6.).max(top);
    let cx = (x + (w - width) / 2.).clamp(left, right);
    let cy = (y + (h - height) / 2.).clamp(top, bottom);
    if inline {
        return (cx, cy);
    }
    for (u, v) in [
        (cx, y - height - 32.),
        (cx, y + h + 16.),
        (x - width - 20., cy),
        (x + w + 32., cy),
        (left, top),
        (right, top),
        (left, bottom),
        (right, bottom),
    ] {
        if u < left || u > right || v < top || v > bottom {
            continue;
        }
        let bounds = Box2(u, v, width, height).expand(14.);
        if tail.is_some_and(|(a, b)| bounds.has(a, b)) {
            continue;
        }
        if [
            (x, y),
            (x + w, y),
            (x + w + 13., y - 13.),
            (x, y + h),
            (x + w, y + h),
        ]
        .iter()
        .any(|(a, b)| bounds.has(*a, *b))
        {
            continue;
        }
        return (u, v);
    }
    (
        left,
        if tail.is_some_and(|(_, ty)| ty < top + height + 15.) {
            bottom
        } else {
            top
        },
    )
}
impl Window {
    pub(super) fn floating(&mut self, ui: &mut Ui<'_>) {
        if self.tools.mode != Mode::Edit
            || self.ed.view.overview
            || self.ed.held()
            || self.studio.section != Section::Main
            || ui.is_dialog_open("preferences")
        {
            self.inline = None;
            return;
        }
        let Some(i) = self.ed.selected else {
            self.inline = None;
            return;
        };
        let Some(b) = self.ed.page().bubbles.get(i).cloned() else {
            return;
        };
        let Some((bounds, tail)) = self.ed.handles() else {
            return;
        };
        let Some((_, clip)) = self.ed.view.paper() else {
            return;
        };
        let key = (self.ed.page().id.clone(), b.id.clone());
        if self.inline.as_ref() != Some(&key) {
            self.inline = None
        }
        if self.ed.group.len() > 1 {
            return;
        }
        let editing = self.inline.is_some();
        let sticker = b.sticker.is_some();
        let width = if editing {
            242.
        } else if sticker {
            146.
        } else {
            236.
        };
        let height = if editing { 124. } else { 38. };
        let (x, y) = position(bounds, clip, tail, (width, height), editing);
        let fill = ui.theme().surface;
        ui.overlay(cpui::Place::At(x, y))
            .w(width)
            .h(height)
            .bg(fill)
            .bordered()
            .rounded_md()
            .p(5)
            .gap(4)
            .children(|ui| {
                if editing {
                    let mut value = b.text.clone();
                    let response = ui.textarea(&mut value).h(79).w_fill().response();
                    ui.focus_on_open(&response);
                    self.input = true;
                    if value != b.text {
                        self.ed.edit(true, |v| v.text = value);
                    }
                    if ui.button("完成").small().w_fill().primary().clicked()
                        || (ui.input().command && ui.key_pressed(Key::Enter))
                    {
                        self.inline = None;
                        self.input = false;
                        ui.clear_focus();
                        self.field_epoch += 1;
                    }
                    return;
                }
                ui.row()
                    .w_fill()
                    .h_fill()
                    .gap(3)
                    .items_center()
                    .children(|ui| {
                        if !sticker && mini(ui, "编辑台词", Icon::Font, false) {
                            self.inline = Some(key);
                            ui.request_repaint();
                        }
                        for (label, step) in [("A−", -1), ("A+", 1)] {
                            if !sticker && ui.button(label).small().ghost().clicked() {
                                self.ed.edit(false, |b| {
                                    let style = b.style.get_or_insert_with(default_style);
                                    style.size =
                                        style.size.saturating_add_signed(step).clamp(6, 512);
                                });
                            }
                        }
                        if !sticker
                            && b.style.as_ref().is_none_or(|s| s.shape != Shape::Text)
                            && mini(ui, "切换尾巴", Icon::Callout, false)
                        {
                            self.ed.edit(false, |b| {
                                let s = b.style.get_or_insert_with(default_style);
                                s.tail = !s.tail;
                            });
                        }
                        ui.text("").w_fill();
                        if mini(ui, "图层", Icon::Layers, false) {
                            self.studio.section = Section::Layers
                        }
                        if mini(ui, "创建副本", Icon::Files, false) {
                            self.ed.duplicate();
                            self.field_epoch += 1;
                        }
                        if mini(ui, "删除", Icon::Trash, false) {
                            self.ed.remove_bubble()
                        }
                    });
            });
    }
}
#[test]
fn keeps_tail_clear() {
    for y in [110., 355., 612.] {
        for ty in [y - 42., y + 105.] {
            let (x, y) = position(
                Box2(225., y, 100., 76.),
                Box2(158., 94., 600., 620.),
                Some((270., ty)),
                (236., 38.),
                false,
            );
            assert!(!Box2(x, y, 236., 38.).expand(12.).has(270., ty));
        }
    }
}
