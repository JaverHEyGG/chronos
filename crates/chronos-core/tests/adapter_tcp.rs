use chronos_core::{Engine, EngineConfig};
use chronos_protocol::{
    ConditionOp, EventKind, PatchAction, PatchCondition, PatchRule, PatchTarget,
};
use chronos_timeline::EventFilter;
use keyhold::{Game, RemoteInstrumentation};
use serde_json::json;

#[tokio::test]
async fn adapter_tcp_records_and_serves_patch_decisions() {
    let engine = Engine::start(EngineConfig {
        db_path: None,
        adapter_addr: "127.0.0.1:0".into(),
        plugin_paths: vec![],
    })
    .await
    .unwrap();

    let status = engine.status().await;
    assert!(status.adapter_bound);
    let addr = status.adapter_addr.clone();

    engine
        .save_patch(PatchRule {
            id: "tcp-bypass".into(),
            name: "TCP chest bypass".into(),
            description: "".into(),
            enabled: true,
            priority: 10,
            target: PatchTarget {
                game: "keyhold".into(),
                hook: "chest.can_open".into(),
            },
            conditions: vec![PatchCondition {
                path: "chest_id".into(),
                op: ConditionOp::Eq,
                value: Some(json!("vault_chest")),
            }],
            action: PatchAction::Override { value: json!(true) },
        })
        .unwrap();

    let rec_id = tokio::task::spawn_blocking(move || {
        let mut instr = RemoteInstrumentation::connect(&addr, 7).unwrap();
        let rid = instr.recording_id().unwrap().to_string();
        let mut game = Game::new(7);
        game.step("go hall", &mut instr);
        game.step("go vault", &mut instr);
        let outcome = game.step("open vault_chest", &mut instr);
        assert!(outcome.message.contains("Opened vault_chest"));
        instr.close().unwrap();
        rid
    })
    .await
    .unwrap();

    // Give the server task a moment to finalize the recording after Bye
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;

    let rec = engine.get_recording(&rec_id).unwrap();
    assert!(rec.event_count > 0);
    let page = engine
        .query_events(&rec_id, &EventFilter::default())
        .unwrap();
    assert!(page.events.iter().any(|e| e.name == "chest.opened"));
    assert!(
        page.events
            .iter()
            .any(|e| e.kind == EventKind::PatchApplied && e.name == "patch.applied")
    );
}
