#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod generation;
mod publish;
mod tags;
mod viewer;
use manga_core::{Patch, Project, Receipt, Snapshot, valid_asset_name};
use std::{path::PathBuf, sync::Mutex};
use tauri::State;

type Response<T> = Result<T, String>;
#[derive(Default)]
struct Workspace(Mutex<(u64, PathBuf, Option<std::fs::File>)>);
#[derive(serde::Serialize)]
struct Opened {
    session: u64,
    dir: PathBuf,
    snapshot: Snapshot,
}

fn err(e: impl std::fmt::Display) -> String {
    format!("{e:#}")
}

impl Workspace {
    fn dir(&self, session: u64) -> Response<PathBuf> {
        let current = self.0.lock().map_err(err)?;
        if session == 0 || current.0 != session {
            return Err("工程已切换，请重新打开".into());
        }
        Ok(current.1.clone())
    }
    fn open(&self, mut dir: PathBuf) -> Response<Opened> {
        if dir.is_file() {
            if !dir.file_name().is_some_and(|n| n == "project.manga") {
                return Err("请选择工程中的 project.manga".into());
            }
            dir.pop();
            if dir.as_os_str().is_empty() {
                dir.push(".")
            }
        }
        let dir = std::path::absolute(dir).map_err(err)?;
        let snapshot = Project::open(&dir, false)
            .and_then(|p| p.snapshot(None))
            .map_err(err)?;
        let mut current = self.0.lock().map_err(err)?;
        let lock = std::fs::File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.join(".desktop.lock"))
            .map_err(err)?;
        if current.1 != dir || current.2.is_none() {
            lock.try_lock().map_err(|_| "这个工程已在另一个窗口打开")?;
            current.2 = Some(lock);
        }
        current.0 += 1;
        current.1 = dir.clone();
        Ok(Opened {
            session: current.0,
            dir,
            snapshot,
        })
    }
}

#[tauri::command]
async fn open_project(
    state: State<'_, Workspace>,
    startup: bool,
    recent: Option<PathBuf>,
) -> Response<Option<Opened>> {
    let path = if startup {
        std::env::args_os().nth(1).map(PathBuf::from)
    } else if recent.is_some() {
        recent
    } else {
        rfd::AsyncFileDialog::new()
            .set_title("选择工程中的 project.manga")
            .add_filter("Manga Atelier", &["manga"])
            .pick_file()
            .await
            .map(|f| f.path().to_owned())
    };
    path.map(|path| state.open(path)).transpose()
}

#[tauri::command]
async fn updates(
    state: State<'_, Workspace>,
    session: u64,
    since: i64,
) -> Response<Option<Snapshot>> {
    let db = Project::open(&state.dir(session)?, false).map_err(err)?;
    if db.current_revision().map_err(err)? == since {
        Ok(None)
    } else {
        db.snapshot(None).map(Some).map_err(err)
    }
}

#[tauri::command]
async fn submit(state: State<'_, Workspace>, session: u64, patch: Patch) -> Response<Receipt> {
    Project::open(&state.dir(session)?, true)
        .and_then(|mut db| db.save_draft(patch))
        .map_err(err)
}

#[tauri::command]
async fn image_bytes(
    state: State<'_, Workspace>,
    session: u64,
    name: String,
) -> Response<tauri::ipc::Response> {
    if !valid_asset_name(&name) {
        return Err("无效的素材名".into());
    }
    let dir = state.dir(session)?.canonicalize().map_err(err)?;
    let assets = dir.join("assets");
    let file = assets.join(name).canonicalize().map_err(err)?;
    if file.parent() != Some(assets.as_path()) || !file.is_file() {
        return Err("素材不在本工程内".into());
    }
    std::fs::read(file)
        .map(tauri::ipc::Response::new)
        .map_err(err)
}

#[tauri::command]
async fn store_image(
    state: State<'_, Workspace>,
    request: tauri::ipc::Request<'_>,
) -> Response<String> {
    let session = request
        .headers()
        .get("x-session")
        .and_then(|h| h.to_str().ok())
        .and_then(|s| s.parse().ok())
        .ok_or("缺少工程编号")?;
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else {
        return Err("需要图片文件".into());
    };
    manga_core::import_image(&state.dir(session)?, data).map_err(err)
}

#[tauri::command]
async fn create_project(state: State<'_, Workspace>, title: String) -> Response<Option<Opened>> {
    let title = title.trim();
    if title.is_empty()
        || title.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        || title.ends_with('.')
    {
        return Err("请输入有效的工程文件夹名".into());
    }
    let Some(folder) = rfd::AsyncFileDialog::new()
        .set_title("选择存放新工程的父目录")
        .pick_folder()
        .await
    else {
        return Ok(None);
    };
    let dir = folder.path().join(title);
    Project::create(&dir, title.into()).map_err(err)?;
    state.open(dir).map(Some)
}
#[tauri::command]
async fn requests(state: State<'_, Workspace>, session: u64) -> Response<Vec<manga_core::Request>> {
    Project::open(&state.dir(session)?, false)
        .and_then(|p| p.requests())
        .map_err(err)
}
#[tauri::command]
async fn claim(state: State<'_, Workspace>, session: u64, id: i64, cancel: bool) -> Response<bool> {
    Project::open(&state.dir(session)?, true)
        .and_then(|p| p.claim(id, if cancel { "cancelled" } else { "claimed" }))
        .map_err(err)
}
#[tauri::command]
async fn history(state: State<'_, Workspace>, session: u64) -> Response<Vec<manga_core::Version>> {
    Project::open(&state.dir(session)?, false)
        .and_then(|p| p.history())
        .map_err(err)
}
#[tauri::command]
async fn checkpoint(
    state: State<'_, Workspace>,
    session: u64,
    base: i64,
    source: i64,
    message: String,
) -> Response<manga_core::Snapshot> {
    Project::open(&state.dir(session)?, true)
        .and_then(|mut p| p.checkpoint(base, source, &message))
        .map_err(err)
}
#[tauri::command]
async fn archive(
    state: State<'_, Workspace>,
    session: u64,
    revision: i64,
    notes: bool,
) -> Response<Option<manga_core::ArchiveReport>> {
    let src = state.dir(session)?;
    let name = format!(
        "{}-精简-v{revision}",
        src.file_name().unwrap_or_default().to_string_lossy()
    );
    let Some(folder) = rfd::AsyncFileDialog::new()
        .set_title("选择存放精简工程的父目录")
        .pick_folder()
        .await
    else {
        return Ok(None);
    };
    let dest = folder.path().join(name);
    manga_core::archive(&src, &dest, revision, notes)
        .map(Some)
        .map_err(err)
}
#[tauri::command]
async fn reveal(state: State<'_, Workspace>, session: u64, name: String) -> Response<()> {
    if !valid_asset_name(&name) {
        return Err("无效的素材名".into());
    }
    let root = state
        .dir(session)?
        .canonicalize()
        .map_err(err)?
        .join("assets");
    let file = root.join(name).canonicalize().map_err(err)?;
    if file.parent() != Some(root.as_path()) || !file.is_file() {
        return Err("找不到工程素材".into());
    }
    #[cfg(windows)]
    {
        let normal = file
            .to_string_lossy()
            .trim_start_matches(r"\\?\")
            .to_string();
        std::process::Command::new("explorer.exe")
            .arg(format!("/select,{normal}"))
            .spawn()
            .map_err(err)?;
    }
    Ok(())
}
#[tauri::command]
fn close_project(state: State<'_, Workspace>, session: u64) -> Response<()> {
    let mut current = state.0.lock().map_err(err)?;
    if current.0 != session {
        return Err("工程已切换".into());
    }
    current.0 += 1;
    current.1.clear();
    current.2 = None;
    Ok(())
}

#[tauri::command]
fn bundled_demo() -> Option<PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.join("demo");
    dir.join("project.manga").is_file().then_some(dir)
}

#[tauri::command]
async fn another_window() -> Response<()> {
    std::process::Command::new(std::env::current_exe().map_err(err)?)
        .spawn()
        .map(|_| ())
        .map_err(err)
}

#[tauri::command]
async fn export_workspace(contents: String) -> Response<bool> {
    let Some(dest) = rfd::AsyncFileDialog::new()
        .set_file_name("Manga-Atelier.json")
        .add_filter("JSON", &["json"])
        .save_file()
        .await
    else {
        return Ok(false);
    };
    if dest.path().extension().and_then(|s| s.to_str()) != Some("json") {
        return Err("请选择 JSON 文件".into());
    }
    std::fs::write(dest.path(), contents).map_err(err)?;
    Ok(true)
}

fn main() {
    tauri::Builder::default()
        .manage(Workspace::default())
        .manage(viewer::Library::default())
        .invoke_handler(tauri::generate_handler![
            another_window,
            export_workspace,
            font_families,
            download_font,
            generation::discover_models,
            viewer::viewer_open,
            viewer::viewer_folders,
            viewer::viewer_read,
            viewer::viewer_save,
            viewer::viewer_output,
            reveal,
            close_project,
            bundled_demo,
            publish::write_pair,
            publish::existing,
            history,
            checkpoint,
            archive,
            requests,
            claim,
            generation::credential,
            generation::subscription,
            generation::generate,
            tags::translate,
            tags::lookup,
            tags::suggest,
            generation::suggest_nai,
            create_project,
            open_project,
            updates,
            submit,
            store_image,
            image_bytes
        ])
        .run(tauri::generate_context!())
        .expect("Manga Atelier 启动失败")
}

#[tauri::command]
fn font_families() -> Vec<String> {
    let mut names = std::collections::BTreeSet::<String>::new();
    #[cfg(windows)]
    {
        use windows_sys::Win32::Graphics::Gdi::*;
        unsafe extern "system" fn collect(
            font: *const LOGFONTW,
            _: *const TEXTMETRICW,
            _: u32,
            data: isize,
        ) -> i32 {
            // EnumFontFamiliesExW invokes the callback synchronously with a LOGFONTW prefix.
            let face = unsafe { &(*font).lfFaceName };
            let name = String::from_utf16_lossy(
                &face[..face.iter().position(|x| *x == 0).unwrap_or(face.len())],
            );
            if !name.starts_with('@') && !name.is_empty() {
                unsafe { &mut *(data as *mut std::collections::BTreeSet<String>) }.insert(name);
            }
            1
        }
        let filter = LOGFONTW {
            lfCharSet: DEFAULT_CHARSET,
            ..Default::default()
        };
        unsafe {
            let hwnd = std::ptr::null_mut();
            let dc = GetDC(hwnd);
            if !dc.is_null() {
                EnumFontFamiliesExW(
                    dc,
                    &filter,
                    Some(collect),
                    std::ptr::from_mut(&mut names) as isize,
                    0,
                );
                ReleaseDC(hwnd, dc);
            }
        }
    }
    names.into_iter().collect()
}

#[tauri::command]
async fn download_font(id: String) -> Response<tauri::ipc::Response> {
    let file = match id.as_str() {
        "mashanzheng" => "mashanzheng/MaShanZheng-Regular.ttf",
        "zcoolkuaile" => "zcoolkuaile/ZCOOLKuaiLe-Regular.ttf",
        "longcang" => "longcang/LongCang-Regular.ttf",
        _ => return Err("未知字体".into()),
    };
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .map_err(err)?;
    let mut response = client
        .get(format!(
            "https://raw.githubusercontent.com/google/fonts/main/ofl/{file}"
        ))
        .send()
        .await
        .map_err(err)?
        .error_for_status()
        .map_err(err)?;
    let mut data = Vec::new();
    while let Some(part) = response.chunk().await.map_err(err)? {
        if data.len() + part.len() > 32 * 1024 * 1024 {
            return Err("字体文件过大".into());
        }
        data.extend_from_slice(&part);
    }
    Ok(tauri::ipc::Response::new(data))
}
