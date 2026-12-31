use super::{Response, Workspace, err};
use std::{
    io::Write,
    path::{Path, PathBuf},
};
use tauri::State;
fn paths(dir: &Path, name: &str) -> Response<[PathBuf; 2]> {
    if !name.ends_with(".png")
        || name.contains(['/', '\\', ':', '\0'])
        || !name.as_bytes().first().is_some_and(u8::is_ascii_digit)
    {
        return Err("文件名无效".into());
    }
    let root = dir.canonicalize().map_err(err)?;
    let paths = ["成稿", "打码稿"].map(|folder| root.join(folder).join(name));
    for path in &paths {
        let folder = path.parent().unwrap();
        if folder.try_exists().map_err(err)? && folder.canonicalize().map_err(err)? != folder {
            return Err("输出目录不能是链接".into());
        }
        if path.try_exists().map_err(err)?
            && (!path.is_file() || path.canonicalize().map_err(err)? != *path)
        {
            return Err("目标不是普通文件".into());
        }
    }
    Ok(paths)
}
#[tauri::command]
pub async fn existing(
    state: State<'_, Workspace>,
    session: u64,
    names: Vec<String>,
) -> Response<Vec<PathBuf>> {
    let dir = state.dir(session)?;
    let mut files = vec![];
    for name in names {
        for path in paths(&dir, &name)? {
            if path.is_file() {
                files.push(
                    dir.join(path.parent().unwrap().file_name().unwrap())
                        .join(&name),
                )
            }
        }
    }
    Ok(files)
}
fn save_pair(dir: &Path, name: &str, images: [&[u8]; 2], overwrite: bool) -> Response<()> {
    let files = paths(dir, name)?;
    let mut staged = vec![];
    for (file, image) in files.iter().zip(images) {
        if !image.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Err("需要两张 PNG".into());
        }
        if !overwrite && file.exists() {
            return Err("同名文件已存在，请重新确认".into());
        }
        let folder = file.parent().unwrap();
        if !folder.exists() {
            std::fs::create_dir(folder).map_err(err)?
        }
        let mut tmp = tempfile::NamedTempFile::new_in(folder).map_err(err)?;
        tmp.write_all(image).map_err(err)?;
        tmp.as_file().sync_all().map_err(err)?;
        staged.push(tmp)
    }
    if overwrite && files.iter().any(|f| f.exists()) {
        let backup = tempfile::Builder::new()
            .prefix(".export-backup-")
            .tempdir_in(dir)
            .map_err(err)?
            .keep();
        for (i, file) in files.iter().enumerate() {
            if file.exists() {
                std::fs::copy(file, backup.join(format!("{i}_{name}"))).map_err(err)?;
            }
        }
    }
    for (tmp, path) in staged.into_iter().zip(files) {
        if overwrite {
            tmp.persist(path).map_err(err)?;
        } else {
            tmp.persist_noclobber(path).map_err(err)?;
        }
    }
    Ok(())
}
#[tauri::command]
pub async fn write_pair(
    state: State<'_, Workspace>,
    request: tauri::ipc::Request<'_>,
) -> Response<()> {
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else {
        return Err("需要 PNG".into());
    };
    let session = request
        .headers()
        .get("x-session")
        .and_then(|h| h.to_str().ok())
        .and_then(|s| s.parse().ok())
        .ok_or("缺少会话")?;
    let mut parts = data.splitn(2, |v| *v == 0);
    let name = std::str::from_utf8(parts.next().unwrap_or_default()).map_err(err)?;
    let bytes = parts.next().ok_or("无效的导出包")?;
    let size = u32::from_le_bytes(
        bytes
            .get(..4)
            .ok_or("导出不完整")?
            .try_into()
            .map_err(err)?,
    ) as usize;
    let (raw, masked) = bytes[4..].split_at_checked(size).ok_or("导出不完整")?;
    save_pair(
        &state.dir(session)?,
        name,
        [raw, masked],
        request
            .headers()
            .get("x-replace")
            .is_some_and(|v| v == "yes"),
    )
}
#[test]
fn export_files() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let name = "001_封面.png";
    let raw = b"\x89PNG\r\n\x1a\nraw".as_slice();
    let mask = b"\x89PNG\r\n\x1a\nmask".as_slice();
    save_pair(dir, name, [raw, mask], false).unwrap();
    assert!(save_pair(dir, name, [mask, raw], false).is_err());
    assert_eq!(std::fs::read(dir.join("成稿").join(name)).unwrap(), raw);
    assert_eq!(std::fs::read(dir.join("打码稿").join(name)).unwrap(), mask);
    save_pair(dir, name, [mask, raw], true).unwrap();
    assert_eq!(std::fs::read(dir.join("成稿").join(name)).unwrap(), mask);
    assert!(paths(dir, "1/../../bad.png").is_err())
}
