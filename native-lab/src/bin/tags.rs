use super::*;
use manga_nai::tags;
use std::{
    sync::mpsc::{Receiver, channel},
    time::Instant,
};
#[derive(Default)]
struct Matches {
    glosses: Vec<String>,
    suggestions: Vec<String>,
}
#[derive(Default)]
pub struct Hints {
    caret: usize,
    text: String,
    focused: bool,
    online: (bool, bool),
    at: Option<Instant>,
    pending: Option<Receiver<Matches>>,
    result: Matches,
}
impl Hints {
    pub fn show(
        &mut self,
        ui: &mut Ui<'_>,
        text: &mut String,
        prefs: &studio::Preferences,
        model: &str,
        field: &cpui::Response,
    ) {
        let focused = field.focused();
        if focused
            && let Some(sel) = ui.text_selection(field)
            && self.caret != sel.caret
        {
            self.caret = sel.caret;
            self.at = Some(Instant::now());
            self.result.suggestions.clear();
        }
        let (range, query) = completion(text, self.caret);
        let online = prefs.translate;
        let settings = (online, prefs.online_tags);
        if focused && !self.focused {
            self.at = Some(Instant::now());
        }
        if self.text != *text || self.online != settings {
            self.online = settings;
            self.at = Some(Instant::now());
            self.text = text.clone();
            self.result = Matches::default();
        }
        let show_suggestions = focused || self.focused;
        self.focused = focused || (self.focused && ui.input().down);
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(result) => {
                    self.pending = None;
                    if self.at.is_none() {
                        self.result = result
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.pending = None,
                Err(_) => {}
            }
        }
        if self
            .at
            .is_some_and(|t| t.elapsed() >= Duration::from_millis(320))
            && self.pending.is_none()
        {
            let terms: Vec<_> = groups(text)
                .map(|(_, t)| weight(t).0.to_lowercase())
                .collect();
            self.at = None;
            let remote = focused && prefs.online_tags && query.chars().count() >= 2;
            let route = prefs.route.clone();
            let model = model.to_owned();
            let (tx, rx) = channel();
            self.pending = Some(rx);
            std::thread::spawn(move || {
                let mut glosses = tags::lookup(terms.clone());
                let mut suggestions: Vec<String> = if focused && query.chars().count() >= 2 {
                    tags::suggest(query.clone(), None)
                        .into_iter()
                        .take(4)
                        .map(|t| t.0.to_owned())
                        .collect()
                } else {
                    vec![]
                };
                if remote
                    && let Ok(rt) = manga_nai::runtime()
                    && let Ok(mut names) =
                        rt.block_on(manga_nai::suggest_nai(route, String::new(), model, query))
                {
                    names.extend(suggestions);
                    let mut seen = std::collections::HashSet::new();
                    names.retain(|n| seen.insert(n.clone()));
                    names.truncate(5);
                    suggestions = names;
                }
                if online {
                    let missing: Vec<_> = terms
                        .iter()
                        .enumerate()
                        .filter(|(i, t)| glosses[*i].is_empty() && t.len() < 250)
                        .take(8)
                        .collect();
                    if !missing.is_empty()
                        && let Ok(rt) = manga_nai::runtime()
                        && let Ok(rows) = rt.block_on(tags::translate_terms(
                            &missing
                                .iter()
                                .map(|(_, t)| (*t).clone())
                                .collect::<Vec<_>>(),
                        ))
                    {
                        for ((i, _), s) in missing.into_iter().zip(rows) {
                            glosses[i] = s
                        }
                    }
                }

                let _ = tx.send(Matches {
                    glosses,
                    suggestions,
                });
            });
        }
        if self.pending.is_some() || self.at.is_some() {
            ui.request_repaint_after(Duration::from_millis(120))
        }
        let mut update = None;
        if !text.trim().is_empty() {
            // Keep the actor selector stationary while background translations arrive.
            let height = if groups(text).take(3).count() <= 2 {
                46
            } else {
                88
            };
            ui.scroll().w_fill().h(height).children(|ui| {
                ui.flow().w_fill().gap(4).children(|ui| {
                    for (index, (range, raw)) in groups(text).enumerate() {
                        let gloss = self.result.glosses.get(index).filter(|v| !v.is_empty());
                        let short = if raw.chars().count() > 24 {
                            format!("{}…", raw.chars().take(23).collect::<String>())
                        } else {
                            raw.to_owned()
                        };
                        let response = if let Some(g) = gloss {
                            let bg = ui.theme().secondary;
                            let fixed = g.chars().take(14).collect::<String>();
                            let (_, r) = ui
                                .column()
                                .gap(1)
                                .px(7)
                                .py(3)
                                .bg(bg)
                                .rounded_sm()
                                .children_with_response(|ui| {
                                    ui.text(&short).text_size(12);
                                    ui.text(fixed).text_size(12).muted();
                                });
                            r
                        } else {
                            ui.button(short).small().response()
                        };
                        if raw.chars().count() > 24 {
                            ui.tooltip(&response, raw);
                        }
                        ui.popover(&response).children(|ui| {
                            ui.column().w(240).gap(8).children(|ui| {
                                ui.text(raw).font_semibold();
                                ui.text(gloss.map_or("未收录", String::as_str)).muted();
                                for (name, kind) in [("括号权重", false), ("数值权重", true)]
                                {
                                    ui.row().w_fill().items_center().gap(4).children(|ui| {
                                        ui.text(name).w_fill();
                                        for (label, step) in [("−", -1), ("+", 1)] {
                                            if ui.button(label).small().clicked() {
                                                update =
                                                    Some((range.clone(), adjust(raw, kind, step)));
                                                ui.close_popover();
                                            }
                                        }
                                    });
                                }
                                if ui.button("移除权重").ghost().w_fill().clicked() {
                                    update = Some((range.clone(), weight(raw).0.to_owned()));
                                    ui.close_popover();
                                }
                            });
                        });
                    }
                });
            });
        }
        if let Some((range, new)) = update {
            text.replace_range(range, &new);
            return;
        }
        if !show_suggestions {
            return;
        }
        for s in &self.result.suggestions {
            if ui.button(s).w_fill().small().clicked() {
                let value = if range.end == text.len() {
                    format!("{s}, ")
                } else {
                    s.clone()
                };
                ui.replace_text(field, range.clone(), &value);
                self.result.suggestions.clear();
                break;
            }
        }
    }
}

fn completion(text: &str, caret: usize) -> (std::ops::Range<usize>, String) {
    let caret = text.floor_char_boundary(caret.min(text.len()));
    let delim = [',', '，', '\n', '{', '}', '[', ']', ':'];
    let prefix = text[..caret]
        .rsplit(delim)
        .next()
        .unwrap_or_default()
        .trim_start();
    let suffix = text[caret..]
        .split(delim)
        .next()
        .unwrap_or_default()
        .trim_end();
    (
        caret - prefix.len()..caret + suffix.len(),
        prefix.trim_end().to_lowercase(),
    )
}

#[test]
fn completion_preserves_neighbors() {
    for (text, expected) in [
        ("雪， red scarf, coffee", "雪， red coat, coffee"),
        ("1.2::red scarf::, {tea}", "1.2::red coat::, {tea}"),
        ("[red scarf]\n雨", "[red coat]\n雨"),
    ] {
        let (range, q) = completion(text, text.find("red").unwrap() + 3);
        assert_eq!(q, "red");
        let mut out = text.to_owned();
        out.replace_range(range, "red coat");
        assert_eq!(out, expected);
    }
}

// Keep grouped NAI tags together. Edits replace only the selected byte range.
fn groups(text: &str) -> impl Iterator<Item = (std::ops::Range<usize>, &str)> {
    let mut depth = 0usize;
    let mut number = false;
    let mut start = 0;
    let mut spans = Vec::new();
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        match c {
            '{' | '[' => depth += 1,
            '}' | ']' => depth = depth.saturating_sub(1),
            ':' if chars.peek().is_some_and(|(_, v)| *v == ':') => {
                chars.next();
                if number || text[start..i].trim().parse::<f64>().is_ok() {
                    number = !number;
                }
            }
            ',' | '，' | '\n' if depth == 0 && !number => {
                spans.push(start..i);
                start = i + c.len_utf8();
            }
            _ => {}
        }
    }
    spans.push(start..text.len());
    spans
        .into_iter()
        .filter_map(move |span| {
            let s = &text[span.clone()];
            let raw = s.trim();
            let i = span.start + s.len() - s.trim_start().len();
            (!raw.is_empty()).then_some((i..i + raw.len(), raw))
        })
        .take(48)
}
fn weight(mut raw: &str) -> (&str, i32, Option<f64>) {
    let mut depth = 0;
    while raw.len() >= 2 {
        if raw.starts_with('{') && raw.ends_with('}') {
            depth += 1
        } else if raw.starts_with('[') && raw.ends_with(']') {
            depth -= 1
        } else {
            break;
        }
        raw = &raw[1..raw.len() - 1];
    }
    if let Some((prefix, tail)) = raw.split_once("::")
        && let Ok(n) = prefix.parse::<f64>()
        && n.is_finite()
        && let Some(body) = tail.strip_suffix("::")
    {
        return (body, depth, Some(n));
    }
    (raw, depth, None)
}
fn adjust(raw: &str, numeric: bool, step: i32) -> String {
    let (body, depth, number) = weight(raw);
    if numeric {
        let value = number.unwrap_or_else(|| 1.05f64.powi(depth)) + 0.1 * step as f64;
        format!("{value:.1}::{body}::")
    } else {
        let n = depth + step;
        let (l, r) = if n < 0 { ("[", "]") } else { ("{", "}") };
        let count = n.unsigned_abs() as usize;
        let core = number.map_or(body.to_owned(), |n| format!("{n}::{body}::"));
        format!("{}{}{}", l.repeat(count), core, r.repeat(count))
    }
}
#[test]
fn selective_weights() {
    let mut s = "雪， 1.2::ice, rain::, {red, blue}, red".to_string();
    let (range, raw) = groups(&s).nth(1).unwrap();
    let new = adjust(raw, true, 1);
    s.replace_range(range, &new);
    assert_eq!(s, "雪， 1.3::ice, rain::, {red, blue}, red");
    assert_eq!(groups(&s).count(), 4);
    assert_eq!(adjust("[red]", false, 1), "red");
    assert_eq!(adjust("red", false, -1), "[red]");
}
