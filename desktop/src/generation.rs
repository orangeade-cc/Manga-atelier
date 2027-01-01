use crate::{Response, Workspace};
use serde_json::Value;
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
#[tauri::command]
pub async fn discover_models() -> Response<Vec<String>> {
    manga_nai::discover_models().await
}
