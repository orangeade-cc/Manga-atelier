use anyhow::{Result, bail, ensure};
use sha2::{Digest, Sha256};
use std::{io::Write, path::Path};

pub fn import_image(dir: &Path, data: &[u8]) -> Result<String> {
    let ext = if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        "png"
    } else if data.starts_with(&[255, 216, 255]) {
        "jpg"
    } else if data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP") {
        "webp"
    } else {
        bail!("仅支持 PNG、JPEG 或 WebP")
    };
    let root = dir.canonicalize()?.join("assets");
    ensure!(root.canonicalize()? == root, "素材目录必须位于工程内");
    use std::fmt::Write as _;
    let mut name = String::new();
    for byte in Sha256::digest(data) {
        write!(name, "{byte:02x}")?;
    }
    write!(name, ".{ext}")?;
    let path = root.join(&name);
    let mut tmp = tempfile::NamedTempFile::new_in(&root)?;
    tmp.write_all(data)?;
    tmp.as_file().sync_all()?;
    if let Err(e) = tmp.persist_noclobber(&path) {
        ensure!(
            path.canonicalize()? == path && std::fs::read(&path)? == data,
            "无法写入素材：{}",
            e.error
        );
    }
    Ok(name)
}
#[test]
fn deduplicates() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("assets")).unwrap();
    let data = b"\x89PNG\r\n\x1a\nexample";
    let a = import_image(dir.path(), data).unwrap();
    assert_eq!(a, import_image(dir.path(), data).unwrap());
    assert_eq!(
        std::fs::read_dir(dir.path().join("assets"))
            .unwrap()
            .count(),
        1
    );
    assert!(import_image(dir.path(), b"invalid").is_err());
}
