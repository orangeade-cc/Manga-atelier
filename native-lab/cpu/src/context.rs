use super::*;
impl Window {
    pub(super) fn copy_picture(&mut self, ui: &mut Ui<'_>) {
        let Some(panel) = self.ed.panel() else { return };
        let Some(name) = &panel.image else { return };
        let (name, crop) = (name.clone(), panel.crop);
        if copy_asset(ui, &mut self.ed, &name, crop) {
            self.copied = None;
        }
    }
    pub(super) fn context(&mut self, ui: &mut Ui<'_>, hit: &cpui::Response) {
        if ui.input().secondary
            && hit.hovered()
            && let Some((x, y)) = ui.pointer()
        {
            self.context_target = self.ed.action_at(x, y);
            if !matches!(self.context_target, Some(Action::Goto(_))) {
                let bubble =
                    matches!(self.tools.mode, Mode::Edit | Mode::Frames) && self.ed.grab(x, y);
                if bubble {
                    self.tools.mode = Mode::Edit;
                }
                self.ed.end_drag();
                if !bubble && let Some(Action::Panel(k)) = self.context_target {
                    self.ed.navigate(Action::Panel(k))
                }
            }
        }
        ui.context_menu(hit).children(|ui| {
            if let Some(Action::Goto(i)) = self.context_target {
                page_menu(ui, &mut self.ed, &mut self.tools, &mut self.studio, i);
                return;
            }
            if self.tools.mode == Mode::Edit
                && let Some(k) = self.ed.selected
                && let Some(b) = self.ed.page().bubbles.get(k).cloned()
            {
                if ui.menu_item("复制对象").icon(Icon::Files).clicked() {
                    self.copied = Some((self.ed.selected_objects(), None));
                }
                if ui.menu_item("创建副本").icon(Icon::Plus).clicked() {
                    self.ed.duplicate();
                    self.field_epoch += 1
                }
                layer_menu(ui, &mut self.ed, &b.id);
                if ui.menu_item("隐藏").icon(Icon::EyeOff).clicked() {
                    self.ed.layer_flag(k, false)
                }
                if ui.menu_item("锁定").clicked() {
                    self.ed.layer_flag(k, true)
                }
                if ui.menu_item("删除对象").icon(Icon::Trash).clicked() {
                    self.ed.remove_bubble()
                }
            } else if matches!(self.context_target, Some(Action::Panel(_))) || self.ed.page().whole
            {
                if ui
                    .menu_item(if self.ed.page().whole {
                        "重抽整页"
                    } else {
                        "重抽本格"
                    })
                    .icon(Icon::Play)
                    .clicked()
                {
                    self.tools.switch(&mut self.ed, Mode::Frames);
                    self.studio.section = Section::Main;
                    self.studio.submit(&self.ed, "manual")
                }
                if ui.menu_item("替换图片…").icon(Icon::Image).clicked() {
                    self.tools.switch(&mut self.ed, Mode::Frames);
                    self.studio.section = Section::Main;
                    ui.open_dialog("takes");
                }
                if !self.ed.page().whole
                    && let Some(id) = self.ed.panel().map(|f| f.id.clone())
                {
                    layer_menu(ui, &mut self.ed, &id);
                }
                let missing = self.ed.panel().is_none_or(|f| f.image.is_none());
                if ui
                    .menu_item("复制图片")
                    .icon(Icon::Image)
                    .disabled(missing)
                    .clicked()
                {
                    self.copy_picture(ui)
                }
                if ui.menu_item("用这张图做封面").disabled(missing).clicked() {
                    self.ed.supplement("封面")
                }
                if !self.ed.page().whole {
                    if ui.menu_item("复制画格").icon(Icon::Files).clicked() {
                        self.copied = Some((vec![], self.ed.panel().cloned()))
                    }
                    if ui.menu_item("创建画格副本").icon(Icon::Plus).clicked() {
                        self.ed.add_frame(true)
                    }
                    if ui.menu_item("删除画格").icon(Icon::Trash).clicked() {
                        self.ed.delete_frame()
                    }
                }
            }
            if ui.menu_item("图层").icon(Icon::Layers).clicked() {
                self.dock.open = !self.dock.open
            }
            if ui.menu_item("分镜模板").icon(Icon::Film).clicked() {
                self.studio.section = Section::Templates
            }
            if ui.menu_item("选页重绘").icon(Icon::Checklist).clicked() {
                self.studio.section = Section::Batch
            }
        });
    }
}

pub(super) fn copy_asset(
    ui: &mut Ui<'_>,
    ed: &mut Editor,
    name: &str,
    crop: Option<[f64; 4]>,
) -> bool {
    let png = if crop.is_some() {
        atelier_native_lab::media::crop_data(&ed.root.join("assets").join(name), crop)
            .ok()
            .map(|v| v.0)
    } else {
        atelier_native_lab::original_png(&ed.root, name)
    };
    if let Some(image) = png.and_then(cpui::ClipboardImage::from_png) {
        ui.copy_image(image);
        return true;
    } else {
        ed.error = "图片读取失败".into()
    }
    false
}

pub(super) fn page_menu(
    ui: &mut Ui<'_>,
    ed: &mut Editor,
    tools: &mut Tools,
    studio: &mut Studio,
    i: usize,
) -> bool {
    if i >= ed.source.book.pages.len() {
        return false;
    }
    let action = if ui.menu_item("打开此页").icon(Icon::Eye).clicked() {
        0
    } else if ui.menu_item("在后面插入新页").icon(Icon::Plus).clicked() {
        1
    } else if ui.menu_item("复制此页").icon(Icon::Files).clicked() {
        2
    } else if ui.menu_item("选格重画…").icon(Icon::Redo).clicked() {
        3
    } else if ui
        .menu_item("导出此页…")
        .disabled(tools.busy())
        .icon(Icon::Download)
        .clicked()
    {
        4
    } else if ui
        .menu_item("留版并删除此页")
        .icon(Icon::Trash)
        .disabled(ed.source.book.pages.len() < 2)
        .clicked()
    {
        5
    } else {
        return false;
    };
    ed.navigate(Action::Goto(i));
    match action {
        1 => ed.insert(false),
        2 => ed.insert(true),
        3 => studio.redraw_page(ed.page()),
        4 => {
            studio.section = Section::Main;
            tools.export_page(ed, ui)
        }
        5 => ed.remove_page(),
        _ => {}
    }
    true
}

fn layer_menu(ui: &mut Ui<'_>, ed: &mut Editor, id: &str) {
    let ids = atelier_native_lab::letters::stack(ed.page());
    let Some(k) = ids.iter().position(|s| *s == id) else {
        return;
    };
    let last = ids.len() - 1;
    for (name, target, icon) in [
        ("置于顶层", last, Icon::Layers),
        ("上移一层", (k + 1).min(last), Icon::ChevronUp),
        ("下移一层", k.saturating_sub(1), Icon::ChevronDown),
        ("置于底层", 0, Icon::Layers),
    ] {
        if ui
            .menu_item(name)
            .icon(icon)
            .disabled(k == target)
            .clicked()
        {
            ed.place_layer(id, target);
        }
    }
}
