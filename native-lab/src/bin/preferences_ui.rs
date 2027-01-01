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
#[derive(Default)]
pub(super) struct Navigation {
    back: Vec<usize>,
    forward: Vec<usize>,
    query: String,
    recorder: commands::Recorder,
}
impl Studio {
    pub fn preferences_dialog(&mut self, ui: &mut Ui<'_>, side: f32, bytes: usize) -> bool {
        let nav = [
            (
                "生图渠道",
                Icon::Link,
                0x1976ec,
                "网关 官方 密钥 key 地址 额度",
            ),
            (
                "通用",
                Icon::Gear,
                0x798493,
                "外观 系统 浅色 深色 自动保存 吸附 对齐",
            ),
            (
                "提示词与 Agent",
                Icon::PenTool,
                0xed8736,
                "翻译 联想 词条 自动 任务",
            ),
            ("偏好文件", Icon::FolderOpen, 0x67849a, "导入 导出 备份"),
            ("快捷键", Icon::Edit, 0x7d8b9a, "键盘 命令 快捷"),
            ("工作区", Icon::Layers, 0x2481e9, "面板 布局 缩略图"),
            (
                "创作预设",
                Icon::Palette,
                0x8461d6,
                "画师 颜色 默认 字体 气泡",
            ),
            ("图片缓存", Icon::Image, 0x24977e, "内存 图片 预读"),
        ];
        if !ui.is_dialog_open("preferences") {
            self.secret.clear();
            self.nav = Default::default();
            return false;
        }
        if ui.dialog_dismissed("preferences") {
            self.secret.clear();
        }
        let mut clear = false;
        let (w, h) = ui.window_size();
        ui.dialog("preferences")
            .w((w - 60.).clamp(700., 894.))
            .children(|ui| {
                let rail = ui.theme().muted;
                let accent = Color::hex(0x0975e8);
                ui.row()
                    .w_fill()
                    .h((h - 100.).clamp(400., 588.))
                    .gap(22)
                    .children(|ui| {
                        ui.column()
                            .h_fill()
                            .w(212)
                            .bg(rail)
                            .rounded_lg()
                            .p(12)
                            .gap(8)
                            .children(|ui| {
                                ui.row().w_fill().items_center().gap(4).children(|ui| {
                                    ui.heading("设置").w_fill();
                                    if mini(ui, "后退", Icon::ChevronLeft, self.nav.back.is_empty())
                                        && let Some(i) = self.nav.back.pop()
                                    {
                                        self.nav.forward.push(self.options);
                                        self.options = i;
                                        self.nav.query.clear();
                                    }
                                    if mini(
                                        ui,
                                        "前进",
                                        Icon::ChevronRight,
                                        self.nav.forward.is_empty(),
                                    ) && let Some(i) = self.nav.forward.pop()
                                    {
                                        self.nav.back.push(self.options);
                                        self.options = i;
                                        self.nav.query.clear();
                                    }
                                });
                                ui.text_input(&mut self.nav.query)
                                    .placeholder("搜索设置")
                                    .clearable()
                                    .w_fill();
                                ui.scroll().fill().gap(3).children(|ui| {
                                    let q = self.nav.query.trim().to_lowercase();
                                    let mut matched = false;
                                    for i in [1, 5, 4, 6, 2, 7, 3, 0] {
                                        let (name, icon, tint, keywords) = nav[i];
                                        if !format!("{name} {keywords}").to_lowercase().contains(&q)
                                        {
                                            continue;
                                        }
                                        if q.is_empty() && matches!(i, 1 | 6 | 0) {
                                            ui.row().px(8).h(29).items_center().children(|ui| {
                                                ui.text(match i {
                                                    1 => "工作台",
                                                    6 => "创作",
                                                    _ => "连接",
                                                })
                                                .muted();
                                            });
                                        }
                                        matched = true;
                                        let active = self.options == i;
                                        let fg = if active {
                                            Color::hex(0xffffff)
                                        } else {
                                            ui.theme().foreground
                                        };
                                        let (_, r) = ui
                                            .row()
                                            .w_fill()
                                            .h(38)
                                            .px(8)
                                            .gap(10)
                                            .items_center()
                                            .rounded_md()
                                            .bg(if active { accent } else { rail })
                                            .children_with_response(|ui| {
                                                ui.column()
                                                    .w(24)
                                                    .h(24)
                                                    .p(0)
                                                    .rounded_sm()
                                                    .bg(Color::hex(tint))
                                                    .items_center()
                                                    .justify_center()
                                                    .children(|ui| {
                                                        ui.icon(icon)
                                                            .size(16)
                                                            .text_color(Color::hex(0xffffff));
                                                    });
                                                ui.text(name).text_color(fg);
                                            });
                                        if r.clicked() {
                                            if !active {
                                                self.nav.back.push(self.options);
                                                self.nav.forward.clear();
                                                self.options = i;
                                            }
                                            self.nav.query.clear();
                                            ui.clear_focus();
                                        }
                                    }
                                    if !matched {
                                        ui.text("没有匹配的设置").muted();
                                    }
                                });
                            });
                        ui.column().fill().gap(12).children(|ui| {
                            ui.row()
                                .w_fill()
                                .h(40)
                                .items_center()
                                .gap(10)
                                .children(|ui| {
                                    ui.heading(nav[self.options].0).w_fill();
                                    if ui.button("完成").small().primary().w(68).clicked() {
                                        self.secret.clear();
                                        ui.close_dialog("preferences");
                                    }
                                });
                            ui.key(("setting-section", self.options), |ui| {
                                ui.scroll().fill().gap(13).children(|ui| {
                                    let mut changed = false;
                                    match self.options {
                                        0 => self.channel(ui),
                                        1 => {
                                            group(ui, |ui| {
                                                ui.row().w_fill().items_center().children(|ui| {
                                                    ui.text("外观").w_fill();
                                                    let mut mode = if self.prefs.system_theme {
                                                        2
                                                    } else {
                                                        usize::from(self.prefs.dark)
                                                    };
                                                    if ui.segmented(&mut mode).children(|g| {
                                                        g.item(0, "浅色");
                                                        g.item(1, "深色");
                                                        g.item(2, "跟随系统");
                                                    }) {
                                                        self.prefs.system_theme = mode == 2;
                                                        self.prefs.dark = mode == 1;
                                                        changed = true;
                                                    }
                                                });
                                            });
                                            group(ui, |ui| {
                                                let mut snap = self.prefs.snap.unwrap_or(true);
                                                if ui.switch(&mut snap, "拖动时吸附对齐").changed()
                                                {
                                                    self.prefs.snap = Some(snap);
                                                    changed = true;
                                                }
                                                let mut period = self.prefs.autosave.unwrap_or(5);
                                                ui.row().gap(10).w_fill().items_center().children(
                                                    |ui| {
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
                                                    },
                                                );
                                            });
                                            ui.text("工程与素材").font_semibold();
                                            group(ui, |ui| {
                                                for (name, n) in [
                                                    ("最近工程", self.prefs.recent.len()),
                                                    ("本地文件夹", self.prefs.folders.len()),
                                                    ("收藏画师串", self.prefs.artists.len()),
                                                    ("角色库", self.prefs.roles.len()),
                                                ] {
                                                    ui.row().w_fill().children(|ui| {
                                                        ui.text(name).w_fill();
                                                        ui.text(n).muted();
                                                    });
                                                }
                                            });
                                        }
                                        5 => {
                                            ui.text("面板尺寸").font_semibold();
                                            group(ui, |ui| {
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
                                                if ui
                                                    .slider(&mut width, 304.0..=520.0)
                                                    .w_fill()
                                                    .changed()
                                                {
                                                    self.prefs.sidebar = Some(width.round());
                                                    changed = true;
                                                }
                                                ui.row().w_fill().items_center().children(|ui| {
                                                    ui.text("页栏缩略图").w_fill();
                                                    let mut rows = self.prefs.rows.unwrap_or(5);
                                                    if ui
                                                        .select(
                                                            &mut rows,
                                                            &[
                                                                (3, "大"),
                                                                (5, "标准"),
                                                                (7, "小"),
                                                                (9, "紧凑"),
                                                            ],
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
                                                    if ui
                                                        .button("恢复默认")
                                                        .small()
                                                        .ghost()
                                                        .clicked()
                                                    {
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
                                                        .button(
                                                            if self.prefs.spaces.contains_key(name)
                                                            {
                                                                "更新布局"
                                                            } else {
                                                                "保存布局"
                                                            },
                                                        )
                                                        .disabled(name.is_empty())
                                                        .small()
                                                        .clicked()
                                                    {
                                                        self.prefs.spaces.insert(
                                                            name.to_owned(),
                                                            self.prefs.layout(),
                                                        );
                                                        self.space_name.clear();
                                                        changed = true;
                                                    }
                                                });
                                                for (name, space) in self.prefs.spaces.clone() {
                                                    ui.row().w_fill().items_center().children(
                                                        |ui| {
                                                            ui.text(&name).w_fill();
                                                            if ui.button("应用").small().clicked()
                                                            {
                                                                self.prefs.apply_layout(space);
                                                                changed = true;
                                                            }
                                                            if mini(
                                                                ui,
                                                                "移除布局",
                                                                Icon::Trash,
                                                                false,
                                                            ) {
                                                                self.prefs.spaces.remove(&name);
                                                                changed = true;
                                                            }
                                                        },
                                                    );
                                                }
                                            });
                                        }
                                        2 => {
                                            group(ui, |ui| {
                                                changed |= ui
                                                    .switch(
                                                        &mut self.prefs.online_tags,
                                                        "NovelAI 词条联想",
                                                    )
                                                    .label_left()
                                                    .w_fill()
                                                    .changed();
                                                changed |= ui
                                                    .switch(&mut self.prefs.translate, "在线补译")
                                                    .label_left()
                                                    .w_fill()
                                                    .changed();
                                                if self.prefs.translate {
                                                    changed |= ui
                                                        .segmented(&mut self.prefs.bing)
                                                        .w_fill()
                                                        .children(|g| {
                                                            g.item(false, "Google");
                                                            g.item(true, "Bing");
                                                        });
                                                    if self.prefs.bing
                                                        && std::env::var_os("AZURE_TRANSLATOR_KEY")
                                                            .is_none()
                                                    {
                                                        ui.text("需要 Microsoft Translator 密钥")
                                                            .muted();
                                                    }
                                                }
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
                                        6 => {
                                            ui.text("默认画师串").font_semibold();
                                            group(ui, |ui| {
                                                let mut options = vec![(None, "无".to_string())];
                                                options.extend(self.prefs.artists.iter().map(
                                                    |a| (Some(a.name.clone()), a.name.clone()),
                                                ));
                                                changed |= ui
                                                    .select(
                                                        &mut self.prefs.default_artist,
                                                        &options,
                                                    )
                                                    .w_fill()
                                                    .changed();
                                            });
                                            ui.text("新建气泡").font_semibold();
                                            group(ui, |ui| {
                                                let mut st = self
                                                    .prefs
                                                    .default_style
                                                    .clone()
                                                    .unwrap_or_else(default_style);
                                                let original = st.clone();
                                                ui.row().w_fill().items_center().children(|ui| {
                                                    ui.text("排向").w_fill();
                                                    ui.segmented(&mut st.horizontal).children(
                                                        |g| {
                                                            g.item(false, "竖排");
                                                            g.item(true, "横排");
                                                        },
                                                    );
                                                });
                                                ui.row().w_fill().gap(12).items_center().children(
                                                    |ui| {
                                                        ui.text("字号");
                                                        ui.slider(&mut st.size, 6..=120).w_fill();
                                                        ui.text(format!("{} px", st.size));
                                                    },
                                                );
                                                ui.row().w_fill().gap(12).items_center().children(
                                                    |ui| {
                                                        typeset::swatch(ui, "字色", &mut st.color);
                                                        ui.text("").w_fill();
                                                        typeset::swatch(ui, "填充", &mut st.fill);
                                                    },
                                                );
                                                ui.switch(&mut st.tail, "显示尾巴")
                                                    .label_left()
                                                    .w_fill();
                                                if st != original {
                                                    self.prefs.default_style = Some(st);
                                                    changed = true;
                                                }
                                                if ui
                                                    .button("恢复默认气泡")
                                                    .small()
                                                    .ghost()
                                                    .clicked()
                                                {
                                                    self.prefs.default_style = None;
                                                    changed = true;
                                                }
                                            });
                                        }
                                        7 => {
                                            ui.text("当前工程").font_semibold();
                                            group(ui, |ui| {
                                                ui.row().w_fill().items_center().children(|ui| {
                                                    ui.text("页面与解码缓存").w_fill();
                                                    ui.text(format!(
                                                        "{:.1} MB",
                                                        bytes as f64 / 1048576.
                                                    ))
                                                    .muted();
                                                });
                                                ui.row().w_fill().items_center().children(|ui| {
                                                    let mut n = self.prefs.prefetch.unwrap_or(3);
                                                    ui.text("相邻页预读").w_fill();
                                                    if ui
                                                        .select(
                                                            &mut n,
                                                            &[
                                                                (0, "关闭"),
                                                                (1, "前进方向 1 页"),
                                                                (2, "前后各 1 页"),
                                                                (3, "前后共 3 页"),
                                                            ],
                                                        )
                                                        .w(184)
                                                        .changed()
                                                    {
                                                        self.prefs.prefetch = Some(n);
                                                        changed = true;
                                                    }
                                                });
                                                if ui.button("清空图片缓存").small().clicked()
                                                {
                                                    clear = true;
                                                }
                                            });
                                        }
                                        4 => {
                                            changed |= commands::preferences(
                                                &mut self.prefs,
                                                ui,
                                                &mut self.nav.recorder,
                                            );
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
                                })
                            });
                        });
                    });
            });
        clear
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
        ui.text("连接配置").font_semibold();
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
                ui.text("已存渠道").w(72);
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
            ui.row().w_fill().items_center().gap(10).children(|ui| {
                ui.text("网关地址").w(72);
                if ui
                    .text_input(&mut self.url)
                    .placeholder(if self.new_gateway {
                        "https://"
                    } else {
                        "留空使用 NovelAI 官方"
                    })
                    .w_fill()
                    .changed()
                {
                    self.secret.clear()
                }
            });
            if self.new_gateway || !self.url.is_empty() {
                ui.row().gap(6).items_center().w_fill().children(|ui| {
                    ui.text("显示名称").w(76);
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
            ui.row().w_fill().items_center().gap(10).children(|ui| {
                ui.text("API Key").w(72);
                ui.text_input(&mut self.secret)
                    .password()
                    .placeholder(if self.new_gateway {
                        "输入此渠道的密钥"
                    } else {
                        "留空沿用此渠道的已存凭据"
                    })
                    .w_fill();
            });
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
        ui.text("当前渠道与额度").font_semibold();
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
