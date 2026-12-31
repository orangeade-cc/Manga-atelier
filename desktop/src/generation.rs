use crate::{Response, Workspace};
use reqwest::{Client, Url, redirect::Policy};
use serde_json::Value;
use std::{
    io::{Cursor, Read},
    time::Duration,
};
use tauri::State;

const MAX: usize = 32 * 1024 * 1024;
fn endpoint(gateway: Option<&str>) -> Response<Url> {
    let mut url =
        Url::parse(gateway.unwrap_or("https://image.novelai.net")).map_err(|_| "网关地址无效")?;
    let local = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    if !(url.scheme() == "https" || local && url.scheme() == "http")
        || url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.host().is_none()
    {
        return Err("请输入 HTTPS 网关根地址，本机回环地址可用 HTTP".into());
    }
    let path = url.path().trim_end_matches('/');
    if !path.ends_with("/ai/generate-image") {
        url.set_path(&format!("{path}/ai/generate-image"))
    }
    Ok(url)
}
#[cfg(windows)]
fn entry(gateway: Option<&str>) -> Response<keyring::Entry> {
    let address = endpoint(gateway)?;
    keyring::Entry::new("Manga Atelier", address.as_str()).map_err(|_| "无法访问工作台凭据".into())
}
#[tauri::command]
pub async fn credential(gateway: Option<String>, action: String, key: String) -> Response<bool> {
    #[cfg(windows)]
    {
        let item = entry(gateway.as_deref())?;
        match action.as_str() {
            "save" if !key.trim().is_empty() => item
                .set_password(key.trim())
                .map(|_| true)
                .map_err(|_| "凭据保存失败".into()),
            "forget" => item
                .delete_credential()
                .map(|_| false)
                .map_err(|_| "凭据移除失败".into()),
            "check" => Ok(item.get_password().is_ok()),
            _ => Err("请输入 Key".into()),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (gateway, action, key);
        Ok(false)
    }
}
fn resolve_key(gateway: Option<&str>, key: String) -> Response<String> {
    if !key.trim().is_empty() {
        return Ok(key);
    }
    #[cfg(windows)]
    {
        entry(gateway)?
            .get_password()
            .map_err(|_| "当前渠道未配置 Key".into())
    }
    #[cfg(not(windows))]
    {
        let _ = gateway;
        Err("请输入 Key".into())
    }
}
fn decode(mut bytes: Vec<u8>) -> Response<Vec<u8>> {
    if bytes.starts_with(b"PK") {
        let mut archive =
            zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| "无法读取返回的 ZIP")?;
        let index = archive
            .file_names()
            .position(|n| n.to_ascii_lowercase().ends_with(".png"))
            .ok_or("响应中没有 PNG")?;
        let mut out = Vec::new();
        archive
            .by_index(index)
            .map_err(|_| "无法打开图片")?
            .take((MAX + 1) as u64)
            .read_to_end(&mut out)
            .map_err(|_| "读取图片失败")?;
        bytes = out;
    }
    if bytes.len() > MAX {
        return Err("返回图片过大".into());
    }
    let mut decoder = png::Decoder::new(Cursor::new(&bytes));
    decoder.set_limits(png::Limits {
        bytes: 96 * 1024 * 1024,
    });
    {
        let mut reader = decoder.read_info().map_err(|_| "响应不是有效 PNG")?;
        let size = reader
            .output_buffer_size()
            .filter(|n| *n <= 64 * 1024 * 1024)
            .ok_or("图片尺寸过大")?;
        reader
            .next_frame(&mut vec![0; size])
            .map_err(|_| "图片损坏")?;
    }
    Ok(bytes)
}
#[tauri::command]
pub async fn subscription(gateway: Option<String>, key: String) -> Response<Value> {
    let key = resolve_key(gateway.as_deref(), key)?;
    let mut url = endpoint(gateway.as_deref())?;
    let path = url.path().trim_end_matches("/ai/generate-image");
    url.set_path(&format!("{path}/user/subscription"));
    if key.trim().is_empty() {
        return Err("请先配置当前渠道".into());
    }
    let client = Client::builder()
        .redirect(Policy::none())
        .timeout(Duration::from_secs(18))
        .build()
        .map_err(|_| "网络初始化失败")?;
    let res = client
        .get(url)
        .bearer_auth(key.trim())
        .send()
        .await
        .map_err(|_| "额度查询失败")?;
    if !res.status().is_success() {
        return Err(format!("额度查询 HTTP {}", res.status().as_u16()));
    }
    let d: Value = res.json().await.map_err(|_| "订阅数据无效")?;
    let remaining = d["usage"]["percent"].as_f64().map(|v| {
        if d["usage"]["isNegative"] == true {
            0.0
        } else {
            v.max(0.0)
        }
    });
    let capacity = d["usage"]["capacity"]
        .as_f64()
        .filter(|v| *v > 0.)
        .unwrap_or(100.);
    let subscribed = d["tier"].as_u64().is_some_and(|n| n >= 3) && d["active"] == true;
    let opus = subscribed && d["usage"]["isNegative"] == false && remaining.is_some_and(|v| v > 0.);
    let balance = d["trainingStepsLeft"]["fixedTrainingStepsLeft"]
        .as_u64()
        .zip(d["trainingStepsLeft"]["purchasedTrainingSteps"].as_u64())
        .and_then(|(a, b)| a.checked_add(b));
    Ok(
        serde_json::json!({"opus":opus,"subscribed":subscribed,"capacity":capacity,"remaining":remaining,"balance":balance,"wallet":d["gatewayManagedWallet"]==true}),
    )
}
async fn request(url: Url, key: &str, payload: &Value) -> Response<Vec<u8>> {
    if key.trim().is_empty() {
        return Err("请填写当前渠道的 Key".into());
    }
    let client = Client::builder()
        .redirect(Policy::none())
        .retry(reqwest::retry::never())
        .timeout(Duration::from_secs(150))
        .build()
        .map_err(|_| "无法初始化网络连接")?;
    let mut response = client
        .post(url)
        .bearer_auth(key.trim())
        .json(payload)
        .send()
        .await
        .map_err(|e| {
            if e.is_timeout() {
                "超时，扣费未知"
            } else {
                "请求失败，扣费未知"
            }
        })?;
    if !response.status().is_success() {
        let code = response.status().as_u16();
        let reason = match code {
            401 | 403 => "凭据或访问权限异常",
            429 => "渠道限流，请稍后再试",
            502..=504 => "网关或上游服务暂不可用",
            _ => "生成请求未成功",
        };
        return Err(format!("HTTP {code} · {reason}"));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| "接收中断，扣费未知")? {
        if bytes.len() + chunk.len() > MAX {
            return Err("响应超过 32 MiB".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    decode(bytes)
}

#[tauri::command]
pub async fn generate(
    state: State<'_, Workspace>,
    session: u64,
    gateway: Option<String>,
    key: String,
    payload: Value,
) -> Response<String> {
    let dir = state.dir(session)?;
    let key = resolve_key(gateway.as_deref(), key)?;
    let bytes = request(endpoint(gateway.as_deref())?, &key, &payload).await?;
    manga_core::import_image(&dir, &bytes).map_err(crate::err)
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Write, net::TcpListener};
    #[test]
    fn routes() {
        assert_eq!(
            endpoint(None).unwrap().as_str(),
            "https://image.novelai.net/ai/generate-image"
        );
        assert!(endpoint(Some("http://example.com")).is_err());
        assert!(endpoint(Some("https://a:b@example.com")).is_err());
        assert!(decode(b"not a png".to_vec()).is_err());
    }
    #[test]
    fn local_gateway() {
        let mut image = vec![];
        {
            let mut encoder = png::Encoder::new(&mut image, 1, 1);
            encoder.set_color(png::ColorType::Rgb);
            encoder
                .write_header()
                .unwrap()
                .write_image_data(&[1, 2, 3])
                .unwrap();
        }
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        writer
            .start_file("image_0.png", zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(&image).unwrap();
        let data = writer.finish().unwrap().into_inner();
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = endpoint(Some(&format!(
            "http://{}/nai/",
            server.local_addr().unwrap()
        )))
        .unwrap();
        let handle = std::thread::spawn(move || {
            let (mut socket, _) = server.accept().unwrap();
            let mut buf = Vec::new();
            while !buf.ends_with(b"\r\n\r\n") {
                let mut byte = [0];
                socket.read_exact(&mut byte).unwrap();
                buf.push(byte[0]);
            }
            let header = String::from_utf8(buf).unwrap().to_lowercase();
            assert!(
                header.starts_with("post /nai/ai/generate-image ")
                    && header.contains("authorization: bearer demo")
            );
            let mut body = [0; 2];
            socket.read_exact(&mut body).unwrap();
            assert_eq!(&body, b"{}");
            write!(
                socket,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                data.len()
            )
            .unwrap();
            socket.write_all(&data).unwrap();
        });
        let got =
            tauri::async_runtime::block_on(request(url, "demo", &serde_json::json!({}))).unwrap();
        handle.join().unwrap();
        assert_eq!(image, got);
    }
}

fn tag_names(data: &Value) -> Vec<String> {
    data["tags"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| t["tag"].as_str().or_else(|| t.as_str()))
        .filter(|s| !s.trim().is_empty())
        .take(8)
        .map(|s| s.replace('_', " "))
        .collect()
}

#[tauri::command]
pub async fn suggest_nai(
    gateway: Option<String>,
    key: String,
    model: String,
    query: String,
) -> Response<Vec<String>> {
    if query.trim().is_empty() || query.len() > 150 || query.contains([',', '，', '\n']) {
        return Ok(vec![]);
    }
    let key = resolve_key(gateway.as_deref(), key)?;
    let mut url = endpoint(gateway.as_deref())?;
    url.set_path(&format!("{}/suggest-tags", url.path()));
    url.query_pairs_mut()
        .append_pair("model", &model)
        .append_pair("prompt", query.trim())
        .append_pair("lang", "en");
    let client = Client::builder()
        .redirect(Policy::none())
        .timeout(Duration::from_secs(4))
        .build()
        .map_err(|_| "补全不可用")?;
    let result = client
        .get(url)
        .bearer_auth(key.trim())
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|_| "当前渠道不支持在线词库")?;
    let data: Value = result.json().await.map_err(|_| "标签响应不可用")?;
    Ok(tag_names(&data))
}

#[test]
fn suggestions_preserve_order() {
    let data = serde_json::json!({"tags":[{"tag":"red_scarf","count":30},"snow",{"tag":""},{}]});
    assert_eq!(tag_names(&data), ["red scarf", "snow"]);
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
