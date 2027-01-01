#[tauri::command]
pub async fn lookup(terms: Vec<String>) -> Vec<String> {
    manga_nai::tags::lookup(terms)
}
#[tauri::command]
pub async fn suggest(query: String, category: Option<u8>) -> Vec<manga_nai::tags::Entry<'static>> {
    manga_nai::tags::suggest(query, category)
}
#[tauri::command]
pub async fn translate(body: String) -> Result<serde_json::Value, String> {
    manga_nai::tags::translate(body).await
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
