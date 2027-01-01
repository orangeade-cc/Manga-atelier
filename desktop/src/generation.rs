use crate::{Response, Workspace};
use reqwest::{Client, redirect::Policy};
use serde_json::Value;
use std::time::Duration;
use tauri::State;
#[tauri::command]
pub async fn generate(
    state: State<'_, Workspace>,
    session: u64,
    gateway: Option<String>,
    key: String,
    payload: Value,
) -> Response<String> {
    manga_nai::generate(&state.dir(session)?, gateway, key, payload).await
}
#[tauri::command]
pub async fn subscription(gateway: Option<String>, key: String) -> Response<Value> {
    manga_nai::subscription(gateway, key).await
}
#[tauri::command]
pub async fn credential(gateway: Option<String>, action: String, key: String) -> Response<bool> {
    manga_nai::credential(gateway, action, key).await
}
#[tauri::command]
pub async fn suggest_nai(
    gateway: Option<String>,
    key: String,
    model: String,
    query: String,
) -> Response<Vec<String>> {
    manga_nai::suggest_nai(gateway, key, model, query).await
}
fn model_names(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_')
        .filter(|id| {
            id.starts_with("nai-diffusion-")
                && id.len() < 70
                && ["-full", "-curated", "-curated-preview", "-full-medium"]
                    .iter()
                    .any(|suffix| id.ends_with(suffix))
        })
        .map(str::to_owned)
        .collect()
}

// Only scan public static assets. Never forward a channel credential or execute scripts.
#[tauri::command]
pub async fn discover_models() -> Response<Vec<String>> {
    let http = Client::builder()
        .timeout(Duration::from_secs(12))
        .redirect(Policy::none())
        .build()
        .map_err(crate::err)?;
    let html = http
        .get("https://novelai.net/image")
        .send()
        .await
        .map_err(crate::err)?
        .error_for_status()
        .map_err(crate::err)?
        .text()
        .await
        .map_err(crate::err)?;
    let mut found = std::collections::BTreeSet::from_iter(model_names(&html));
    let paths = html
        .split('"')
        .filter(|s| {
            s.starts_with("/_next/static/chunks/")
                && s.contains(".js")
                && s.len() < 240
                && !s.contains("..")
        })
        .take(96)
        .collect::<std::collections::BTreeSet<_>>();
    for batch in paths.into_iter().collect::<Vec<_>>().chunks(6) {
        let tasks = batch
            .iter()
            .map(|path| {
                let request = http.get(format!("https://novelai.net{path}"));
                tauri::async_runtime::spawn(async move {
                    let r = request.send().await.ok()?.error_for_status().ok()?;
                    if r.content_length().unwrap_or(0) > 8000000 {
                        return None;
                    }
                    Some(model_names(&r.text().await.ok()?))
                })
            })
            .collect::<Vec<_>>();
        for task in tasks {
            if let Ok(Some(ids)) = task.await {
                found.extend(ids)
            }
        }
        if found.contains("nai-diffusion-5-full")
            && found.contains("nai-diffusion-4-5-full")
            && found.contains("nai-diffusion-4-curated-preview")
        {
            break;
        }
    }
    if found.is_empty() {
        return Err("未获取到模型，已保留本地列表".into());
    }
    Ok(found.into_iter().collect())
}

#[test]
fn public_model_ids_exclude_inpainting() {
    assert_eq!(
        model_names(r#"["nai-diffusion-4-5-full","nai-diffusion-4-5-full-inpainting","other"]"#),
        ["nai-diffusion-4-5-full"]
    );
}
