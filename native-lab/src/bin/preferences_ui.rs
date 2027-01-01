use super::*;

fn group(ui: &mut Ui<'_>, body: impl FnOnce(&mut Ui<'_>)) {
    let fill = ui.theme().background;
    ui.column()
        .w_fill()
        .bg(fill)
        .rounded_lg()
        .p(14)
        .gap(12)
        .children(body);
}
impl Studio {
    pub fn preferences_dialog(&mut self, ui: &mut Ui<'_>, side: f32) {
        let nav = [
            ("生图渠道", Icon::Link),
            ("工作台", Icon::Palette),
            ("提示词与 Agent", Icon::PenTool),
            ("偏好文件", Icon::FolderOpen),
            ("快捷键", Icon::Edit),
        ];
        if ui.dialog_dismissed("preferences") {
            self.secret.clear();
        }
        ui.dialog("preferences").w(790).children(|ui| {
            let rail = ui.theme().muted;
            ui.row().w_fill().h(504).gap(18).children(|ui| {
                ui.column()
                    .h_fill()
                    .w(188)
                    .bg(rail)
                    .rounded_lg()
                    .p(10)
                    .gap(5)
                    .children(|ui| {
                        ui.row().h(42).px(8).items_center().children(|ui| {
                            ui.heading("设置");
                        });
                        for (i, (label, icon)) in nav.iter().enumerate() {
                            let b = ui.button(label).icon(*icon).w_fill();
                            if (if self.options == i {
                                b.primary()
                            } else {
                                b.ghost()
                            })
                            .clicked()
                            {
                                self.options = i;
                            }
                        }
                    });
                ui.column().fill().gap(12).children(|ui| {
                    ui.row().w_fill().h(38).items_center().children(|ui| {
                        ui.heading(nav[self.options].0);
                        ui.text("").w_fill();
                        if ui.button("完成").ghost().clicked() {
                            self.secret.clear();
                            ui.close_dialog("preferences")
                        }
                    });
                    ui.scroll().fill().gap(12).children(|ui| {
                        let mut changed = false;
                        match self.options {
                            0 => self.channel(ui),
                            1 => {
                                group(ui, |ui| {
                                    ui.row().w_fill().items_center().children(|ui| {
                                        ui.text("外观").w_fill();
                                        changed |=
                                            ui.segmented(&mut self.prefs.dark).children(|g| {
                                                g.item(false, "浅色");
                                                g.item(true, "深色");
                                            });
                                    });
                                });
                                group(ui, |ui| {
                                    let mut period = self.prefs.autosave.unwrap_or(5);
                                    ui.row().gap(10).w_fill().items_center().children(|ui| {
                                        ui.text("自动保存工作稿").w_fill();
                                        if ui
                                            .select(
                                                &mut period,
                                                &[
                                                    (1, "每 1 分钟"),
                                                    (3, "每 3 分钟"),
                                                    (5, "每 5 分钟"),
                                                    (10, "每 10 分钟"),
                                                    (15, "每 15 分钟"),
                                                ],
                                            )
                                            .w(156)
                                            .changed()
                                        {
                                            self.prefs.autosave = Some(period);
                                            changed = true;
                                        }
                                    });
                                    let mut width = self.prefs.sidebar.unwrap_or(side);
                                    ui.row().items_center().w_fill().children(|ui| {
                                        ui.text("属性面板").w_fill();
                                        ui.text(format!("{width:.0} px")).muted();
                                        if ui
                                            .button("自动")
                                            .ghost()
                                            .small()
                                            .disabled(self.prefs.sidebar.is_none())
                                            .clicked()
                                        {
                                            self.prefs.sidebar = None;
                                            changed = true;
                                        }
                                    });
                                    if ui.slider(&mut width, 304.0..=520.0).w_fill().changed() {
                                        self.prefs.sidebar = Some(width.round());
                                        changed = true;
                                    }
                                    ui.row().w_fill().items_center().children(|ui| {
                                        ui.text("页栏缩略图").w_fill();
                                        let mut rows = self.prefs.rows.unwrap_or(5);
                                        if ui
                                            .select(
                                                &mut rows,
                                                &[(3, "大"), (5, "标准"), (7, "小"), (9, "紧凑")],
                                            )
                                            .w(156)
                                            .changed()
                                        {
                                            self.prefs.rows = Some(rows);
                                            changed = true;
                                        }
                                    });
                                });
                                group(ui, |ui| {
                                    ui.row().w_fill().items_center().children(|ui| {
                                        ui.text("工作区布局").font_semibold().w_fill();
                                        if ui.button("恢复默认").small().ghost().clicked() {
                                            self.prefs.apply_layout(Default::default());
                                            changed = true;
                                        }
                                    });
                                    ui.row().w_fill().items_center().children(|ui| {
                                        ui.text_input(&mut self.space_name)
                                            .placeholder("布局名称")
                                            .w_fill();
                                        let name = self.space_name.trim();
                                        if ui
                                            .button(if self.prefs.spaces.contains_key(name) {
                                                "更新布局"
                                            } else {
                                                "保存布局"
                                            })
                                            .disabled(name.is_empty())
                                            .small()
                                            .clicked()
                                        {
                                            self.prefs
                                                .spaces
                                                .insert(name.to_owned(), self.prefs.layout());
                                            self.space_name.clear();
                                            changed = true;
                                        }
                                    });
                                    for (name, space) in self.prefs.spaces.clone() {
                                        ui.row().w_fill().items_center().children(|ui| {
                                            ui.text(&name).w_fill();
                                            if ui.button("应用").small().clicked() {
                                                self.prefs.apply_layout(space);
                                                changed = true;
                                            }
                                            if mini(ui, "移除布局", Icon::Trash, false) {
                                                self.prefs.spaces.remove(&name);
                                                changed = true;
                                            }
                                        });
                                    }
                                });
                            }
                            2 => {
                                group(ui, |ui| {
                                    changed |= ui
                                        .switch(&mut self.prefs.online_tags, "NovelAI 词条联想")
                                        .label_left()
                                        .w_fill()
                                        .changed();
                                    changed |= ui
                                        .switch(&mut self.prefs.translate, "Google 在线补译")
                                        .label_left()
                                        .w_fill()
                                        .changed();
                                });
                                group(ui, |ui| {
                                    changed |= ui
                                        .switch(
                                            &mut self.prefs.auto_agent,
                                            "自动执行 Agent 的免费任务",
                                        )
                                        .label_left()
                                        .w_fill()
                                        .changed();
                                });
                            }
                            4 => {
                                changed |= commands::preferences(&mut self.prefs, ui);
                            }
                            _ => group(ui, |ui| {
                                ui.text(format!(
                                    "画师串  {}     角色  {}     自定义模板  {}",
                                    self.prefs.artists.len(),
                                    self.prefs.roles.len(),
                                    self.prefs.layouts.len()
                                ));
                                self.preference_files(ui)
                            }),
                        }
                        if changed {
                            self.save_settings()
                        }
                        if !self.message.is_empty() && matches!(self.options, 0 | 3) {
                            ui.text(&self.message).muted();
                        }
                    });
                });
            });
        });
    }

    fn store_alias(&mut self) {
        let url = self.url.trim();
        if url.is_empty() || manga_nai::address(Some(url)).is_err() {
            return;
        }
        if self.alias.trim().is_empty() {
            self.prefs.aliases.remove(url);
        } else {
            self.prefs
                .aliases
                .insert(url.to_owned(), self.alias.trim().to_owned());
        }
    }
    fn channel(&mut self, ui: &mut Ui<'_>) {
        let busy = self.busy();
        group(ui, |ui| {
            let mut pick = if self.new_gateway {
                String::from("new")
            } else {
                self.url.clone()
            };
            let mut routes = vec![(String::new(), "NovelAI 官方".to_string())];
            routes.extend(
                self.prefs
                    .gateways
                    .iter()
                    .map(|a| (a.clone(), self.prefs.aliases.get(a).unwrap_or(a).clone())),
            );
            ui.row().w_fill().items_center().gap(10).children(|ui| {
                ui.text("已存渠道");
                if ui
                    .select(&mut pick, &routes)
                    .placeholder("自定义网关")
                    .w_fill()
                    .changed()
                {
                    self.new_gateway = false;
                    self.alias = self.prefs.aliases.get(&pick).cloned().unwrap_or_default();
                    self.url = pick;
                    self.secret.clear()
                }
                if mini(ui, "添加网关", Icon::Plus, busy) {
                    self.alias.clear();
                    self.new_gateway = true;
                    self.url.clear();
                    self.secret.clear();
                    ui.clear_focus();
                }
            });
            if ui
                .text_input(&mut self.url)
                .placeholder(if self.new_gateway {
                    "新网关的 HTTPS 地址"
                } else {
                    "HTTPS 网关地址 · 留空为官方"
                })
                .w_fill()
                .changed()
            {
                self.secret.clear()
            }
            if self.new_gateway || !self.url.is_empty() {
                ui.row().gap(6).items_center().w_fill().children(|ui| {
                    ui.text_input(&mut self.alias)
                        .placeholder("渠道名称")
                        .w_fill();
                    if ui
                        .button("保存名称")
                        .small()
                        .disabled(!self.prefs.gateways.contains(&self.url))
                        .clicked()
                    {
                        self.store_alias();
                        self.save_settings()
                    }
                });
            }
            ui.text_input(&mut self.secret)
                .password()
                .placeholder("API Key · 留空沿用此渠道的已存凭据")
                .w_fill();
            ui.row().w_fill().gap(8).items_center().children(|ui| {
                if ui
                    .button("连接并查询额度")
                    .primary()
                    .disabled(busy || self.new_gateway && self.url.trim().is_empty())
                    .clicked()
                {
                    self.new_gateway = false;
                    self.store_alias();
                    self.connect((!self.url.trim().is_empty()).then(|| self.url.trim().to_owned()));
                }
                if ui
                    .button("移除记录")
                    .ghost()
                    .disabled(
                        busy || self.prefs.route.as_ref() == Some(&self.url)
                            || !self.prefs.gateways.contains(&self.url),
                    )
                    .clicked()
                {
                    self.prefs.aliases.remove(&self.url);
                    self.prefs.gateways.retain(|v| v != &self.url);
                    self.url = self.prefs.route.clone().unwrap_or_default();
                    self.alias = self
                        .prefs
                        .aliases
                        .get(&self.url)
                        .cloned()
                        .unwrap_or_default();
                    self.secret.clear();
                    self.save_settings()
                }
            });
        });
        group(ui, |ui| {
            ui.text(self.prefs.route.as_deref().unwrap_or("NovelAI 官方"))
                .font_semibold();
            if let Some((n, max)) = self.allowance().filter(|(_, m)| *m > 0.) {
                ui.text(format!(
                    "Opus   {n:.1} / {max:.1}         {} Anlas",
                    self.quota["balance"]
                ));
                ui.progress((n / max).clamp(0., 1.)).w_fill();
            } else if !self.quota.is_null() {
                ui.text(format!("余额   {} Anlas", self.quota["balance"]));
            }
            if ui
                .switch(&mut self.prefs.reconnect, "打开工程时自动连接")
                .label_left()
                .w_fill()
                .changed()
            {
                self.save_settings()
            }
        });
    }
}
