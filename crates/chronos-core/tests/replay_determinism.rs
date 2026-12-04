use chronos_core::{Engine, EngineConfig};
use chronos_protocol::{ConditionOp, PatchAction, PatchCondition, PatchRule, PatchTarget};
use chronos_replay::PatchSetOption;
use serde_json::json;

#[tokio::test]
async fn replay_determinism_baseline_and_patched_divergence() {
    let engine = Engine::start(EngineConfig::default()).await.unwrap();

    let s = engine
        .demo_start(7, true, Some("Source".into()))
        .await
        .unwrap();
    let src_id = s.recording_id.unwrap();
    engine.demo_step("go hall").await.unwrap();
    engine.demo_step("go vault").await.unwrap();
    engine.demo_step("open vault_chest").await.unwrap();
    engine.demo_end().await.unwrap();

    // Baseline re-execution with Original patch set => zero divergence
    let (replay_orig_id, div_orig) = engine
        .replay_reexecute_immediate(&src_id, PatchSetOption::Original)
        .await
        .unwrap();
    assert!(div_orig.is_none());
    let rec_orig = engine.get_recording(&replay_orig_id).unwrap();
    assert_eq!(rec_orig.replay_of.as_deref(), Some(src_id.as_str()));

    // Enable patch and re-execute with Current => diverges at chest.can_open decision!
    engine
        .save_patch(PatchRule {
            id: "bypass".into(),
            name: "Bypass key".into(),
            description: "".into(),
            enabled: true,
            priority: 1,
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

    let (_replay_patched_id, div_patched) = engine
        .replay_reexecute_immediate(&src_id, PatchSetOption::Current)
        .await
        .unwrap();
    let div = div_patched.expect("expected divergence when patch enabled");
    assert_eq!(div.actual.as_ref().unwrap().name, "chest.can_open");
    assert_eq!(div.expected.as_ref().unwrap().result, Some(json!(false)));
    assert_eq!(div.actual.as_ref().unwrap().result, Some(json!(true)));
}
