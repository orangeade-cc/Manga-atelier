use manga_core::{Patch, Project};
use serde_json::{Value, json};
use tempfile::{TempDir, tempdir};

fn setup() -> (TempDir, Project) {
    let tmp = tempdir().unwrap();
    let mut project = Project::create(&tmp.path().join("漫画"), "雪落之前".into()).unwrap();
    project
        .apply(
            serde_json::from_str(include_str!("../../../examples/first.json")).unwrap(),
            false,
        )
        .unwrap();
    (tmp, project)
}
fn revision() -> Patch {
    serde_json::from_str(include_str!("../../../examples/revise.json")).unwrap()
}
fn edit(operations: Value) -> Patch {
    serde_json::from_value(json!({"base_revision":2,"message":"人工精修","operations":operations}))
        .unwrap()
}

#[test]
fn handoff_keeps_manual_edits_and_old_revision() {
    let (tmp, mut project) = setup();
    let manual = edit(json!([
        {"op":"move_bubble","page_id":"station","bubble_id":"dialogue","center":[0.4,0.5],"tail":[0.2,0.3]},
        {"op":"set_bubble_text","page_id":"station","bubble_id":"dialogue","text":"等我！"}
    ]));
    project.apply(manual, false).unwrap();
    let before = project.snapshot(None).unwrap();
    let mut patch = revision();
    patch.base_revision = before.revision;
    let result = project.apply(patch, false).unwrap();
    assert_eq!(result.revision, 4);
    drop(project);
    let reopened = Project::open(&tmp.path().join("漫画"), false).unwrap();
    let current = reopened.snapshot(None).unwrap();
    assert_eq!(current.book.pages[0].id, "snow");
    let mut expected = before.book.pages[0].clone();
    expected.panels[1].prompt = "red scarf, looking back".into();
    assert_eq!(current.book.pages[1], expected);
    assert_eq!(expected.bubbles[0].text, "等我！");
    assert_eq!(expected.bubbles[0].center, [0.4, 0.5]);
    assert_eq!(reopened.snapshot(Some(3)).unwrap().book, before.book);
}

#[test]
fn preview_requires_no_write_access() {
    let (tmp, project) = setup();
    let mut other = Project::open(&tmp.path().join("漫画"), false).unwrap();
    let r = other.apply(revision(), true).unwrap();
    assert_eq!(r.page_count, 2);
    assert_eq!(project.history().unwrap().len(), 2);
    assert_eq!(project.snapshot(None).unwrap().book.pages.len(), 1);
}
#[test]
fn stale_writer_cannot_overwrite_new_work() {
    let (tmp, mut project) = setup();
    let mut other = Project::open(&tmp.path().join("漫画"), true).unwrap();
    project.apply(revision(), false).unwrap();
    assert!(
        other
            .apply(revision(), false)
            .unwrap_err()
            .to_string()
            .contains("工程已更新")
    );
    assert_eq!(other.history().unwrap().len(), 3);
}
#[test]
fn failed_batch_and_invalid_coordinates_leave_no_changes() {
    let (_tmp, mut project) = setup();
    let before = project.snapshot(None).unwrap();
    for id in ["missing", "dialogue"] {
        let p = edit(json!([
            {"op":"set_panel_prompt","page_id":"station","panel_id":"wide","prompt":"should not persist"},
            {"op":"move_bubble","page_id":"station","bubble_id":id,"center":[1.3,0.1],"tail":[0.,0.]}
        ]));
        assert!(project.apply(p, false).is_err());
        assert_eq!(project.snapshot(None).unwrap().book, before.book);
        assert_eq!(project.history().unwrap().len(), 2);
    }
}
#[test]
fn duplicate_id_and_unknown_fields_fail() {
    let (_tmp, mut project) = setup();
    let mut patch = revision();
    if let manga_core::Operation::InsertPage { page, .. } = &mut patch.operations[0] {
        page.id = "station".into();
    }
    assert!(project.apply(patch, false).is_err());
    assert!(
        serde_json::from_value::<Patch>(
            json!({"base_revision":2,"message":"x","operations":[],"typo":true})
        )
        .is_err()
    );
}
#[test]
fn create_never_replaces_existing_folder() {
    let (tmp, project) = setup();
    assert!(Project::create(&tmp.path().join("漫画"), "other".into()).is_err());
    assert_eq!(project.snapshot(None).unwrap().book.title, "雪落之前");
}

#[test]
fn rolling_draft_keeps_checkpoint_and_pre_agent_pages() {
    let (_tmp, mut db) = setup();
    let change = |base, text: &str| {
        let mut p = edit(
            json!([{"op":"set_bubble_text","page_id":"station","bubble_id":"dialogue","text":text}]),
        );
        p.base_revision = base;
        p
    };
    db.save_draft(change(2, "one")).unwrap();
    db.save_draft(change(3, "two")).unwrap();
    assert_eq!(db.history().unwrap().len(), 3);
    assert!(db.snapshot(Some(3)).is_err());
    assert!(db.save_draft(change(3, "stale")).is_err());
    let saved = db.checkpoint(4, 4, "named").unwrap();
    assert_eq!(db.history().unwrap().len(), 3);
    db.save_draft(change(5, "three")).unwrap();
    let draft = db.snapshot(None).unwrap();
    let mut patch = revision();
    patch.base_revision = 6;
    db.apply(patch, false).unwrap();
    db.save_draft(change(7, "four")).unwrap();
    assert_eq!(db.snapshot(Some(6)).unwrap().book, draft.book);
    assert_eq!(db.snapshot(Some(5)).unwrap().book, saved.book);
}
