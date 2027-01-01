use super::*;
use studio::Preferences;

const ACTIONS: &[(&str, &str, &str, Icon)] = &[
    ("overview", "全书总览", "qszl", Icon::Files),
    ("fit", "画布适屏", "hbsp", Icon::ZoomIn),
    ("frame", "调整画框", "tzhk", Icon::Film),
    ("crop", "移动图片", "ydtp", Icon::Crop),
    ("bubble", "添加气泡", "tjqp", Icon::Callout),
    ("text", "添加文字", "tjwz", Icon::Font),
    ("pen", "手绘", "sh", Icon::Brush),
    ("layer", "图层", "tc", Icon::Layers),
    ("style", "画风设定", "hfsd", Icon::Palette),
    ("template", "分镜模板", "fjmb", Icon::Film),
    ("roles", "角色与精准参考", "js", Icon::Locate),
    ("roll", "重抽当前稿", "cq", Icon::Play),
    ("replace", "替换图片", "thtp", Icon::Image),
    ("batch", "选页重绘", "xych", Icon::Checklist),
    ("jobs", "生成队列", "scdl", Icon::Checklist),
    ("assets", "工程素材", "gcsc", Icon::Image),
    ("read", "连续阅读", "lxyd", Icon::Eye),
    ("mask", "打码检查", "dm", Icon::Eraser),
    ("export", "导出 PNG", "dc", Icon::Download),
    ("version", "版本与归档", "bb", Icon::History),
    ("settings", "工作台设置", "sz", Icon::Gear),
    ("channel", "生图渠道", "qd", Icon::Link),
];
fn binding<'a>(p: &'a Preferences, id: &str) -> &'a str {
    p.bindings.get(id).map_or(
        match id {
            "bubble" => "B",
            "text" => "T",
            "frame" => "V",
            "crop" => "M",
            "fit" => "Ctrl+0",
            "roll" => "Ctrl+R",
            _ => "",
        },
        String::as_str,
    )
}
fn shortcut(text: &str) -> Option<Shortcut> {
    let (ctrl, key) = match text.strip_prefix("Ctrl+") {
        Some(key) => (true, key),
        None => (false, text),
    };
    if key.len() != 1 {
        return None;
    }
    let c = key.chars().next()?.to_ascii_lowercase();
    if !c.is_ascii_alphanumeric() || ctrl && "sdzxycv".contains(c) {
        return None;
    }
    Some(if ctrl {
        Shortcut::command(c)
    } else {
        Shortcut::new(c)
    })
}
pub(super) fn preferences(p: &mut Preferences, ui: &mut Ui<'_>) -> bool {
    let mut changed = false;
    if ui.button("恢复默认快捷键").small().ghost().clicked() {
        p.bindings.clear();
        changed = true;
    }
    for &(id, title, _, _) in ACTIONS {
        let key = binding(p, id);
        let mut pick = key.to_owned();
        let mut opts = vec![(String::new(), "未分配".to_owned())];
        for prefix in ["", "Ctrl+"] {
            for c in ('A'..='Z').chain('0'..='9') {
                let v = format!("{prefix}{c}");
                if shortcut(&v).is_some()
                    && !ACTIONS
                        .iter()
                        .any(|(other, ..)| *other != id && binding(p, other) == v)
                {
                    opts.push((v.clone(), v));
                }
            }
        }
        ui.row().w_fill().items_center().children(|ui| {
            ui.text(title).w_fill();
            if ui.select(&mut pick, &opts).w(158).small().changed() {
                p.bindings.insert(id.into(), pick);
                changed = true;
            }
        });
    }
    changed
}
impl Window {
    pub(super) fn run_action(&mut self, id: &str, ui: &mut Ui<'_>) {
        self.studio.section = Section::Main;
        if matches!(
            id,
            "bubble"
                | "text"
                | "pen"
                | "frame"
                | "crop"
                | "mask"
                | "roll"
                | "replace"
                | "style"
                | "roles"
                | "layer"
                | "template"
                | "export"
        ) && self.ed.view.overview
        {
            self.ed.navigate(Action::Grid)
        }
        match id {
            "fit" => self.ed.navigate(Action::Fit),
            "overview" => self.ed.navigate(Action::Grid),
            "frame" | "crop" => {
                self.tools.switch(&mut self.ed, Mode::Frames);
                self.tools.pan_image = id == "crop";
            }
            "bubble" | "text" => {
                self.tools.switch(&mut self.ed, Mode::Edit);
                self.ed.add();
                if id == "bubble" {
                    if let Some(style) = self.studio.prefs.default_style.clone() {
                        self.ed.edit(false, |b| b.style = Some(style))
                    }
                } else {
                    self.ed.edit(false, |b| {
                        let s = b.style.get_or_insert_with(default_style);
                        s.shape = manga_core::Shape::Text;
                        s.horizontal = true;
                        s.tail = false;
                    })
                }
                self.field_epoch += 1;
            }
            "pen" => self.tools.switch(&mut self.ed, Mode::Draw),
            "mask" => self.tools.switch(&mut self.ed, Mode::Mask),
            "export" => self.tools.switch(&mut self.ed, Mode::Export),
            "layer" => self.studio.section = Section::Layers,
            "version" => self.studio.section = Section::Versions,
            "template" => self.studio.section = Section::Templates,
            "style" | "roles" | "roll" | "batch" | "replace" => {
                self.tools.switch(&mut self.ed, Mode::Frames);
                match id {
                    "style" => self.studio.section = Section::Styles,
                    "roles" => self.studio.section = Section::Roles,
                    "batch" => self.studio.section = Section::Batch,
                    "roll" => self.studio.submit(&self.ed, "manual"),
                    _ => ui.show_file_dialog(
                        "replace",
                        cpui::FileDialog::open_file()
                            .filter("图片", &["png", "jpg", "jpeg", "webp", "svg"]),
                    ),
                }
            }
            "jobs" => self.studio.section = Section::Queue,
            "assets" => self.gallery.project(),
            "read" if !self.studio.busy() && !self.tools.busy() => self.reading = true,
            "settings" | "channel" => {
                self.studio.options = usize::from(id == "settings");
                ui.open_dialog("preferences")
            }
            _ => {}
        }
        ui.request_repaint()
    }
    pub(super) fn bound_action(&mut self, ui: &mut Ui<'_>) {
        if let Some(&(id, ..)) = ACTIONS.iter().find(|(id, ..)| {
            shortcut(binding(&self.studio.prefs, id)).is_some_and(|s| ui.shortcut_pressed(s))
        }) {
            self.run_action(id, ui);
        }
    }
    pub(super) fn palette(&mut self, ui: &mut Ui<'_>) {
        let mut chosen = None;
        ui.dialog("palette").w(510).children(|ui| {
            let r = ui
                .text_input(&mut self.studio.search)
                .placeholder("搜索命令")
                .w_fill()
                .response();
            ui.focus_on_open(&r);
            let q = self.studio.search.trim().to_lowercase();
            let items = ACTIONS
                .iter()
                .filter(|(id, title, py, _)| {
                    id.contains(&q) || title.to_lowercase().contains(&q) || py.contains(&q)
                })
                .collect::<Vec<_>>();
            if items.is_empty() {
                ui.text("没有匹配的命令").muted();
                return;
            }
            let at = &mut self.action_index;
            if r.changed() {
                *at = 0;
            }
            if ui.key_pressed(Key::Down) {
                *at += 1
            }
            if ui.key_pressed(Key::Up) {
                *at += items.len() - 1
            }
            *at %= items.len();
            if ui.key_pressed(Key::Enter) {
                chosen = Some(items[*at].0);
            }
            let start = (*at / 9) * 9;
            ui.column().w_fill().gap(3).children(|ui| {
                for (i, &&(id, title, _, icon)) in items.iter().enumerate().skip(start).take(9) {
                    ui.row().w_fill().gap(8).items_center().children(|ui| {
                        let b = ui.button(title).icon(icon).w_fill();
                        if (if i == *at { b.primary() } else { b.ghost() }).clicked() {
                            chosen = Some(id);
                        }
                        ui.text(binding(&self.studio.prefs, id)).muted().w(78);
                    });
                }
            });
            if items.len() > 9 {
                ui.row().items_center().w_fill().children(|ui| {
                    if mini(ui, "上一组", Icon::ChevronLeft, start == 0) {
                        *at = start.saturating_sub(9)
                    }
                    ui.text(format!(
                        "{} – {} / {}",
                        start + 1,
                        (start + 9).min(items.len()),
                        items.len()
                    ))
                    .muted()
                    .w_fill();
                    if mini(ui, "下一组", Icon::ChevronRight, start + 9 >= items.len()) {
                        *at = start + 9
                    }
                });
            }
            if chosen.is_some() {
                ui.close_dialog("palette");
            }
        });
        if let Some(id) = chosen {
            self.input = false;
            ui.clear_focus();
            self.run_action(id, ui);
        }
    }
}
#[test]
fn keys() {
    let p = Preferences::default();
    assert_eq!(shortcut(binding(&p, "bubble")), Some(Shortcut::new('b')));
    assert_eq!(shortcut(binding(&p, "roll")), Some(Shortcut::command('r')));
    assert_eq!(shortcut("Ctrl+S"), None);
}
