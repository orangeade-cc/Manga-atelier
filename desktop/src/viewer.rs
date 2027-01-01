use crate::{Response, err};
use serde::Serialize;
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};
use tauri::{Manager, State};

#[derive(Default)]
pub struct Library {
    known: Mutex<HashSet<PathBuf>>,
    output: Mutex<Option<PathBuf>>,
}
#[derive(Serialize)]
pub struct Photo {
    path: PathBuf,
    name: String,
    version: String,
}
use manga_core::photo::{ext, replace, save_copy, version};
fn scan(path: &Path, base: &Path, items: &mut Vec<Photo>) {
    if path.is_symlink() || path.file_name().is_some_and(|s| s == ".atelier-backups") {
        return;
    }
    if path.is_dir() {
        if let Ok(dir) = fs::read_dir(path) {
            for f in dir.flatten() {
                if f.file_type().is_ok_and(|t| t.is_dir() || t.is_file()) {
                    scan(&f.path(), base, items)
                }
            }
        }
    } else if matches!(ext(path).as_str(), "jpg" | "jpeg" | "png" | "webp" | "svg")
        && let Ok(v) = version(path)
    {
        items.push(Photo {
            path: path.to_owned(),
            name: path
                .strip_prefix(base)
                .unwrap_or(path)
                .to_string_lossy()
                .to_string(),
            version: v,
        })
    }
}
fn config(app: &tauri::AppHandle) -> Response<PathBuf> {
    let dir = if std::env::var_os("MANGA_PORTABLE").is_some() {
        std::env::current_exe()
            .map_err(err)?
            .with_file_name("AtelierData")
    } else {
        app.path().app_config_dir().map_err(err)?
    };
    fs::create_dir_all(&dir).map_err(err)?;
    Ok(dir.join("viewer-folders.json"))
}
fn folders(path: &Path) -> Vec<PathBuf> {
    fs::read(path)
        .ok()
        .and_then(|v| serde_json::from_slice(&v).ok())
        .unwrap_or_default()
}
#[tauri::command]
pub async fn viewer_folders(
    app: tauri::AppHandle,
    add: bool,
    remove: Option<PathBuf>,
) -> Response<Vec<PathBuf>> {
    let path = config(&app)?;
    let mut list = folders(&path);
    if add {
        if let Some(d) = rfd::AsyncFileDialog::new().pick_folder().await {
            let dir = d.path().to_owned();
            list.retain(|p| p != &dir);
            list.insert(0, dir);
        }
    } else if let Some(remove) = remove {
        list.retain(|p| p != &remove)
    } else {
        return Ok(list);
    }
    fs::write(path, serde_json::to_vec(&list).map_err(err)?).map_err(err)?;
    Ok(list)
}
#[tauri::command]
pub async fn viewer_open(
    app: tauri::AppHandle,
    lib: State<'_, Library>,
    dir: Option<PathBuf>,
) -> Response<Vec<Photo>> {
    let mut items = Vec::new();
    if let Some(dir) = dir {
        if !folders(&config(&app)?).contains(&dir) || !dir.is_dir() {
            return Err("找不到图片目录".into());
        }
        items = tauri::async_runtime::spawn_blocking(move || {
            let mut items = vec![];
            scan(&dir, &dir, &mut items);
            items
        })
        .await
        .map_err(err)?;
    } else if let Some(files) = rfd::AsyncFileDialog::new()
        .add_filter("图片", &["png", "jpg", "jpeg", "webp", "svg"])
        .pick_files()
        .await
    {
        for f in files {
            let p = f.path();
            if p.is_file() {
                scan(p, p.parent().ok_or("路径无效")?, &mut items)
            }
        }
    }
    lib.known
        .lock()
        .map_err(err)?
        .extend(items.iter().map(|t| t.path.clone()));
    Ok(items)
}
fn check(lib: &Library, path: &Path) -> Response<()> {
    if !lib.known.lock().map_err(err)?.contains(path) || path.is_symlink() || !path.is_file() {
        return Err("请重新打开图片".into());
    }
    Ok(())
}
#[tauri::command]
pub async fn viewer_read(lib: State<'_, Library>, path: PathBuf) -> Response<tauri::ipc::Response> {
    check(&lib, &path)?;
    fs::read(path).map(tauri::ipc::Response::new).map_err(err)
}
#[tauri::command]
pub async fn viewer_output(lib: State<'_, Library>) -> Response<bool> {
    let dir = rfd::AsyncFileDialog::new()
        .set_title("保存全部修改")
        .pick_folder()
        .await;
    let mut dest = lib.output.lock().map_err(err)?;
    *dest = dir.map(|p| p.path().to_owned());
    Ok(dest.is_some())
}
#[tauri::command]
pub async fn viewer_save(
    lib: State<'_, Library>,
    request: tauri::ipc::Request<'_>,
) -> Response<String> {
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else {
        return Err("需要图片".into());
    };
    let key = request
        .headers()
        .get("x-photo")
        .and_then(|v| v.to_str().ok())
        .ok_or("缺少图片信息")?;
    let raw = key
        .as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|v| u8::from_str_radix(std::str::from_utf8(v).map_err(err)?, 16).map_err(err))
        .collect::<Response<Vec<_>>>()?;
    let (name, stamp): (String, Option<String>) = serde_json::from_slice(&raw).map_err(err)?;
    if let Some(stamp) = stamp {
        let path = PathBuf::from(name);
        check(&lib, &path)?;
        replace(&path, &stamp, data)
    } else {
        let dir = lib
            .output
            .lock()
            .map_err(err)?
            .clone()
            .ok_or("请选择目标文件夹")?;
        save_copy(&dir, &name, data)
    }
}

#[test]
fn viewer_overwrite_and_copy() {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path().join("图片.png");
    let png = |v: u8| {
        let mut bytes = vec![];
        let mut enc = png::Encoder::new(&mut bytes, 1, 1);
        enc.set_color(png::ColorType::Rgb);
        enc.write_header()
            .unwrap()
            .write_image_data(&[v, 2, 3])
            .unwrap();
        bytes
    };
    let a = png(1);
    let b = png(12);
    fs::write(&p, &a).unwrap();
    assert!(replace(&p, "stale", &b).is_err());
    replace(&p, &version(&p).unwrap(), &b).unwrap();
    assert_eq!(fs::read(&p).unwrap(), b);
    assert_eq!(
        fs::read(tmp.path().join(".atelier-backups/图片.png")).unwrap(),
        a
    );
    assert_eq!(
        save_copy(tmp.path(), "图片.png", &a).unwrap(),
        "图片 (1).png"
    );
    let mut list = vec![];
    scan(tmp.path(), tmp.path(), &mut list);
    assert_eq!(list.len(), 2);
    let assets = tmp.path().join("assets");
    fs::create_dir(&assets).unwrap();
    fs::write(tmp.path().join("project.manga"), b"").unwrap();
    let asset = assets.join("cover.png");
    fs::write(&asset, &a).unwrap();
    assert!(replace(&asset, &version(&asset).unwrap(), &b).is_err());
}
