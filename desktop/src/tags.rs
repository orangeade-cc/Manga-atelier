use std::sync::OnceLock;
type Entry<'a> = (&'a str, &'a str, u8, bool);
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
#[tauri::command]
pub async fn lookup(terms: Vec<String>) -> Vec<String> {
    if terms.is_empty() {
        return vec![];
    }
    let d = dictionary();
    terms.iter().map(|t| d.find(t).to_owned()).collect()
}
#[tauri::command]
pub async fn suggest(query: String, category: Option<u8>) -> Vec<Entry<'static>> {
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
#[tauri::command]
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

#[test]
#[ignore = "手动联网验收，只发固定的车站示例"]
fn station_translation() {
    let result = tauri::async_runtime::block_on(translate(
        "q=last+train+heading+north&q=winter+station".into(),
    ))
    .unwrap();
    let rows = result.as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|r| {
        r.as_str()
            .or_else(|| r[0].as_str())
            .is_some_and(|v| v.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)))
    }));
}
