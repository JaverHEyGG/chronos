use chronos_patch::PatchEngine;
use chronos_protocol::{Event, EventDraft, EventKind};
use chronos_recorder::{Recorder, RecordingMeta};
use chronos_replay::{
    PatchSetOption, RecordedInstrumentation, ReplayManager, ReplayMode, StartReplayRequest,
    find_first_divergence,
};
use chronos_storage::Storage;
use keyhold::Game;
use serde_json::Map;
use tokio::sync::broadcast;

#[tokio::test(start_paused = true)]
async fn playback_pacing_pause_step_and_seek() {
    let storage = Storage::open_in_memory().unwrap();
    let (live_tx, _) = broadcast::channel(64);
    let (replay_tx, _) = broadcast::channel(64);

    let handle = Recorder::start(
        storage.clone(),
        RecordingMeta {
            id: None,
            name: "Playback test".into(),
            game_id: "keyhold".into(),
            game_name: "Keyhold".into(),
            adapter: "in-process".into(),
            seed: Some(7),
            replay_of: None,
            deterministic: true,
        },
        live_tx.clone(),
    )
    .unwrap();

    for name in ["a", "b", "c"] {
        handle
            .record_event_sync(EventDraft {
                kind: EventKind::Action,
                name: name.into(),
                params: Map::new(),
                result: None,
                parent: None,
                interaction: None,
                source: None,
            })
            .unwrap();
    }
    let rec = handle.finish().await.unwrap();

    let manager = ReplayManager::new(storage, PatchEngine::new(vec![]), live_tx, replay_tx);
    let st = manager
        .start(StartReplayRequest {
            recording_id: rec.id.clone(),
            mode: ReplayMode::Playback,
            patch_set: PatchSetOption::Original,
            speed: 2.0,
            auto_play: false,
        })
        .await
        .unwrap();
    assert_eq!(st.total, 3);
    assert_eq!(st.cursor, 0);

    let st = manager.step().await.unwrap();
    assert_eq!(st.cursor, 1);
    assert_eq!(
        st.current_event.as_ref().map(|e| e.name.as_str()),
        Some("a")
    );

    manager.resume().await.unwrap();
    tokio::time::advance(std::time::Duration::from_millis(50)).await;
    tokio::task::yield_now().await;
    let st = manager.pause().await.unwrap();
    assert!(st.cursor >= 1);

    let st = manager.seek_checkpoint(3).await.unwrap();
    assert_eq!(st.cursor, 3);
    assert!(st.finished);

    manager.stop().await;
    assert!(!manager.state().active);
}

#[tokio::test]
async fn divergence_detects_first_mismatch() {
    let storage = Storage::open_in_memory().unwrap();
    let (live_tx, _) = broadcast::channel(64);
    let (replay_tx, _) = broadcast::channel(64);

    let handle = Recorder::start(
        storage.clone(),
        RecordingMeta {
            id: None,
            name: "Orig".into(),
            game_id: "keyhold".into(),
            game_name: "Keyhold".into(),
            adapter: "in-process".into(),
            seed: Some(7),
            replay_of: None,
            deterministic: true,
        },
        live_tx.clone(),
    )
    .unwrap();
    let mut g = Game::new(7);
    let mut instr = RecordedInstrumentation::new("keyhold", handle.clone(), None);
    for cmd in ["go hall", "go vault", "open vault_chest"] {
        handle.record_input_sync(cmd).unwrap();
        g.step(cmd, &mut instr);
    }
    let rec = handle.finish().await.unwrap();

    let manager = ReplayManager::new(
        storage.clone(),
        PatchEngine::new(vec![]),
        live_tx,
        replay_tx,
    );
    let (replay_id, div) = manager
        .reexecute_immediate(&rec.id, PatchSetOption::Original)
        .await
        .unwrap();
    assert!(div.is_none());
    let replayed = storage.get_recording(&replay_id).unwrap();
    assert_eq!(replayed.replay_of.as_deref(), Some(rec.id.as_str()));

    // Check helper directly on a synthetic mismatch
    let mut modified = instr.collected.clone();
    modified[0].name = "changed.event".into();
    let d = find_first_divergence(&instr.collected, &modified).unwrap();
    assert_eq!(d.first_seq, 1);
    let _: Vec<Event> = modified;
}
