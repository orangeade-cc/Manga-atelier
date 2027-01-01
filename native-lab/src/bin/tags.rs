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
    text: String,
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
        focused: bool,
    ) {
        let online = prefs.translate;
        if self.text != *text {
            self.at = Some(Instant::now());
            self.text = text.clone();
            self.result = Matches::default();
        }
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
            let terms: Vec<String> = text
                .split([',', '，', '\n'])
                .map(|t| t.trim().to_lowercase())
                .filter(|t| !t.is_empty())
                .take(48)
                .collect();
            let query = text
                .rsplit([',', '，', '\n'])
                .next()
                .unwrap_or_default()
                .trim()
                .to_lowercase();
            self.at = None;
            let remote = focused && prefs.online_tags && query.chars().count() >= 2;
            let route = prefs.route.clone();
            let model = model.to_owned();
            let (tx, rx) = channel();
            self.pending = Some(rx);
            std::thread::spawn(move || {
                let mut glosses = tags::lookup(terms.clone());
                let mut suggestions: Vec<String> = if query.chars().count() >= 2 {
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
                glosses.retain(|s| !s.is_empty());
                let _ = tx.send(Matches {
                    glosses,
                    suggestions,
                });
            });
        }
        if self.pending.is_some() || self.at.is_some() {
            ui.request_repaint_after(Duration::from_millis(120))
        }
        if !self.result.glosses.is_empty() {
            ui.text(self.result.glosses.join(" · ")).muted();
        }
        for s in &self.result.suggestions {
            if ui.button(s).w_fill().small().clicked() {
                text.truncate(
                    text.rfind([',', '，', '\n'])
                        .map_or(0, |n| n + text[n..].chars().next().unwrap().len_utf8()),
                );
                if !text.is_empty() {
                    text.push(' ')
                }
                text.push_str(s);
                text.push_str(", ");
            }
        }
    }
}
