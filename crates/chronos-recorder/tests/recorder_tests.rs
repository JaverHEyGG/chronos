use chronos_protocol::{EventDraft, EventKind};
use chronos_recorder::{Recorder, RecordingMeta};
use chronos_storage::Storage;
use serde_json::{Map, json};
use tokio::sync::broadcast;

#[tokio::test]
async fn records_orders_batches_and_broadcasts() {
    let storage = Storage::open_in_memory().unwrap();
    let (live_tx, mut live_rx) = broadcast::channel(128);
    let handle = Recorder::start(
        storage.clone(),
        RecordingMeta {
            id: None,
            name: "Batch test".into(),
            game_id: "keyhold".into(),
            game_name: "Keyhold".into(),
            adapter: "in-process".into(),
            seed: Some(7),
            replay_of: None,
            deterministic: true,
        },
        live_tx,
    )
    .unwrap();

    handle.record_input("open vault_chest").await.unwrap();
    let mut p = Map::new();
    p.insert("command".into(), json!("open vault_chest"));
    let root = handle
        .record_event(EventDraft {
            kind: EventKind::Input,
            name: "input.command".into(),
            params: p,
            result: None,
            parent: None,
            interaction: None,
            source: None,
        })
        .await
        .unwrap();
    assert_eq!(root.seq, 1);
    assert_eq!(root.interaction, Some(1));

    for i in 0..60 {
        let ev = handle
            .record_event(EventDraft {
                kind: EventKind::Action,
                name: format!("step.{i}"),
                params: Map::new(),
                result: Some(json!(i)),
                parent: Some(root.seq),
                interaction: None,
                source: None,
            })
            .await
            .unwrap();
        assert_eq!(ev.seq, (i + 2) as u64);
        assert_eq!(ev.interaction, Some(1));
    }

    handle
        .record_snapshot(61, "after #1", json!({"room": "vault"}))
        .await
        .unwrap();

    let rec = handle.finish().await.unwrap();
    assert_eq!(rec.event_count, 61);
    assert_eq!(rec.inputs, vec!["open vault_chest"]);

    let stored = storage.list_events(&rec.id).unwrap();
    assert_eq!(stored.len(), 61);
    assert!(
        stored
            .windows(2)
            .all(|w| w[0].seq < w[1].seq && w[0].ts_us <= w[1].ts_us)
    );

    let notice = live_rx.try_recv().unwrap();
    assert_eq!(notice.recording_id, rec.id);
    assert_eq!(notice.event.seq, 1);
}
