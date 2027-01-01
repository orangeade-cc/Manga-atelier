use std::sync::OnceLock;
pub type Entry<'a> = (&'a str, &'a str, u8, bool);
struct Tags {
    source: String,
    offsets: Vec<u32>,
}
fn parse(line: &str) -> Option<Entry<'_>> {
    let mut fields = line.split('\t');
    Some((
        fields.next()?,
        fields.next()?,
        fields.next()?.parse().ok()?,
        fields.next() == Some("1"),
    ))
}
impl Tags {
    fn new(source: String) -> Self {
        let mut offsets = Vec::with_capacity(source.lines().count());
        let mut offset = 0;
        for line in source.split_inclusive('\n') {
            if parse(line.trim_end()).is_some() {
                offsets.push(offset as u32);
            }
            offset += line.len();
        }
        offsets.sort_unstable_by_key(|&i| source[i as usize..].split_once('\t').unwrap().0);
        Self { source, offsets }
    }
    fn find(&self, q: &str) -> &str {
        let key = |i: u32| self.source[i as usize..].split_once('\t').unwrap().0;
        self.offsets
            .binary_search_by(|i| key(*i).cmp(q))
            .ok()
            .and_then(|i| self.source[self.offsets[i] as usize..].lines().next())
            .and_then(parse)
            .map(|row| row.1)
            .unwrap_or("")
    }
}
fn dictionary() -> &'static Tags {
    static CACHE: OnceLock<Tags> = OnceLock::new();
    CACHE.get_or_init(|| {
        Tags::new(
            std::env::current_exe()
                .ok()
                .and_then(|p| std::fs::read_to_string(p.parent()?.join("tags.tsv")).ok())
                .unwrap_or_default(),
        )
    })
}
pub fn lookup(terms: Vec<String>) -> Vec<String> {
    if terms.is_empty() {
        return vec![];
    }
    let d = dictionary();
    terms.iter().map(|t| d.find(t).to_owned()).collect()
}
pub fn suggest(query: String, category: Option<u8>) -> Vec<Entry<'static>> {
    if query.is_empty() {
        return vec![];
    }
    dictionary()
        .source
        .lines()
        .filter_map(parse)
        .filter(|(key, zh, kind, _)| {
            category.is_none_or(|c| c == *kind) && (key.starts_with(&query) || zh.contains(&query))
        })
        .take(8)
        .collect()
}

#[test]
fn compact_lookup() {
    let d = Tags::new("snow\t雪\t0\t1\r\ninvalid\nblue\t蓝色\t1\t0".into());
    assert_eq!(d.find("blue"), "蓝色");
    assert_eq!(d.find("snow"), "雪");
    assert_eq!(d.find("sky"), "");
}
pub async fn translate(body: String) -> Result<serde_json::Value, String> {
    if body.len() > 40_000
        || body.split('&').count() > 8
        || !body.split('&').all(|x| x.starts_with("q="))
    {
        return Err("补译请求无效".into());
    }
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|_| "网络不可用")?;
    client
        .post("https://translate.googleapis.com/translate_a/t?client=gtx&sl=auto&tl=zh-CN&dt=t")
        .header(
            "Content-Type",
            "application/x-www-form-urlencoded;charset=UTF-8",
        )
        .body(body)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|_| "在线补译失败")?
        .json()
        .await
        .map_err(|_| "补译返回格式异常".into())
}

pub async fn translate_terms(terms: &[String]) -> Result<Vec<String>, String> {
    let body =
        reqwest::Url::parse_with_params("https://localhost/", terms.iter().map(|v| ("q", v)))
            .map_err(|_| "无效的词条")?
            .query()
            .unwrap_or_default()
            .to_owned();
    let v = translate(body).await?;
    let rows = v.as_array().ok_or("翻译响应无效")?;
    Ok(rows
        .iter()
        .map(|r| {
            r.as_str()
                .or_else(|| r[0].as_str())
                .unwrap_or_default()
                .to_owned()
        })
        .collect())
}
pub async fn translate_with(bing: bool, terms: &[String]) -> Result<Vec<String>, String> {
    if !bing {
        return translate_terms(terms).await;
    }
    if terms.len() > 8 || terms.iter().any(|s| s.len() > 250) {
        return Err("补译请求无效".into());
    }
    let key =
        std::env::var("AZURE_TRANSLATOR_KEY").map_err(|_| "缺少 Microsoft Translator 密钥")?;
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|_| "网络不可用")?;
    let body = terms
        .iter()
        .map(|s| serde_json::json!({"Text":s}))
        .collect::<Vec<_>>();
    let mut req = client
        .post("https://api.cognitive.microsofttranslator.com/translate?api-version=3.0&to=zh-Hans")
        .header("Ocp-Apim-Subscription-Key", key);
    if let Ok(region) = std::env::var("AZURE_TRANSLATOR_REGION") {
        req = req.header("Ocp-Apim-Subscription-Region", region);
    }
    let rows: Vec<serde_json::Value> = req
        .json(&body)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|_| "微软补译失败")?
        .json()
        .await
        .map_err(|_| "补译响应无效")?;
    rows.into_iter()
        .map(|r| {
            r["translations"][0]["text"]
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| "补译响应无效".into())
        })
        .collect()
}
