use crate::{Client, Duration, Policy, Response};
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
pub async fn discover_models() -> Response<Vec<String>> {
    let http = Client::builder()
        .timeout(Duration::from_secs(12))
        .redirect(Policy::none())
        .build()
        .map_err(|e| e.to_string())?;
    let html = http
        .get("https://novelai.net/image")
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?
        .text()
        .await
        .map_err(|e| e.to_string())?;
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
                tokio::spawn(async move {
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
