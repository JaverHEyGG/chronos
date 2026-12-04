use chronos_protocol::{Event, EventKind, Recording, RecordingStatus};
use chronos_storage::Storage;
use chronos_timeline::{EventFilter, query_events, related};
use serde_json::{Map, json};

fn setup() -> Storage {
    let storage = Storage::open_in_memory().unwrap();
    storage
        .create_recording(&Recording {
            id: "rec".into(),
            name: "Rec".into(),
            game_id: "keyhold".into(),
            game_name: "Keyhold".into(),
            adapter: "in-process".into(),
            created_at: "2026-12-04T09:00:00Z".into(),
            ended_at: None,
            status: RecordingStatus::Complete,
            event_count: 4,
            seed: Some(1),
            replay_of: None,
            deterministic: true,
            inputs: vec![],
        })
        .unwrap();

    let mut p1 = Map::new();
    p1.insert("command".into(), json!("open vault_chest"));
    let mut p2 = Map::new();
    p2.insert("chest_id".into(), json!("vault_chest"));
    let events = vec![
        Event {
            recording_id: "rec".into(),
            seq: 1,
            ts_us: 10,
            kind: EventKind::Input,
            name: "input.command".into(),
            params: p1,
            result: None,
            parent: None,
            interaction: Some(1),
            source: "keyhold".into(),
        },
        Event {
            recording_id: "rec".into(),
            seq: 2,
            ts_us: 20,
            kind: EventKind::Action,
            name: "chest.interact".into(),
            params: p2,
            result: None,
            parent: Some(1),
            interaction: Some(1),
            source: "keyhold".into(),
        },
        Event {
            recording_id: "rec".into(),
            seq: 3,
            ts_us: 30,
            kind: EventKind::Decision,
            name: "chest.can_open".into(),
            params: Map::new(),
            result: Some(json!(false)),
            parent: Some(2),
            interaction: Some(1),
            source: "keyhold".into(),
        },
        Event {
            recording_id: "rec".into(),
            seq: 4,
            ts_us: 40,
            kind: EventKind::Input,
            name: "input.command".into(),
            params: Map::new(),
            result: None,
            parent: None,
            interaction: Some(4),
            source: "keyhold".into(),
        },
    ];
    storage
        .insert_events_and_snapshots("rec", &events, &[], Some(4), None)
        .unwrap();
    storage
}

#[test]
fn filters_and_related_queries() {
    let storage = setup();

    let all = query_events(&storage, "rec", &EventFilter::default()).unwrap();
    assert_eq!(all.total, 4);

    let text = query_events(
        &storage,
        "rec",
        &EventFilter {
            text: Some("vault_chest".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(text.events.len(), 2);

    let by_kind = query_events(
        &storage,
        "rec",
        &EventFilter {
            kinds: vec![EventKind::Decision],
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(by_kind.events.len(), 1);
    assert_eq!(by_kind.events[0].seq, 3);

    let by_prefix = query_events(
        &storage,
        "rec",
        &EventFilter {
            name_prefix: Some("chest.".into()),
            limit: Some(1),
            offset: Some(1),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(by_prefix.total, 2);
    assert_eq!(by_prefix.events.len(), 1);
    assert_eq!(by_prefix.events[0].seq, 3);

    let rel = related(&storage, "rec", 2).unwrap();
    assert_eq!(rel.parent.as_ref().map(|e| e.seq), Some(1));
    assert_eq!(rel.children.len(), 1);
    assert_eq!(rel.children[0].seq, 3);
    assert_eq!(rel.interaction_root.as_ref().map(|e| e.seq), Some(1));
    assert_eq!(rel.interaction_events.len(), 3);

    let rel_input = related(&storage, "rec", 1).unwrap();
    assert!(rel_input.prev_same_name.is_none());
    assert_eq!(rel_input.next_same_name.as_ref().map(|e| e.seq), Some(4));
}
