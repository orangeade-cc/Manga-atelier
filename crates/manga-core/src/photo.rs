//! 本地图片的版本检查与保存，供两个桌面端共用。
use std::{fs, io::Write, path::Path};
type Response<T> = Result<T, String>;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
pub fn ext(path: &Path) -> String {
    path.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase()
}
pub fn version(path: &Path) -> Response<String> {
    let data = fs::metadata(path).map_err(err)?;
    Ok(format!(
        "{}-{}",
        data.len(),
        data.modified()
            .map_err(err)?
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(err)?
            .as_nanos()
    ))
}
pub fn valid(path: &Path, bytes: &[u8]) -> bool {
    match ext(path).as_str() {
        "png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n") && bytes.ends_with(b"IEND\xaeB\x60\x82"),
        "jpg" | "jpeg" => bytes.starts_with(&[255, 216, 255]) && bytes.ends_with(&[255, 217]),
        "webp" => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"),
        _ => false,
    }
}
pub fn replace(path: &Path, expected: &str, bytes: &[u8]) -> Response<String> {
    let dir = path.parent().ok_or("图片路径无效")?;
    if dir.ancestors().any(|d| {
        d.file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("assets"))
            && d.parent().is_some_and(|p| p.join("project.manga").exists())
    }) {
        return Err("工程素材请在对应页面修改".into());
    }
    if !valid(path, bytes) {
        return Err("当前格式不能直接覆盖".into());
    }
    if expected != version(path)? {
        return Err("原图已在外部修改，请重新打开".into());
    }
    let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(err)?;
    temp.write_all(bytes).map_err(err)?;
    temp.as_file().sync_all().map_err(err)?;
    let backups = dir.join(".atelier-backups");
    fs::create_dir_all(&backups).map_err(err)?;
    let backup = backups.join(path.file_name().ok_or("文件名为空")?);
    if !backup.exists() {
        fs::copy(path, &backup).map_err(err)?;
    }
    if expected != version(path)? {
        return Err("图片已变化".into());
    }
    temp.persist(path).map_err(err)?;
    version(path)
}
pub fn save_copy(dir: &Path, name: &str, bytes: &[u8]) -> Response<String> {
    let stem = Path::new(name)
        .file_stem()
        .ok_or("文件名无效")?
        .to_string_lossy();
    if stem.contains([':', '/', '\\']) || !valid(Path::new("copy.png"), bytes) {
        return Err("文件或格式无效".into());
    }
    let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(err)?;
    temp.write_all(bytes).map_err(err)?;
    for i in 0..10000 {
        let filename = if i == 0 {
            format!("{stem}.png")
        } else {
            format!("{stem} ({i}).png")
        };
        let path = dir.join(&filename);
        if !path.exists() {
            temp.persist_noclobber(path).map_err(err)?;
            return Ok(filename);
        }
    }
    Err("目标目录同名文件过多".into())
}
