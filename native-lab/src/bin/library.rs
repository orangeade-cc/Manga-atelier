use super::*;
#[path = "artist_ui.rs"]
mod artist_ui;
pub use artist_ui::{Covers, model_name};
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

fn store(list: &mut Vec<Recipe>, v: Recipe) {
    list.retain(|r| r.name != v.name);
    list.insert(0, v)
}
impl Studio {
    pub fn library(&mut self, ui: &mut Ui<'_>, ed: &mut Editor, input: &mut bool) {
        match self.section {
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
    pub(super) fn add_role(&mut self, ed: &mut Editor, mut recipe: Recipe) {
        let k = ed.view.active;
        let Some(f) = ed.page().panels.get(k) else {
            return;
        };
        let id = (1..)
            .map(|n| format!("role-{n}"))
            .find(|id| f.anchors.iter().all(|a| a.id != *id))
            .unwrap();
        self.role = f.anchors.len();
        if recipe.name == "未命名" {
            recipe.name = format!("角色 {}", self.role + 1);
        }
        let center = [
            0.25 + 0.25 * (self.role % 3) as f64,
            0.4 + 0.2 * ((self.role / 3) % 2) as f64,
        ];
        ed.change(|p| {
            p.panels[k].anchors.push(Anchor {
                id,
                center,
                enabled: true,
                role: recipe,
            })
        });
        self.changed(ed, false);
    }
    pub(super) fn save_role(&mut self, role: Recipe) {
        store(&mut self.prefs.roles, role);
        self.save_settings()
    }
    fn roles(&mut self, ui: &mut Ui<'_>, ed: &mut Editor, _input: &mut bool) {
        self.section = Section::Main;
        self.reference(ui, ed)
    }
    pub(super) fn reference(&mut self, ui: &mut Ui<'_>, ed: &mut Editor) {
        ui.row().items_center().w_fill().children(|ui| {
            ui.text("精准参考").font_semibold().w_fill();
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
        });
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
