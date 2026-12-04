use chronos_core::{Engine, EngineConfig};
use chronos_protocol::{
    ConditionOp, EventKind, PatchAction, PatchCondition, PatchRule, PatchTarget,
};
use chronos_timeline::EventFilter;
use serde_json::json;

#[tokio::test]
async fn demo_chest_flow_records_denies_patches_and_restores() {
    let engine = Engine::start(EngineConfig::default()).await.unwrap();

    // 1. Run without taking the key: chest must deny access.
    let s1 = engine
        .demo_start(7, true, Some("Baseline".into()))
        .await
        .unwrap();
    let rec1_id = s1.recording_id.unwrap();

    engine.demo_step("go hall").await.unwrap();
    engine.demo_step("go vault").await.unwrap();
    let step_open = engine.demo_step("open vault_chest").await.unwrap();
    assert!(step_open.message.contains("locked"));
    assert!(
        !step_open.state["chests"]["vault_chest"]["opened"]
            .as_bool()
            .unwrap()
    );
    engine.demo_end().await.unwrap();

    let evs1 = engine
        .query_events(&rec1_id, &EventFilter::default())
        .unwrap();
    assert!(evs1.events.iter().any(|e| e.name == "chest.open_denied"));
    assert!(evs1.events.iter().any(|e| e.kind == EventKind::Decision
        && e.name == "chest.can_open"
        && e.result == Some(json!(false))));

    // 2. Add patch to open vault_chest without a key.
    let patch = PatchRule {
        id: "open-no-key".into(),
        name: "Chest opens without key".into(),
        description: "Test patch".into(),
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
    };
    engine.save_patch(patch).unwrap();

    // 3. Run again with same path (no key) -> chest opens!
    let s2 = engine
        .demo_start(7, true, Some("Patched".into()))
        .await
        .unwrap();
    let rec2_id = s2.recording_id.unwrap();
    engine.demo_step("go hall").await.unwrap();
    engine.demo_step("go vault").await.unwrap();
    let step_open_patched = engine.demo_step("open vault_chest").await.unwrap();
    assert!(step_open_patched.message.contains("Opened vault_chest"));
    assert!(
        step_open_patched.state["chests"]["vault_chest"]["opened"]
            .as_bool()
            .unwrap()
    );
    let inv = step_open_patched.state["inventory"].as_array().unwrap();
    assert!(inv.iter().any(|i| i["item"] == "gold"));
    assert!(inv.iter().any(|i| i["item"] == "ruby"));
    engine.demo_end().await.unwrap();

    let evs2 = engine
        .query_events(&rec2_id, &EventFilter::default())
        .unwrap();
    assert!(evs2.events.iter().any(|e| e.name == "chest.opened"));
    assert!(
        evs2.events
            .iter()
            .any(|e| e.kind == EventKind::PatchApplied && e.name == "patch.applied")
    );

    let apps = engine.list_patch_applications(50).unwrap();
    assert_eq!(apps.len(), 1);
    assert_eq!(apps[0].recording_id, rec2_id);
    assert_eq!(apps[0].patch_id, "open-no-key");
    assert_eq!(apps[0].hook, "chest.can_open");

    // 4. Disable patch -> denied again.
    engine.set_patch_enabled("open-no-key", false).unwrap();
    let _s3 = engine
        .demo_start(7, true, Some("Disabled".into()))
        .await
        .unwrap();
    engine.demo_step("go hall").await.unwrap();
    engine.demo_step("go vault").await.unwrap();
    let step_open_disabled = engine.demo_step("open vault_chest").await.unwrap();
    assert!(step_open_disabled.message.contains("locked"));
    engine.demo_end().await.unwrap();
}
