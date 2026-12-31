use super::*;
use anyhow::ensure;
use std::{collections::BTreeSet, fs, path::Path};
#[derive(Serialize)]
pub struct ArchiveReport {
    pub files: usize,
    pub removed: usize,
    pub metadata: usize,
}
pub fn archive(
    source: &Path,
    dest: &Path,
    revision: i64,
    keep_notes: bool,
) -> Result<ArchiveReport> {
    let mut snapshot = Project::open(source, false)?.snapshot(Some(revision))?;
    let mut files = BTreeSet::new();
    let mut notes = vec![];
    let mut removed = 0;
    for page in &mut snapshot.book.pages {
        files.extend(page.reference.clone());
        files.extend(page.bubbles.iter().filter_map(|b| b.sticker.clone()));
        for panel in page.panels.iter_mut().chain(page.full.iter_mut()) {
            files.extend(panel.image.clone());
            files.extend(panel.reference.clone());
            files.extend(panel.generation.as_ref().and_then(|g| g.reference.clone()));
            for t in panel.candidates.drain(..) {
                removed += 1;
                if keep_notes && let Some(g) = t.generation {
                    notes.push(serde_json::json!({"page":page.id,"panel":panel.id,"generation":g}));
                }
            }
        }
    }
    let assets = source.canonicalize()?.join("assets");
    for name in &files {
        let path = assets.join(name);
        ensure!(
            path.is_file() && path.canonicalize()? == path,
            "缺失或不安全的素材：{name}"
        )
    }
    ensure!(!dest.exists(), "目标已存在，请换一个目录");
    let parent = dest.parent().context("归档路径无效")?;
    let stage = tempfile::tempdir_in(parent)?;
    let dir = stage.path().join("book");
    let mut db = Project::create(&dir, snapshot.book.title)?;
    for name in &files {
        fs::copy(assets.join(name), dir.join("assets").join(name))?;
    }
    if !notes.is_empty() {
        fs::write(
            dir.join("候选参数.json"),
            serde_json::to_vec_pretty(&notes)?,
        )?;
    }
    if !snapshot.book.pages.is_empty() {
        db.apply(
            Patch {
                base_revision: 1,
                message: format!("精简自版本 {revision}"),
                operations: snapshot
                    .book
                    .pages
                    .into_iter()
                    .map(|page| Operation::InsertPage { before: None, page })
                    .collect(),
            },
            false,
        )?;
    }
    db.snapshot(None)?;
    drop(db);
    fs::rename(dir, dest)?;
    Ok(ArchiveReport {
        files: files.len(),
        removed,
        metadata: notes.len(),
    })
}
#[test]
fn preserves_cover() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("original");
    let dest = tmp.path().join("copy");
    let mut db = Project::create(&src, "测试".into()).unwrap();
    for f in ["cover.png", "ref.png", "main.png", "drop.png"] {
        fs::write(src.join("assets").join(f), b"example").unwrap();
    }
    let op = serde_json::json!({"base_revision":1,"message":"test","operations":[{"op":"insert_page","page":{"id":"a","width":832,"height":1216,"title":"封面","panels":[{"id":"x","rect":[0,0,1,1],"prompt":"","image":"cover.png"}]}},{"op":"insert_page","page":{"id":"b","width":832,"height":1216,"title":"正文","panels":[{"id":"x","rect":[0,0,1,1],"prompt":"","image":"main.png","reference":"ref.png","candidates":[{"image":"cover.png"},{"image":"drop.png"}]}]}}]});
    db.apply(serde_json::from_value(op).unwrap(), false)
        .unwrap();
    let report = archive(&src, &dest, 2, true).unwrap();
    assert_eq!(report.files, 3);
    assert_eq!(report.removed, 2);
    assert!(dest.join("assets/cover.png").is_file());
    assert!(!dest.join("assets/drop.png").exists());
    assert_eq!(
        Project::open(&dest, false)
            .unwrap()
            .snapshot(None)
            .unwrap()
            .book
            .pages
            .len(),
        2
    );
    assert_eq!(
        db.snapshot(None).unwrap().book.pages[1].panels[0]
            .candidates
            .len(),
        2
    );
    assert!(archive(&src, &dest, 2, false).is_err())
}
