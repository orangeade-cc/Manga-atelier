use super::*;
use atelier_native_lab::media;
use std::sync::mpsc::{self, Receiver};
#[derive(Default)]
pub struct Fonts {
    pending: Option<Receiver<Result<String, String>>>,
    names: Vec<String>,
    query: String,
    status: String,
    samples: std::collections::HashMap<(String, bool), Option<cpui::Bitmap>>,
}
impl Fonts {
    pub fn sample(&mut self, ui: &mut Ui<'_>, name: &str) {
        let dark = ui.theme().is_dark();
        let tile = self.samples.entry((name.into(), dark)).or_insert_with(|| {
            let raw = media::font_sample(name, dark)?;
            cpui::Bitmap::from_rgba(raw.width(), raw.height(), raw.into_raw())
        });
        if let Some(img) = tile {
            ui.image(img).size(126, 25);
        }
    }
    pub fn open(&mut self) {
        self.samples.clear();
        self.names = media::font_names();
        self.query.clear()
    }
    pub fn ui(&mut self, ed: &mut Editor, studio: &mut Studio, ui: &mut Ui<'_>, input: &mut bool) {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(result) => {
                    self.status = result.unwrap_or_else(|e| e);
                    self.pending = None;
                    self.open()
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ui.request_repaint_after(Duration::from_millis(150))
                }
                Err(_) => {
                    self.pending = None;
                    self.status = "字体下载中断".into()
                }
            }
        }
        ui.heading("字体");
        *input = ui
            .text_input(&mut self.query)
            .placeholder("搜索字体")
            .w_fill()
            .response()
            .focused();
        let selected = ed
            .selected
            .and_then(|k| ed.page().bubbles.get(k))
            .and_then(|b| b.style.as_ref()?.font.clone())
            .unwrap_or_else(|| "微软雅黑".into());
        let mut names = ["微软雅黑", "宋体", "黑体", "楷体", "Arial"]
            .into_iter()
            .chain(self.names.clone().iter().map(String::as_str))
            .map(str::to_string)
            .collect::<Vec<_>>();
        names.sort_by_key(|v| !studio.prefs.favorites.iter().any(|name| name == v));
        let surface = ui.theme().surface;
        for name in names.iter().map(String::as_str) {
            if !name.to_lowercase().contains(&self.query.to_lowercase()) {
                continue;
            }
            ui.row()
                .gap(5)
                .p(5)
                .rounded_md()
                .bg(surface)
                .w_fill()
                .items_center()
                .children(|ui| {
                    self.sample(ui, name);
                    let b = ui.button(name).w_fill();
                    if (if selected == name {
                        b.primary()
                    } else {
                        b.ghost()
                    })
                    .clicked()
                    {
                        ed.edit(false, |b| {
                            b.style.get_or_insert_with(default_style).font = Some(name.to_owned())
                        });
                        studio.section = Section::Main;
                    }
                    let pinned = studio.prefs.favorites.iter().any(|v| v == name);
                    if ui
                        .button(if pinned { "★" } else { "☆" })
                        .small()
                        .ghost()
                        .clicked()
                    {
                        if pinned {
                            studio.prefs.favorites.retain(|v| v != name)
                        } else {
                            studio.prefs.favorites.push(name.to_owned())
                        }
                        studio.save_settings()
                    }
                });
        }
        if ui.button("导入字体…").w_fill().clicked() {
            ui.show_file_dialog(
                "fonts",
                cpui::FileDialog::open_files().filter("字体", &["ttf", "otf", "ttc"]),
            )
        }
        if let Some(paths) = ui.file_dialog_result("fonts") {
            for path in paths {
                let name = path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string();
                match std::fs::read(path)
                    .map_err(|e| e.to_string())
                    .and_then(|v| media::install_font(&name, v))
                {
                    Ok(()) => self.status = format!("已导入 {name}"),
                    Err(e) => {
                        self.status = e;
                        break;
                    }
                }
            }
            self.open();
        }
        ui.text("可下载字体").muted();
        for (id, name) in [
            ("mashanzheng", "马善政毛笔楷书"),
            ("zcoolkuaile", "站酷快乐体"),
            ("longcang", "龙藏体"),
        ] {
            if self.names.iter().any(|n| n == name) {
                continue;
            }
            if ui
                .button(format!("↓  {name}"))
                .w_fill()
                .disabled(self.pending.is_some())
                .clicked()
            {
                let (tx, rx) = mpsc::channel();
                self.pending = Some(rx);
                self.status = format!("下载中 · {name}");
                std::thread::spawn(move || {
                    let result = manga_nai::runtime()
                        .and_then(|rt| rt.block_on(manga_nai::download_font(id.into())))
                        .and_then(|v| media::install_font(name, v))
                        .map(|()| format!("已下载 {name}"));
                    let _ = tx.send(result);
                });
                ui.request_repaint()
            }
        }
        if !self.status.is_empty() {
            ui.text(&self.status).muted();
        }
    }
}
