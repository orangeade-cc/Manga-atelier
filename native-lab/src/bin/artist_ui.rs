use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use studio::Preferences;

#[derive(Default)]
pub struct Covers(std::collections::HashMap<String, cpui::Bitmap>);

pub fn model_name(model: &str) -> &str {
    spec::MODELS
        .iter()
        .find(|(_, id)| *id == model)
        .map_or(model, |(name, _)| *name)
}
impl Covers {
    pub fn tile(&mut self, ui: &mut Ui<'_>, prefs: &Preferences, name: &str, size: i32) -> bool {
        if !self.0.contains_key(name)
            && let Some(raw) = prefs.covers.get(name).and_then(|v| STANDARD.decode(v).ok())
            && let Some(img) = atelier_native_lab::Preview::decode_png(&raw)
                .ok()
                .filter(|v| v.width() <= 160 && v.height() <= 160)
            && let Some(bitmap) = cpui::Bitmap::from_rgba(img.width(), img.height(), img.take())
        {
            self.0.insert(name.into(), bitmap);
        }
        if let Some(img) = self.0.get(name) {
            ui.image(img).size(size, size).response().clicked()
        } else {
            let bg = ui.theme().secondary;
            let (_, r) = ui
                .column()
                .w(size)
                .h(size)
                .bg(bg)
                .items_center()
                .justify_center()
                .rounded_md()
                .children_with_response(|ui| {
                    ui.icon(Icon::Palette);
                });
            r.clicked()
        }
    }
}

impl Studio {
    pub(super) fn styles(&mut self, ui: &mut Ui<'_>, ed: &mut Editor, input: &mut bool) {
        let mut r = ed.page().artist.clone().unwrap_or_else(spec::recipe);
        let old = r.clone();
        let mut selected = None;
        ui.row().w_fill().gap(6).items_center().children(|ui| {
            if self.cover_cache.tile(ui, &self.prefs, &r.name, 46) {
                ui.show_file_dialog(
                    "cover",
                    cpui::FileDialog::open_file()
                        .filter("画风封面", &["png", "jpeg", "jpg", "webp"]),
                );
            }
            let trigger = ui
                .button(&r.name)
                .large()
                .outline()
                .icon(Icon::ChevronDown)
                .w_fill()
                .response();
            if trigger.clicked() && !ui.input().keys.contains(&Key::Enter) {
                self.artist_cursor = None;
                self.artist_query.clear();
            }
            ui.popover(&trigger).children(|ui| {
                ui.column().w(338).gap(8).children(|ui| {
                    *input = true;
                    let down = ui.take_key(Key::Down);
                    let up = ui.take_key(Key::Up);
                    let choose = ui.take_key(Key::Enter);
                    let prev_query = self.artist_query.clone();
                    let search = ui
                        .text_input(&mut self.artist_query)
                        .placeholder("搜索画师串")
                        .w_fill()
                        .response();
                    ui.focus_on_open(&search);
                    let q = self.artist_query.trim().to_lowercase();
                    let matches = self
                        .prefs
                        .artists
                        .iter()
                        .filter(|a| {
                            a.name.to_lowercase().contains(&q)
                                || a.prompt.to_lowercase().contains(&q)
                        })
                        .collect::<Vec<_>>();
                    let len = matches.len();
                    if prev_query != self.artist_query {
                        self.artist_cursor = Some(0)
                    }
                    let mut cursor = self
                        .artist_cursor
                        .unwrap_or_else(|| {
                            matches.iter().position(|a| a.name == r.name).unwrap_or(0)
                        })
                        .min(len.saturating_sub(1));
                    if len > 0 && (up || down) {
                        cursor = if down {
                            (cursor + 1) % len
                        } else {
                            (cursor + len - 1) % len
                        };
                        self.artist_cursor = Some(cursor);
                    }
                    if choose && let Some(a) = matches.get(cursor) {
                        selected = Some((*a).clone());
                        ui.close_popover();
                    }
                    let mut remove = None;
                    let mut default = None;
                    let (_, list) =
                        ui.scroll()
                            .w_fill()
                            .h(302)
                            .gap(4)
                            .children_with_response(|ui| {
                                for (n, a) in matches.into_iter().enumerate() {
                                    let bg = if cursor == n {
                                        ui.theme().muted
                                    } else {
                                        ui.theme().surface
                                    };
                                    ui.row()
                                        .w_fill()
                                        .p(6)
                                        .gap(6)
                                        .rounded_md()
                                        .bg(bg)
                                        .items_center()
                                        .children(|ui| {
                                            let thumb =
                                                self.cover_cache.tile(ui, &self.prefs, &a.name, 54);
                                            if (ui.button(&a.name).ghost().w_fill().clicked()
                                                || thumb)
                                                && !choose
                                            {
                                                selected = Some(a.clone());
                                                ui.close_popover()
                                            }
                                            if a.name == r.name {
                                                let accent = ui.theme().accent;
                                                ui.text("✓").text_color(accent);
                                            }
                                            let favorite =
                                                self.prefs.default_artist.as_ref() == Some(&a.name);
                                            if ui
                                                .button(if favorite { "★" } else { "☆" })
                                                .small()
                                                .ghost()
                                                .clicked()
                                            {
                                                default = Some(a.name.clone());
                                            }
                                            if mini(ui, "移除收藏", Icon::Trash, false) {
                                                remove = Some(a.name.clone());
                                            }
                                        });
                                }
                                if len == 0 {
                                    ui.text(if q.is_empty() {
                                        "暂无收藏"
                                    } else {
                                        "没有匹配的画师串"
                                    })
                                    .muted();
                                }
                            });
                    if up || down || search.changed() {
                        let top = cursor as f32 * 70.;
                        let offset = ui
                            .scroll_offset(&list)
                            .clamp((top + 66. - 302.).max(0.), top);
                        ui.set_scroll_offset(&list, offset);
                        ui.request_repaint();
                    }
                    if let Some(name) = remove {
                        self.prefs.artists.retain(|v| v.name != name);
                        self.prefs.covers.remove(&name);
                        self.cover_cache.0.remove(&name);
                        if self.prefs.default_artist.as_ref() == Some(&name) {
                            self.prefs.default_artist = None
                        }
                        self.save_settings()
                    }
                    if let Some(name) = default {
                        self.prefs.default_artist = Some(name);
                        self.save_settings()
                    }
                });
            });
            if mini(ui, "新建画师串", Icon::Plus, false) {
                selected = Some(spec::recipe());
            }
        });
        if let Some(v) = selected {
            r = v;
            self.artist_query.clear();
        }
        if let Some(path) = ui.file_dialog_result("cover").and_then(|v| v.first()) {
            if let Some(bytes) = atelier_native_lab::media::cover(path) {
                self.prefs
                    .covers
                    .insert(r.name.clone(), STANDARD.encode(bytes));
                self.cover_cache.0.remove(&r.name);
                store(&mut self.prefs.artists, r.clone());
                self.save_settings()
            } else {
                self.message = "无法读取封面".into()
            }
        }
        let mut a = r.params.clone().unwrap_or_else(spec::defaults);
        let prev = a.clone();
        let surface = ui.theme().surface;
        ui.key((&ed.page().id, "artist"), |ui| {
            ui.column()
                .w_fill()
                .p(10)
                .gap(6)
                .bg(surface)
                .rounded_lg()
                .children(|ui| {
                    ui.row().items_center().w_fill().gap(6).children(|ui| {
                        ui.text("名称").muted();
                        *input |= ui
                            .text_input(&mut r.name)
                            .placeholder("画师串名称")
                            .w_fill()
                            .small()
                            .response()
                            .focused();
                    });
                    ui.row().items_center().w_fill().gap(5).children(|ui| {
                        ui.text("画师串正词").font_semibold().w_fill();
                        ui.copy_button(&r.prompt);
                        if mini(ui, "清空画师串正词", Icon::Trash, r.prompt.is_empty()) {
                            r.prompt.clear();
                        }
                    });
                    controls::words(
                        ui,
                        self,
                        input,
                        &mut r.prompt,
                        &a.model,
                        "artist-pos",
                        8,
                        86,
                    );
                    if a.model == spec::MODELS[1].1 {
                        ui.text("负词 · V5 Medium 固定预设").muted();
                    } else {
                        ui.row().w_fill().items_center().gap(4).children(|ui| {
                            if ui
                                .button("画师串负词")
                                .small()
                                .ghost()
                                .icon(if self.style_negative {
                                    Icon::ChevronDown
                                } else {
                                    Icon::ChevronRight
                                })
                                .clicked()
                            {
                                self.style_negative = !self.style_negative;
                            }
                            ui.text("").w_fill();
                            if self.style_negative {
                                ui.copy_button(&r.negative);
                                if mini(ui, "清空画师串负词", Icon::Trash, r.negative.is_empty())
                                {
                                    r.negative.clear();
                                }
                            } else if !r.negative.trim().is_empty() {
                                let r0 = ui.button("已填").ghost().small().response();
                                ui.tooltip(&r0, &r.negative);
                                if r0.clicked() {
                                    self.style_negative = true;
                                }
                            }
                        });
                        if self.style_negative {
                            controls::words(
                                ui,
                                self,
                                input,
                                &mut r.negative,
                                &a.model,
                                "artist-neg",
                                9,
                                58,
                            );
                        }
                    }
                });
        });
        let surface = ui.theme().surface;
        ui.column()
            .w_fill()
            .p(12)
            .rounded_lg()
            .bg(surface)
            .gap(10)
            .children(|ui| {
                let mut models = spec::MODELS
                    .map(|(name, id)| (id.to_owned(), name.to_owned()))
                    .to_vec();
                for id in self.prefs.models.iter().chain(std::iter::once(&a.model)) {
                    if !models.iter().any(|(k, _)| k == id) {
                        models.push((id.clone(), id.clone()));
                    }
                }
                ui.row().items_center().gap(10).w_fill().children(|ui| {
                    ui.text("生成模型").font_semibold();
                    ui.select(&mut a.model, &models).w_fill();
                    if mini(
                        ui,
                        "刷新 NovelAI 模型",
                        Icon::Redo,
                        self.models_rx.is_some(),
                    ) {
                        let (tx, rx) = std::sync::mpsc::channel();
                        self.models_rx = Some(rx);
                        self.models_status = "正在刷新…".into();
                        std::thread::spawn(move || {
                            let _ = tx.send(
                                manga_nai::runtime()
                                    .and_then(|rt| rt.block_on(manga_nai::discover_models())),
                            );
                        });
                        ui.request_repaint();
                    }
                });
                if !self.models_status.is_empty() {
                    ui.text(&self.models_status).muted();
                }
                let medium = a.model == spec::MODELS[1].1;
                if medium {
                    ui.row().w_fill().items_center().gap(8).children(|ui| {
                        ui.text("Euler a   ·   14 步   ·   CFG Rescale 0").muted();
                    });
                } else {
                    let samplers = [
                        ("k_euler_ancestral", "Euler a"),
                        ("k_euler", "Euler"),
                        ("k_dpmpp_2m", "DPM++ 2M"),
                        ("k_dpmpp_2s_ancestral", "DPM++ 2S a"),
                    ]
                    .map(|(id, name)| (id.to_owned(), name));
                    ui.row().items_center().gap(10).w_fill().children(|ui| {
                        ui.text("采样方式").font_semibold();
                        ui.select(&mut a.sampler, &samplers).w_fill();
                    });
                    ui.row().w_fill().gap(8).items_center().children(|ui| {
                        ui.text("步数").w(46);
                        ui.slider(&mut a.steps, 1..=50).w_fill();
                        *input |= ui
                            .number_input(&mut a.steps, 1..=50)
                            .small()
                            .no_steppers()
                            .w(54)
                            .response()
                            .focused();
                    });
                }
                ui.row().w_fill().gap(8).items_center().children(|ui| {
                    ui.text("CFG").w(46);
                    if ui.slider(&mut a.scale, 1.0..=10.0).w_fill().changed() {
                        a.scale = (a.scale * 10.).round() / 10.;
                    }
                    *input |= ui
                        .number_input(&mut a.scale, 1.0..=10.0)
                        .small()
                        .no_steppers()
                        .w(54)
                        .response()
                        .focused();
                });
                if ui
                    .button("高级参数")
                    .ghost()
                    .small()
                    .icon(if self.artist_more {
                        Icon::ChevronDown
                    } else {
                        Icon::ChevronRight
                    })
                    .clicked()
                {
                    self.artist_more = !self.artist_more
                }
                if self.artist_more {
                    for (v, label) in [(&mut a.quality, "质量词"), (&mut a.variety, "多样性")]
                    {
                        let mut on = v.unwrap_or_default();
                        if ui.switch(&mut on, label).label_left().w_fill().changed() {
                            *v = Some(on)
                        }
                    }
                    let limit = if a.model.starts_with("nai-diffusion-4-") {
                        1.
                    } else {
                        5.
                    };
                    if a.model != prev.model {
                        a.strength = a.strength.min(limit);
                    }
                    ui.text(format!("参考强度   {:.2}", a.strength));
                    if ui.slider(&mut a.strength, 0.0..=limit).w_fill().changed() {
                        a.strength = (a.strength * 20.).round() / 20.;
                    }
                    let mut seed = a.seed.map(|v| v.to_string()).unwrap_or_default();
                    ui.row().items_center().w_fill().gap(6).children(|ui| {
                        ui.text("Seed");
                        let response = ui
                            .text_input(&mut seed)
                            .placeholder("随机")
                            .w_fill()
                            .response();
                        *input |= response.focused();
                        if seed.is_empty() {
                            a.seed = None
                        } else if let Ok(n) = seed.parse::<u32>() {
                            a.seed = Some(n)
                        }
                        if ui.button("随机").small().clicked() {
                            a.seed = None
                        }
                    });
                    if medium {
                        return;
                    }
                    let mut rescale = a.cfg_rescale.unwrap_or_default();
                    ui.text(format!("CFG Rescale   {rescale:.2}"));
                    if ui.slider(&mut rescale, 0.0..=1.0).w_fill().changed() {
                        a.cfg_rescale = Some((rescale * 100.).round() / 100.)
                    }
                }
            });
        if a != prev || old != r {
            r.params = Some(a.clone());
            ed.change(|p| p.artist = Some(r.clone()));
            self.changed(ed, true)
        }
        ui.row().gap(6).w_fill().children(|ui| {
            let saved = self.prefs.artists.iter().any(|v| v.name == r.name);
            let update = ui
                .button(if saved { "更新收藏" } else { "画师串" })
                .icon(Icon::Save)
                .w_fill()
                .disabled(r.name.trim().is_empty())
                .clicked();
            let default = ui
                .button(if self.prefs.default_artist.as_ref() == Some(&r.name) {
                    "★ 默认画风"
                } else {
                    "设为默认"
                })
                .w_fill()
                .disabled(r.name.trim().is_empty())
                .clicked();
            if default || update {
                if default {
                    self.prefs.default_artist = Some(r.name.clone())
                }
                r.params = Some(a);
                store(&mut self.prefs.artists, r.clone());
                self.save_settings()
            }
        });
        if ui
            .button(format!(
                "同步画风到整话   ·   {} 页",
                ed.source.book.pages.len()
            ))
            .icon(Icon::Layers)
            .primary()
            .w_fill()
            .disabled(self.busy())
            .clicked()
        {
            ed.sync_artist(r)
        }
    }
}
