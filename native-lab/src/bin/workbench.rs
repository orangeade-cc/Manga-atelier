use super::*;
impl Window {
    pub(super) fn bottom_tools(&mut self, ui: &mut Ui<'_>, width: f32) {
        let rail = self.ed.view.rail;
        let bg = ui.theme().surface;
        let line = ui.theme().border;
        let i = self.ed.view.index;
        let n = self.ed.source.book.pages.len();
        ui.row().w_fill().h(68).gap(0).bg(bg).children(|ui| {
            ui.column().w(rail).gap(2).items_center().children(|ui| {
                ui.row().items_center().gap(4).h(30).children(|ui| {
                    let add = ui
                        .button(if rail < 160. { "" } else { "附加页" })
                        .icon(Icon::Image)
                        .small()
                        .ghost()
                        .response();
                    ui.popover(&add).children(|ui| {
                        ui.column().w(145).children(|ui| {
                            for name in ["封面", "警告", "篇末关注"] {
                                if ui
                                    .button(name)
                                    .ghost()
                                    .w_fill()
                                    .disabled(
                                        name == "封面"
                                            && self.ed.panel().is_none_or(|f| f.image.is_none()),
                                    )
                                    .clicked()
                                {
                                    self.ed.supplement(name);
                                    ui.close_popover();
                                }
                            }
                        });
                    });
                    if ui
                        .button(if rail < 160. { "" } else { "看图" })
                        .small()
                        .ghost()
                        .icon(Icon::Eye)
                        .disabled(self.studio.busy() || self.tools.busy())
                        .clicked()
                    {
                        self.reading = true;
                    }
                });
                ui.row().items_center().gap(0).h(32).children(|ui| {
                    if mini(ui, "新页", Icon::Plus, false) {
                        self.ed.insert(false)
                    }
                    if mini(ui, "复制此页", Icon::Files, false) {
                        self.ed.insert(true)
                    }
                    if rail >= 140. && mini(ui, "上移", Icon::ChevronUp, i == 0) {
                        self.ed.move_page(i, i - 1)
                    }
                    if rail >= 140. && mini(ui, "下移", Icon::ChevronDown, i + 1 >= n) {
                        self.ed.move_page(i, i + 1)
                    }
                    if mini(ui, "留版并删除此页", Icon::Trash, n < 2) {
                        self.ed.remove_page()
                    }
                });
            });
            ui.column().w(1).h_fill().bg(line).children(|_| {});
            ui.column().w_fill().gap(0).children(|ui| {
                ui.row()
                    .h(38)
                    .w_fill()
                    .justify_center()
                    .items_center()
                    .gap(6)
                    .children(|ui| {
                        for (name, icon, id) in [
                            ("页面", Icon::Folders, "page"),
                            ("模板", Icon::Files, "template"),
                            ("加格", Icon::Plus, "add"),
                            ("气泡", Icon::Callout, "bubble"),
                        ] {
                            let b = ui
                                .button(name)
                                .icon(icon)
                                .ghost()
                                .small()
                                .disabled(id == "add" && self.ed.page().whole);
                            if (if width - rail < 310. {
                                b.icon_only().tooltip(name)
                            } else {
                                b
                            })
                            .clicked()
                            {
                                match id {
                                    "page" => {
                                        self.studio.page_title = self.ed.page().title.clone();
                                        self.studio.page_size =
                                            [self.ed.page().width, self.ed.page().height];
                                        ui.open_dialog("page-info")
                                    }
                                    "add" => {
                                        self.run_action("frame", ui);
                                        self.ed.add_frame(false)
                                    }
                                    _ => self.run_action(id, ui),
                                }
                            }
                        }
                    });
                ui.row()
                    .h(26)
                    .w_fill()
                    .px(12)
                    .items_center()
                    .children(|ui| {
                        let p = self.ed.page();
                        ui.text(format!("{} × {} px", p.width, p.height))
                            .muted()
                            .text_size(12)
                            .w_fill();
                        ui.text(format!(
                            "{} / {}",
                            self.ed.view.index + 1,
                            self.ed.source.book.pages.len()
                        ))
                        .muted()
                        .text_size(12);
                    });
            });
        });
    }
    pub(super) fn page_dialog(&mut self, ui: &mut Ui<'_>) {
        ui.dialog("page-info").w(404).children(|ui| {
            ui.row().w_fill().items_center().children(|ui| {
                ui.heading("页面").w_fill();
                if mini(ui, "关闭", Icon::Close, false) {
                    ui.close_dialog("page-info");
                }
            });
            let field = ui
                .text_input(&mut self.studio.page_title)
                .placeholder("页面标题")
                .w_fill()
                .response();
            ui.focus_on_open(&field);
            ui.row().w_fill().items_center().gap(8).children(|ui| {
                for (label, size) in ["宽度", "高度"].into_iter().zip(&mut self.studio.page_size)
                {
                    ui.text(label);
                    ui.number_input(size, 64..=16384).suffix("px").w_fill();
                }
            });
            ui.row().w_fill().items_center().children(|ui| {
                let p = self.ed.page();
                ui.text(format!(
                    "{} × {} px  ·  {} 格",
                    p.width,
                    p.height,
                    p.panels.len()
                ))
                .muted()
                .w_fill();
                let name = self.studio.page_title.trim();
                if (ui
                    .button("保存")
                    .primary()
                    .disabled(name.is_empty())
                    .clicked()
                    || field.submitted())
                    && !name.is_empty()
                {
                    let [width, height] = self.studio.page_size;
                    self.ed.change(|p| {
                        p.title = name.to_string();
                        p.width = width;
                        p.height = height;
                    });
                    ui.close_dialog("page-info");
                }
            });
        });
    }
    pub(super) fn versions_dialog(&mut self, ui: &mut Ui<'_>) {
        if !ui.is_dialog_open("versions") {
            self.studio.restore = None;
            return;
        }
        let height = (ui.window_size().1 - 380.).clamp(132., 320.);
        ui.dialog("versions").w(620).children(|ui| {
            ui.row().w_fill().items_center().children(|ui| {
                ui.heading("版本与精简归档").w_fill();
                if mini(ui, "关闭", Icon::Close, false) {
                    ui.close_dialog("versions");
                }
            });
            ui.separator();
            ui.row().w_fill().items_center().children(|ui| {
                let r = ui
                    .text_input(&mut self.studio.version_name)
                    .placeholder("版本名")
                    .w_fill()
                    .response();
                let name = self.studio.version_name.trim();
                if (ui
                    .button("保存版本")
                    .primary()
                    .disabled(name.is_empty())
                    .clicked()
                    || r.submitted())
                    && !name.is_empty()
                    && self.ed.named_checkpoint(name)
                {
                    self.studio.version_name.clear();
                    self.studio.restore = None;
                }
            });
            if let Ok(history) = self.ed.history() {
                ui.scroll().w_fill().h(height).gap(3).children(|ui| {
                    for h in history {
                        let active = h.revision == self.ed.revision;
                        let date = chrono::NaiveDateTime::parse_from_str(
                            &h.created_utc,
                            "%Y-%m-%d %H:%M:%S",
                        )
                        .map(|dt| {
                            dt.and_utc()
                                .with_timezone(&chrono::Local)
                                .format("%Y/%m/%d %H:%M:%S")
                                .to_string()
                        })
                        .unwrap_or(h.created_utc);
                        ui.row()
                            .w_fill()
                            .h(39)
                            .items_center()
                            .gap(8)
                            .children(|ui| {
                                ui.text(format!("v{}", h.revision)).muted().w(44);
                                ui.text(if active && self.ed.dirty() {
                                    "当前工作稿".into()
                                } else {
                                    h.message.chars().take(18).collect::<String>()
                                })
                                .w_fill();
                                ui.text(date).text_size(12).muted();
                                let confirm = self.studio.restore == Some(h.revision);
                                if ui
                                    .button(if confirm { "确认恢复" } else { "恢复" })
                                    .small()
                                    .ghost()
                                    .disabled(active || self.studio.busy())
                                    .clicked()
                                {
                                    if confirm {
                                        self.ed.restore(h.revision);
                                        self.studio.restore = None;
                                        self.field_epoch += 1;
                                        ui.close_dialog("versions");
                                    } else {
                                        self.studio.restore = Some(h.revision);
                                    }
                                }
                            });
                        ui.separator();
                    }
                });
            }
            if ui
                .checkbox(&mut self.studio.prefs.notes, "另存未采用候选的生成参数")
                .changed()
            {
                self.studio.save_settings();
            }
            if ui
                .button("精简另存")
                .primary()
                .disabled(self.tools.busy() || self.studio.busy())
                .clicked()
            {
                ui.show_file_dialog("archive-version", cpui::FileDialog::open_folder());
            }
            if let Some(dir) = ui
                .file_dialog_result("archive-version")
                .and_then(|v| v.first())
                && self.ed.save()
            {
                let out = dir.join(format!("Archive-r{}", self.ed.revision));
                self.tools.notice = match manga_core::archive(
                    &self.ed.root,
                    &out,
                    self.ed.revision,
                    self.studio.prefs.notes,
                ) {
                    Ok(_) => format!("已归档到 {}", out.display()),
                    Err(e) => e.to_string(),
                };
            }
            if !self.ed.error.is_empty() {
                ui.text(&self.ed.error);
            } else if !self.tools.notice.is_empty() {
                ui.text(&self.tools.notice).muted();
            }
        });
    }
}
