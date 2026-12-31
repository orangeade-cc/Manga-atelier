use manga_core::{Project, valid_asset_name};
use serde_json::json;

#[test]
fn desktop_assets_and_negative_survive_roundtrip() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("桌面");
    let mut db = Project::create(&dir, "交接".into()).unwrap();
    db.apply(
        serde_json::from_str(include_str!("../../../examples/storyboard.json")).unwrap(),
        false,
    )
    .unwrap();
    let before = db.snapshot(None).unwrap();
    let patch=serde_json::from_value(json!({
        "base_revision":2,"message":"手调负面词",
        "operations":[{"op":"set_panel_negative","page_id":"station","panel_id":"wide","negative":"fog"}]
    })).unwrap();
    db.apply(patch, false).unwrap();
    let reader = Project::open(&dir, false).unwrap();
    assert_eq!(reader.current_revision().unwrap(), 3);
    let mut expected = before.book;
    expected.pages[0].panels[0].negative = "fog".into();
    assert_eq!(reader.snapshot(None).unwrap().book, expected);
}

#[test]
fn invalid_crop_and_file_names_are_rejected() {
    for name in [
        "../img.png",
        "dir/image.png",
        r"dir\file.png",
        "C:image.png",
        "test.svg",
    ] {
        assert!(!valid_asset_name(name));
    }
    assert!(valid_asset_name("素材.PNG"));
    let temp = tempfile::tempdir().unwrap();
    let mut db = Project::create(&temp.path().join("test"), "test".into()).unwrap();
    let mut patch: serde_json::Value =
        serde_json::from_str(include_str!("../../../examples/storyboard.json")).unwrap();
    patch["operations"][0]["page"]["panels"][0]["crop"] = json!([0.7, 0.1, 0.5, 0.5]);
    assert!(
        db.apply(serde_json::from_value(patch).unwrap(), false)
            .is_err()
    );
    assert_eq!(db.current_revision().unwrap(), 1);
}
