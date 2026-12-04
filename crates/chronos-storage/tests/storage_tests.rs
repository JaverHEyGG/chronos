use chronos_protocol::{
    AnnotationSeverity, ConditionOp, Event, EventKind, PatchAction, PatchCondition, PatchRule,
    PatchTarget, Recording, RecordingStatus, Snapshot, StoredAnnotation,
};
use chronos_storage::{CURRENT_SCHEMA_VERSION, Storage};
use serde_json::{Map, Value, json};

fn sample_recording(id: &str) -> Recording {
    Recording {
        id: id.into(),
        name: "Test session".into(),
        game_id: "keyhold".into(),
        game_name: "Keyhold".into(),
        adapter: "in-process".into(),
        created_at: "2026-12-04T09:00:00Z".into(),
        ended_at: None,
        status: RecordingStatus::Recording,
        event_count: 0,
        seed: Some(7),
        replay_of: None,
        deterministic: true,
        inputs: vec![],
    }
}

#[test]
fn migrations_and_recording_crud() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("chronos.db");
    let storage = Storage::open(&db_path).unwrap();
    assert_eq!(storage.schema_version().unwrap(), CURRENT_SCHEMA_VERSION);

    let rec = sample_recording("rec-1");
    storage.create_recording(&rec).unwrap();

    let mut params = Map::new();
    params.insert("command".into(), json!("open vault_chest"));
    let ev = Event {
        recording_id: "rec-1".into(),
        seq: 1,
        ts_us: 100,
        kind: EventKind::Input,
        name: "input.command".into(),
        params,
        result: None,
        parent: None,
        interaction: Some(1),
        source: "keyhold".into(),
    };
    let snap = Snapshot {
        recording_id: "rec-1".into(),
        seq: 1,
        label: "after #1".into(),
        state: json!({"room": "vault"}),
    };
    storage
        .insert_events_and_snapshots(
            "rec-1",
            std::slice::from_ref(&ev),
            std::slice::from_ref(&snap),
            Some(1),
            Some(&["open vault_chest".into()]),
        )
        .unwrap();

    storage
        .finish_recording(
            "rec-1",
            RecordingStatus::Complete,
            "2026-12-04T09:01:00Z",
            1,
            &["open vault_chest".into()],
        )
        .unwrap();

    storage.rename_recording("rec-1", "Renamed").unwrap();
    let loaded = storage.get_recording("rec-1").unwrap();
    assert_eq!(loaded.name, "Renamed");
    assert_eq!(loaded.status, RecordingStatus::Complete);
    assert_eq!(loaded.event_count, 1);
    assert_eq!(loaded.inputs, vec!["open vault_chest"]);

    let events = storage.list_events("rec-1").unwrap();
    assert_eq!(events, vec![ev]);
    let snaps = storage.list_snapshots("rec-1").unwrap();
    assert_eq!(snaps, vec![snap]);

    let bundle = storage.export_recording("rec-1").unwrap();
    let imported_id = storage.import_recording(bundle).unwrap();
    assert_ne!(imported_id, "rec-1");
    assert_eq!(storage.list_recordings().unwrap().len(), 2);

    storage.delete_recording("rec-1").unwrap();
    assert_eq!(storage.list_recordings().unwrap().len(), 1);
}

#[test]
fn patch_and_annotation_crud() {
    let storage = Storage::open_in_memory().unwrap();
    storage
        .create_recording(&sample_recording("rec-a"))
        .unwrap();

    let patch = PatchRule {
        id: "p1".into(),
        name: "Bypass key".into(),
        description: "Opens chest".into(),
        enabled: true,
        priority: 10,
        target: PatchTarget {
            game: "keyhold".into(),
            hook: "chest.can_open".into(),
        },
        conditions: vec![PatchCondition {
            path: "chest_id".into(),
            op: ConditionOp::Eq,
            value: Some(Value::String("vault_chest".into())),
        }],
        action: PatchAction::Override {
            value: Value::Bool(true),
        },
    };
    storage.save_patch(&patch).unwrap();
    assert_eq!(storage.list_patches().unwrap().len(), 1);
    let toggled = storage.set_patch_enabled("p1", false).unwrap();
    assert!(!toggled.enabled);
    storage.delete_patch("p1").unwrap();
    assert!(storage.list_patches().unwrap().is_empty());

    let ann = StoredAnnotation {
        recording_id: "rec-a".into(),
        seq: 1,
        plugin_id: "interaction-audit".into(),
        severity: AnnotationSeverity::Warning,
        message: "Denied access".into(),
    };
    storage
        .replace_annotations("rec-a", "interaction-audit", std::slice::from_ref(&ann))
        .unwrap();
    assert_eq!(storage.list_annotations("rec-a").unwrap(), vec![ann]);
}
