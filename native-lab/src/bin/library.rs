use super::*;
use manga_core::{Anchor, Page, Recipe};
pub type Template = (String, atelier_native_lab::media::Geometry);
fn capture(page: &Page, name: String) -> Template {
    let panels = page
        .panels
        .iter()
        .map(|f| {
            let [x, y, w, h] = f.rect;
            let points = if f.polygon.is_empty() {
                vec![[0., 0.], [1., 0.], [1., 1.], [0., 1.]]
            } else {
                f.polygon.clone()
            };
            (
                f.border.unwrap_or(3),
                points.iter().map(|[u, v]| [x + w * u, y + h * v]).collect(),
            )
        })
        .collect();
    (name, panels)
}
fn templates() -> &'static [Template] {
    static T: std::sync::OnceLock<Vec<Template>> = std::sync::OnceLock::new();
    T.get_or_init(|| serde_json::from_str(include_str!("templates.json")).unwrap())
}
fn apply(p: &mut Page, t: &Template) {
    let mut panels = vec![];
    for (i, (border, points)) in t.1.iter().enumerate() {
        let min = |n: usize| points.iter().map(|pt| pt[n]).fold(1., f64::min).max(0.);
        let max = |n: usize| points.iter().map(|pt| pt[n]).fold(0., f64::max).min(1.);
        let (x, y) = (min(0), min(1));
        let (w, h) = (max(0) - x, max(1) - y);
        let mut f = p.panels.get(i).cloned().unwrap_or_else(|| {
            atelier_native_lab::editor::blank_panel(format!("template-{i}"), [x, y, w, h])
        });
        if i >= p.panels.len() {
            while p.bubbles.iter().any(|b| b.id == f.id)
                || p.panels.iter().chain(p.full.iter()).any(|k| k.id == f.id)
            {
                f.id.push('x')
            }
        }
        f.rect = [x, y, w, h];
        f.border = Some(*border);
        f.polygon = points
            .iter()
            .map(|pt| {
                [
                    ((pt[0] - x) / w).clamp(0., 1.),
                    ((pt[1] - y) / h).clamp(0., 1.),
                ]
            })
            .collect();
        panels.push(f);
    }
    p.panels = panels;
    p.stack
        .retain(|id| p.panels.iter().any(|f| &f.id == id) || p.bubbles.iter().any(|b| &b.id == id));
}
fn field(ui: &mut Ui<'_>, value: &mut String, label: &str, input: &mut bool, h: i32) {
    ui.text(label).muted();
    *input |= if h == 0 {
        ui.text_input(value).w_fill().response().focused()
    } else {
        ui.textarea(value).w_fill().h(h as f32).response().focused()
    }
}
fn store(list: &mut Vec<Recipe>, v: Recipe) {
    list.retain(|r| r.name != v.name);
    list.insert(0, v)
}
impl Studio {
    pub fn library(&mut self, ui: &mut Ui<'_>, ed: &mut Editor, input: &mut bool) {
        match self.section {
            Section::Commands => {
                ui.heading("命令");
                let response = ui
                    .text_input(&mut self.search)
                    .placeholder("搜索命令")
                    .w_fill()
                    .response();
                ui.focus_on_open(&response);
                *input = true;
                for (title, keywords, section) in [
                    ("重抽当前稿", "cq", Section::Main),
                    ("替换图片", "th", Section::Main),
                    ("总览", "zl", Section::Main),
                    ("画风设定", "hf", Section::Styles),
                    ("分镜模板", "mb", Section::Templates),
                    ("角色与参考", "js", Section::Roles),
                    ("图层", "tc", Section::Layers),
                    ("队列", "dl", Section::Queue),
                    ("设置", "sz", Section::Settings),
                    ("版本", "bb", Section::Versions),
                ] {
                    if !title.contains(&self.search) && !keywords.contains(&self.search) {
                        continue;
                    }
                    if ui.button(title).w_fill().clicked() || ui.key_pressed(Key::Enter) {
                        self.section = section;
                        self.search.clear();
                        match keywords {
                            "cq" => self.submit(ed, "manual"),
                            "th" => ui.show_file_dialog(
                                "replace",
                                cpui::FileDialog::open_file()
                                    .filter("图片", &["png", "jpg", "webp", "svg"]),
                            ),
                            "zl" => ed.navigate(Action::Grid),
                            _ => {}
                        }
                        *input = false;
                        ui.clear_focus();
                        break;
                    }
                }
            }
            Section::Styles => self.styles(ui, ed, input),
            Section::Roles => self.roles(ui, ed, input),
            Section::Templates => {
                ui.heading("分镜模板");
                ui.row().w_fill().gap(4).children(|ui| {
                    for n in 0..=6 {
                        let label = match n {
                            0 => "全部".to_owned(),
                            6 => "6+".to_owned(),
                            _ => n.to_string(),
                        };
                        let button = ui.button(label).small().w_fill();
                        if (if n == self.layout_count {
                            button.primary()
                        } else {
                            button
                        })
                        .clicked()
                        {
                            self.layout_count = n
                        }
                    }
                });
                ui.row().w_fill().gap(6).children(|ui| {
                    *input = ui
                        .text_input(&mut self.layout_name)
                        .placeholder("当前版式名称")
                        .w_fill()
                        .response()
                        .focused();
                    if ui
                        .button("存为模板")
                        .small()
                        .disabled(ed.page().panels.is_empty() || self.layout_name.trim().is_empty())
                        .clicked()
                    {
                        let name = std::mem::take(&mut self.layout_name);
                        self.prefs.layouts.retain(|(n, _)| n != &name);
                        self.prefs.layouts.insert(0, capture(ed.page(), name));
                        self.layouts.clear();
                        self.save_settings();
                        self.layout_count = 0;
                    }
                });
                let all: Vec<_> = self
                    .prefs
                    .layouts
                    .iter()
                    .chain(templates().iter())
                    .collect();
                if self.layouts.len() != all.len() {
                    self.layouts = all
                        .iter()
                        .map(|t| {
                            cpui::Bitmap::from_rgba(
                                152,
                                218,
                                atelier_native_lab::media::layout_preview(&t.1),
                            )
                            .unwrap()
                        })
                        .collect()
                }
                let filtered: Vec<_> = all
                    .into_iter()
                    .enumerate()
                    .filter(|(_, t)| {
                        self.layout_count == 0 || t.1.len().min(6) == self.layout_count
                    })
                    .collect();
                let mut selected = None;
                for group in filtered.chunks(3) {
                    ui.row().w_fill().gap(5).children(|ui| {
                        for &(idx, t) in group {
                            ui.column().w_fill().items_center().gap(5).children(|ui| {
                                let res = ui.image(&self.layouts[idx]).size(76, 109).response();
                                ui.tooltip(&res, &t.0);
                                let mut caption = t.0.chars().take(6).collect::<String>();
                                if idx < self.prefs.layouts.len() {
                                    caption.insert(0, '★')
                                }
                                if ui.button(caption).small().ghost().w_fill().clicked()
                                    || res.clicked()
                                {
                                    selected = Some(t)
                                }
                            });
                        }
                    });
                }
                if let Some(t) = selected {
                    ed.change(|p| apply(p, t));
                    ed.view.active = 0;
                    ed.selected = None;
                    self.section = Section::Main
                }
            }
            Section::Layers => {
                ui.heading("图层");
                let page = ed.page();
                let mut ids = page.stack.clone();
                for id in page
                    .panels
                    .iter()
                    .map(|f| &f.id)
                    .chain(page.bubbles.iter().map(|b| &b.id))
                {
                    if !ids.contains(id) {
                        ids.push(id.clone())
                    }
                }
                ids.retain(|id| {
                    page.panels.iter().any(|f| &f.id == id)
                        || page.bubbles.iter().any(|b| &b.id == id)
                });
                for (k, id) in ids.iter().enumerate().rev() {
                    let b = ed
                        .page()
                        .bubbles
                        .iter()
                        .enumerate()
                        .find(|(_, b)| &b.id == id)
                        .map(|(i, b)| (i, b.clone()));
                    let frame = ed.page().panels.iter().position(|f| &f.id == id);
                    ui.row().w_fill().gap(3).children(|ui| {
                        if let Some((i, b)) = b {
                            let label = if b.sticker.is_some() {
                                "贴图".into()
                            } else {
                                b.text.chars().take(9).collect::<String>()
                            };
                            if ui
                                .button(label)
                                .small()
                                .w_fill()
                                .disabled(b.hidden || b.locked)
                                .clicked()
                            {
                                ed.selected = Some(i);
                                self.section = Section::Main
                            }
                            if ui
                                .button(if b.hidden { "显" } else { "隐" })
                                .small()
                                .clicked()
                            {
                                ed.selected = None;
                                ed.change(|p| p.bubbles[i].hidden = !b.hidden)
                            }
                            if ui
                                .button(if b.locked { "解" } else { "锁" })
                                .small()
                                .clicked()
                            {
                                ed.selected = None;
                                ed.change(|p| p.bubbles[i].locked = !b.locked)
                            }
                        } else if let Some(i) = frame
                            && ui
                                .button(format!("画格 {}", i + 1))
                                .small()
                                .w_fill()
                                .clicked()
                        {
                            ed.view.active = i;
                            ed.selected = None;
                            self.section = Section::Main
                        }
                        for (label, target) in [("↑", k + 1), ("↓", k.wrapping_sub(1))] {
                            if ui
                                .button(label)
                                .disabled(target >= ids.len())
                                .small()
                                .clicked()
                            {
                                ed.change(|p| {
                                    p.stack = ids.clone();
                                    p.stack.swap(k, target)
                                })
                            }
                        }
                    });
                }
            }
            Section::Versions => {
                ui.heading("版本");
                if ui.button("保存当前版本").primary().clicked() {
                    ed.checkpoint();
                }
                if let Ok(history) = ed.history() {
                    let revision = ed.revision;
                    for h in history.into_iter().filter(|h| h.revision != revision) {
                        if ui
                            .button(format!("r{}  {}", h.revision, h.message))
                            .w_fill()
                            .clicked()
                        {
                            self.restore = Some(h.revision)
                        }
                        if self.restore == Some(h.revision)
                            && ui
                                .button("保留当前版本并恢复")
                                .disabled(self.busy())
                                .clicked()
                        {
                            ed.restore(h.revision);
                            self.restore = None;
                            self.section = Section::Main;
                        }
                    }
                }
            }
            _ => {}
        }
    }
    fn styles(&mut self, ui: &mut Ui<'_>, ed: &mut Editor, input: &mut bool) {
        ui.heading("画师串");
        *input |= ui
            .text_input(&mut self.search)
            .placeholder("搜索收藏")
            .w_fill()
            .response()
            .focused();
        let saved = self.prefs.default_artist.clone();
        let before = self.prefs.artists.len();
        for artist in self
            .prefs
            .artists
            .clone()
            .into_iter()
            .filter(|v| v.name.contains(&self.search) || v.prompt.contains(&self.search))
        {
            ui.row().gap(4).w_fill().children(|ui| {
                if ui.button(&artist.name).w_fill().clicked() {
                    ed.change(|p| p.artist = Some(artist.clone()))
                }
                if ui
                    .button(
                        if self.prefs.default_artist.as_ref() == Some(&artist.name) {
                            "★"
                        } else {
                            "☆"
                        },
                    )
                    .clicked()
                {
                    self.prefs.default_artist = Some(artist.name.clone());
                }
                if ui.button("移除").small().clicked() {
                    self.prefs.artists.retain(|v| v.name != artist.name)
                }
            });
        }
        if saved != self.prefs.default_artist || before != self.prefs.artists.len() {
            self.save_settings()
        }
        let mut r = ed.page().artist.clone().unwrap_or_else(spec::recipe);
        let old = r.clone();
        field(ui, &mut r.name, "名称", input, 0);
        field(ui, &mut r.prompt, "画师串正词", input, 80);
        field(ui, &mut r.negative, "画师串负词", input, 58);
        let mut a = r.params.clone().unwrap_or_else(spec::defaults);
        let prev = a.clone();
        for group in spec::MODELS.chunks(3) {
            ui.row().w_fill().gap(3).children(|ui| {
                for (name, id) in group {
                    let b = ui.button(*name).small().w_fill();
                    if (if a.model == *id { b.primary() } else { b }).clicked() {
                        a.model = id.to_string()
                    }
                }
            });
        }
        for pair in [
            "k_euler_ancestral",
            "k_euler",
            "k_dpmpp_2m",
            "k_dpmpp_2s_ancestral",
        ]
        .chunks(2)
        {
            ui.row().w_fill().gap(3).children(|ui| {
                for id in pair {
                    let b = ui.button(*id).small().w_fill();
                    if (if a.sampler == *id { b.primary() } else { b }).clicked() {
                        a.sampler = id.to_string()
                    }
                }
            });
        }
        ui.text(format!("步数   {}     CFG   {:.1}", a.steps, a.scale));
        ui.slider(&mut a.steps, 1..=50).w_fill();
        ui.slider(&mut a.scale, 1.0..=10.0).w_fill();
        a.scale = (a.scale * 10.).round() / 10.;
        ui.row().gap(4).children(|ui| {
            if ui
                .button(if a.quality == Some(true) {
                    "✓ 质量词"
                } else {
                    "质量词"
                })
                .small()
                .clicked()
            {
                a.quality = Some(!a.quality.unwrap_or(false))
            }
            if ui
                .button(if a.variety == Some(true) {
                    "✓ 多样性"
                } else {
                    "多样性"
                })
                .small()
                .clicked()
            {
                a.variety = Some(!a.variety.unwrap_or(false))
            }
        });
        if a != prev || old != r {
            r.params = Some(a.clone());
            ed.change(|p| p.artist = Some(r.clone()))
        }
        if ui.button("更新收藏").w_fill().clicked() {
            r.params = Some(a);
            store(&mut self.prefs.artists, r.clone());
            self.save_settings()
        }
        if ui
            .button("同步画师串与参数到整话")
            .w_fill()
            .disabled(self.busy())
            .clicked()
        {
            ed.sync_artist(r)
        }
    }
    fn roles(&mut self, ui: &mut Ui<'_>, ed: &mut Editor, input: &mut bool) {
        ui.heading("角色与参考");
        if ed.page().whole {
            ui.row().gap(3).children(|ui| {
                for i in 0..ed.page().panels.len() {
                    if ui.button(i + 1).small().clicked() {
                        ed.view.active = i;
                        self.role = 0
                    }
                }
            });
        }
        let k = ed.view.active;
        if let Some(f) = ed.page().panels.get(k).cloned() {
            for (i, a) in f.anchors.iter().enumerate() {
                if ui.button(&a.role.name).w_fill().clicked() {
                    self.role = i
                }
            }
            if let Some(a) = f.anchors.get(self.role) {
                let mut v = a.clone();
                field(ui, &mut v.role.name, "角色名", input, 0);
                field(ui, &mut v.role.prompt, "角色词", input, 78);
                field(ui, &mut v.role.negative, "负面词", input, 52);
                for (j, axis) in ["X", "Y"].iter().enumerate() {
                    ui.row().w_fill().gap(4).children(|ui| {
                        ui.text(*axis);
                        ui.slider(&mut v.center[j], 0.0..=1.0).w_fill();
                    });
                }
                if ui
                    .button(if v.enabled {
                        "停用锚点"
                    } else {
                        "启用锚点"
                    })
                    .clicked()
                {
                    v.enabled = !v.enabled
                }
                if ui.button("收藏角色").clicked() {
                    store(&mut self.prefs.roles, v.role.clone());
                    self.save_settings()
                }
                if v != *a {
                    ed.change(|p| p.panels[k].anchors[self.role] = v)
                }
                if ui.button("移除角色").clicked() {
                    ed.change(|p| {
                        p.panels[k].anchors.remove(self.role);
                    });
                    self.role = 0;
                    return;
                }
            }
            let mut choices = self.prefs.roles.clone();
            choices.insert(0, spec::recipe());
            for r in choices {
                if ui.button(format!("＋ {}", r.name)).w_fill().clicked() {
                    let id = (1..)
                        .map(|n| format!("role-{n}"))
                        .find(|s| f.anchors.iter().all(|a| a.id != *s))
                        .unwrap();
                    self.role = f.anchors.len();
                    ed.change(|p| {
                        p.panels[k].anchors.push(Anchor {
                            id,
                            center: [0.5, 0.5],
                            enabled: true,
                            role: r,
                        })
                    })
                }
            }
        }
        if ui.button("选择精准参考…").clicked() {
            ui.show_file_dialog(
                "reference",
                cpui::FileDialog::open_file().filter("图片", &["png", "webp", "jpg"]),
            )
        }
        if let Some(path) = ui.file_dialog_result("reference").and_then(|v| v.first()) {
            match std::fs::read(path)
                .map_err(|e| e.to_string())
                .and_then(|bytes| {
                    manga_core::import_image(&ed.root, &bytes).map_err(|e| e.to_string())
                }) {
                Ok(name) => ed.frame_edit(|f| {
                    f.reference = Some(name);
                    f.no_reference = false
                }),
                Err(e) => ed.error = e,
            }
        }
        if ed.panel().is_some_and(|f| {
            !f.no_reference && (f.reference.is_some() || ed.page().reference.is_some())
        }) && ui.button("移除当前参考").clicked()
        {
            ed.frame_edit(|f| {
                f.reference = None;
                f.no_reference = true
            })
        }
    }
}
#[test]
fn all_layouts_validate() {
    let p: Page = serde_json::from_value(
        serde_json::json!({"id":"demo","title":"demo","width":832,"height":1216,"panels":[]}),
    )
    .unwrap();
    assert_eq!(templates().len(), 45);
    for t in templates() {
        let mut p = p.clone();
        apply(&mut p, t);
        manga_core::Book {
            title: "demo".into(),
            pages: vec![p],
        }
        .validate()
        .unwrap()
    }
}
