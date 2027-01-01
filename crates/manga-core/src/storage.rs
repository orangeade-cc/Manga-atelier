use crate::{Book, Page, Patch};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OpenFlags, TransactionBehavior, params};
use serde::Serialize;
use std::{collections::BTreeSet, fs, path::Path};

const SCHEMA: &str = "
CREATE TABLE revisions(
    revision INTEGER PRIMARY KEY, title TEXT NOT NULL, message TEXT NOT NULL,
    created_utc TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE TABLE pages(
    page_id TEXT NOT NULL, revision INTEGER NOT NULL REFERENCES revisions(revision),
    body TEXT NOT NULL, PRIMARY KEY(page_id,revision)
);
CREATE TABLE ordering(
    revision INTEGER NOT NULL REFERENCES revisions(revision), position INTEGER NOT NULL,
    page_id TEXT NOT NULL, page_revision INTEGER NOT NULL,
    PRIMARY KEY(revision,position), UNIQUE(revision,page_id),
    FOREIGN KEY(page_id,page_revision) REFERENCES pages(page_id,revision)
);
PRAGMA user_version=1;";

pub struct Project(Connection);

#[derive(Serialize)]
pub struct Snapshot {
    pub revision: i64,
    pub book: Book,
}
#[derive(Debug, Serialize)]
pub struct Receipt {
    pub revision: i64,
    pub dry_run: bool,
    pub changed_pages: BTreeSet<String>,
    pub page_count: usize,
}
#[derive(Serialize)]
pub struct Version {
    pub revision: i64,
    pub message: String,
    pub created_utc: String,
}

impl Project {
    /// 只在新目录初始化，避免把旧工程当作空白工程写入。
    pub fn create(dir: &Path, title: String) -> Result<Self> {
        let book = Book {
            title,
            pages: vec![],
        };
        book.validate()?;
        fs::create_dir(dir).context("请提供尚不存在的工程目录，父目录需已存在")?;
        fs::create_dir(dir.join("assets"))?;
        let mut db = Connection::open(dir.join("project.manga"))?;
        let tx = db.transaction()?;
        tx.execute_batch(SCHEMA)?;
        tx.execute(
            "INSERT INTO revisions(title,message) VALUES(?1,'创建工程')",
            [book.title],
        )?;
        tx.commit()?;
        Ok(Self(db))
    }

    pub fn open(dir: &Path, writable: bool) -> Result<Self> {
        let flags = if writable {
            OpenFlags::SQLITE_OPEN_READ_WRITE
        } else {
            OpenFlags::SQLITE_OPEN_READ_ONLY
        };
        let db = Connection::open_with_flags(dir.join("project.manga"), flags)?;
        db.execute_batch("PRAGMA foreign_keys=ON;")?;
        let version: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        ensure!(version == 1, "无法识别工程版本 {version}");
        Ok(Self(db))
    }

    pub fn snapshot(&self, revision: Option<i64>) -> Result<Snapshot> {
        read_snapshot(&self.0, revision)
    }

    pub fn current_revision(&self) -> Result<i64> {
        Ok(self
            .0
            .query_row("SELECT MAX(revision) FROM revisions", [], |row| row.get(0))?)
    }

    pub fn history(&self) -> Result<Vec<Version>> {
        let mut query = self
            .0
            .prepare("SELECT revision,message,created_utc FROM revisions ORDER BY revision DESC")?;
        let rows = query.query_map([], |row| {
            Ok(Version {
                revision: row.get(0)?,
                message: row.get(1)?,
                created_utc: row.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn apply(&mut self, patch: Patch, dry_run: bool) -> Result<Receipt> {
        self.submit(patch, dry_run, false)
    }

    pub fn save_draft(&mut self, patch: Patch) -> Result<Receipt> {
        self.submit(patch, false, true)
    }

    fn submit(&mut self, patch: Patch, dry_run: bool, draft: bool) -> Result<Receipt> {
        ensure!(
            !patch.message.trim().is_empty() && !patch.operations.is_empty(),
            "需要改动说明和至少一项操作"
        );
        let tx = self.0.transaction_with_behavior(if dry_run {
            TransactionBehavior::Deferred
        } else {
            TransactionBehavior::Immediate
        })?;
        let Snapshot { revision, mut book } = read_snapshot(&tx, None)?;
        ensure!(
            patch.base_revision == revision,
            "工程已更新：提交基于版本 {}，当前版本 {revision}，请重新读取",
            patch.base_revision
        );
        let mut changed = BTreeSet::new();
        for (i, op) in patch.operations.into_iter().enumerate() {
            let id = book
                .apply(op)
                .with_context(|| format!("操作 {} 失败", i + 1))?;
            changed.insert(id);
        }
        book.validate()?;
        let mut receipt = Receipt {
            revision,
            dry_run,
            changed_pages: changed,
            page_count: book.pages.len(),
        };
        if dry_run {
            return Ok(receipt);
        }
        tx.execute(
            "INSERT INTO revisions(title,message) VALUES(?1,?2)",
            params![book.title, patch.message],
        )?;
        let next = tx.last_insert_rowid();
        // 新版本只追加受影响的页面，未改页面沿用已有快照。
        for (i, p) in book.pages.iter().enumerate() {
            let source = if receipt.changed_pages.contains(&p.id) {
                tx.execute(
                    "INSERT INTO pages VALUES(?1,?2,?3)",
                    params![p.id, next, serde_json::to_string(p)?],
                )?;
                next
            } else {
                tx.query_row(
                    "SELECT page_revision FROM ordering WHERE revision=?1 AND page_id=?2",
                    params![revision, p.id],
                    |row| row.get::<_, i64>(0),
                )?
            };
            tx.execute(
                "INSERT INTO ordering VALUES(?1,?2,?3,?4)",
                params![next, i, p.id, source],
            )?;
        }
        finish_draft(&tx, revision, next, draft, !draft)?;
        tx.commit()?;
        receipt.revision = next;
        Ok(receipt)
    }
}

// Only a marked desktop draft is disposable. Never infer that from a user-visible message.
fn finish_draft(db: &Connection, base: i64, next: i64, draft: bool, preserve: bool) -> Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS live_draft(revision INTEGER PRIMARY KEY)")?;
    let rolling = db.execute("DELETE FROM live_draft WHERE revision=?1", [base])? > 0;
    db.execute("DELETE FROM live_draft", [])?;
    if rolling && preserve {
        db.execute(
            "UPDATE revisions SET message=?1 WHERE revision=?2",
            params![
                if draft {
                    "工作稿"
                } else {
                    "改稿前工作稿"
                },
                base
            ],
        )?;
    } else if rolling {
        // Move still-used page bodies to the new head atomically; shared older bodies stay put.
        db.execute_batch("PRAGMA defer_foreign_keys=ON")?;
        db.execute("DELETE FROM ordering WHERE revision=?1", [base])?;
        db.execute("UPDATE pages SET revision=?2 WHERE revision=?1 AND page_id IN (SELECT page_id FROM ordering WHERE revision=?2 AND page_revision=?1)",params![base,next])?;
        db.execute(
            "UPDATE ordering SET page_revision=?2 WHERE revision=?2 AND page_revision=?1",
            params![base, next],
        )?;
        db.execute("DELETE FROM pages WHERE revision=?1", [base])?;
        db.execute("DELETE FROM revisions WHERE revision=?1", [base])?;
    }
    if draft {
        db.execute("INSERT INTO live_draft VALUES(?1)", [next])?;
        db.execute(
            "UPDATE revisions SET message='当前工作稿' WHERE revision=?1",
            [next],
        )?;
    }
    Ok(())
}

fn read_snapshot(db: &Connection, requested: Option<i64>) -> Result<Snapshot> {
    let (revision,title):(i64,String)=db.query_row(
        "SELECT revision,title FROM revisions WHERE revision=COALESCE(?1,(SELECT MAX(revision) FROM revisions))",
        [requested],|row|Ok((row.get(0)?,row.get(1)?))).context("找不到工程版本")?;
    let mut stmt=db.prepare("SELECT o.page_id,p.body FROM ordering o LEFT JOIN pages p
        ON p.page_id=o.page_id AND p.revision=o.page_revision WHERE o.revision=?1 ORDER BY o.position")?;
    let mut rows = stmt.query([revision])?;
    let mut pages = Vec::new();
    while let Some(row) = rows.next()? {
        let page: Page = serde_json::from_str(&row.get::<_, String>(1)?)?;
        ensure!(page.id == row.get::<_, String>(0)?, "页面索引与内容不一致");
        pages.push(page);
    }
    let book = Book { title, pages };
    book.validate()?;
    Ok(Snapshot { revision, book })
}

#[derive(Serialize, serde::Deserialize)]
pub struct Request {
    pub id: i64,
    pub revision: i64,
    pub page: String,
    pub panel: String,
}
impl Project {
    pub fn enqueue(
        &mut self,
        ids: &[String],
        panels: &[String],
        missing: bool,
    ) -> Result<Vec<Request>> {
        self.enqueue_inner(ids, panels, missing, None)
    }
    /// 编辑窗口只能提交已保存的修订，同一修订的待处理目标去重。
    pub fn enqueue_draft(
        &mut self,
        ids: &[String],
        panels: &[String],
        missing: bool,
        revision: i64,
    ) -> Result<Vec<Request>> {
        self.enqueue_inner(ids, panels, missing, Some(revision))
    }
    fn enqueue_inner(
        &mut self,
        ids: &[String],
        panels: &[String],
        missing: bool,
        expected: Option<i64>,
    ) -> Result<Vec<Request>> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let current = read_snapshot(&tx, None)?;
        ensure!(
            !ids.is_empty() && (panels.is_empty() || ids.len() == 1),
            "需指定页，选择画格时限单页"
        );
        tx.execute_batch("CREATE TABLE IF NOT EXISTS requests(id INTEGER PRIMARY KEY AUTOINCREMENT,revision INTEGER NOT NULL,page TEXT NOT NULL,panel TEXT NOT NULL,status TEXT NOT NULL);")?;
        ensure!(
            expected.is_none_or(|r| r == current.revision),
            "工程已更新，请重新打开"
        );
        let mut result = vec![];
        let mut seen = BTreeSet::new();
        for id in ids {
            if !seen.insert(id) {
                continue;
            }
            let page = current
                .book
                .pages
                .iter()
                .find(|p| p.id == *id)
                .context("找不到指定页")?;
            let targets = if page.whole {
                std::slice::from_ref(page.full.as_ref().context("缺少整页稿")?)
            } else {
                &page.panels
            };
            ensure!(
                panels
                    .iter()
                    .all(|key| targets.iter().any(|p| p.id == *key)),
                "找不到指定生成目标"
            );
            for panel in targets {
                if (missing && panel.image.is_some())
                    || (!panels.is_empty() && !panels.contains(&panel.id))
                {
                    continue;
                }
                if expected.is_some() && tx.query_row("SELECT EXISTS(SELECT 1 FROM requests WHERE revision=?1 AND page=?2 AND panel=?3 AND status='pending')",params![current.revision,id,panel.id],|row|row.get::<_,bool>(0))?{continue}
                tx.execute(
                    "INSERT INTO requests(revision,page,panel,status) VALUES(?1,?2,?3,'pending')",
                    params![current.revision, id, panel.id],
                )?;
                result.push(Request {
                    id: tx.last_insert_rowid(),
                    revision: current.revision,
                    page: id.clone(),
                    panel: panel.id.clone(),
                })
            }
        }
        tx.commit()?;
        Ok(result)
    }
    pub fn requests(&self) -> Result<Vec<Request>> {
        if !self.0.table_exists(None, "requests")? {
            return Ok(vec![]);
        }
        let mut stmt = self.0.prepare(
            "SELECT id,revision,page,panel FROM requests WHERE status='pending' ORDER BY id",
        )?;
        Ok(stmt
            .query_map([], |row| {
                Ok(Request {
                    id: row.get(0)?,
                    revision: row.get(1)?,
                    page: row.get(2)?,
                    panel: row.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }
    pub fn claim(&self, id: i64, status: &str) -> Result<bool> {
        ensure!(matches!(status, "cancelled" | "claimed"), "无效的领取状态");
        Ok(self.0.execute(
            "UPDATE requests SET status=?1 WHERE id=?2 AND status='pending'",
            params![status, id],
        )? == 1)
    }
}

impl Project {
    pub fn checkpoint(&mut self, base: i64, source: i64, message: &str) -> Result<Snapshot> {
        ensure!(!message.trim().is_empty(), "请填写版本名");
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        ensure!(
            read_snapshot(&tx, None)?.revision == base,
            "工程已更新，请重新打开版本列表"
        );
        let snapshot = read_snapshot(&tx, Some(source))?;
        tx.execute(
            "INSERT INTO revisions(title,message) VALUES(?1,?2)",
            params![snapshot.book.title, message],
        )?;
        let revision = tx.last_insert_rowid();
        tx.execute("INSERT INTO ordering SELECT ?1,position,page_id,page_revision FROM ordering WHERE revision=?2",params![revision,source])?;
        finish_draft(&tx, base, revision, false, source != base)?;
        tx.commit()?;
        self.snapshot(Some(revision))
    }
}
#[test]
fn requests_and_restore() {
    let tmp = tempfile::tempdir().unwrap();
    let mut db = Project::create(&tmp.path().join("test"), "测试".into()).unwrap();
    db.apply(
        serde_json::from_str(include_str!("../../../examples/first.json")).unwrap(),
        false,
    )
    .unwrap();
    let ids = db
        .enqueue(&["station".into()], &["wide".into()], true)
        .unwrap();
    assert!(
        db.enqueue_draft(&["station".into()], &["wide".into()], true, 2)
            .unwrap()
            .is_empty()
    );
    assert!(
        db.enqueue_draft(&["station".into()], &[], false, 1)
            .is_err()
    );
    assert_eq!(db.requests().unwrap().len(), 1);
    assert!(db.claim(ids[0].id, "claimed").unwrap());
    assert!(!db.claim(ids[0].id, "claimed").unwrap());
    db.checkpoint(2, 2, "定稿").unwrap();
    assert!(db.checkpoint(2, 1, "旧版本").is_err());
    assert!(db.checkpoint(3, 1, "空白").unwrap().book.pages.is_empty());
    assert_eq!(db.checkpoint(4, 3, "恢复").unwrap().book.pages.len(), 1);
}
