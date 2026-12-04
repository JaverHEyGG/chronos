use std::path::PathBuf;

use chronos_core::{Engine, EngineConfig};

#[tokio::test]
async fn interaction_audit_plugin_runs_if_built() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let dist_root = manifest_dir
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("plugins")
        .join("dist");

    if !dist_root
        .join("interaction-audit")
        .join("plugin.wasm")
        .is_file()
    {
        eprintln!(
            "SKIPPING plugin_example test: {} not built (run scripts/build-plugins first)",
            dist_root.display()
        );
        return;
    }

    let engine = Engine::start(EngineConfig {
        db_path: None,
        adapter_addr: "127.0.0.1:0".into(),
        plugin_paths: vec![dist_root],
    })
    .await
    .unwrap();

    let plugins = engine.list_plugins().await;
    let audit = plugins
        .iter()
        .find(|p| p.id == "interaction-audit")
        .expect("interaction-audit should be discovered");
    assert!(audit.valid, "plugin invalid: {:?}", audit.error);

    let s = engine
        .demo_start(7, true, Some("Audit".into()))
        .await
        .unwrap();
    let rec_id = s.recording_id.unwrap();
    engine.demo_step("go hall").await.unwrap();
    engine.demo_step("go vault").await.unwrap();
    engine.demo_step("open vault_chest").await.unwrap();
    engine.demo_end().await.unwrap();

    let report = engine
        .run_plugin("interaction-audit", &rec_id)
        .await
        .unwrap();
    assert!(report.ok, "plugin run failed: {:?}", report.error);
    assert!(
        report
            .annotations
            .iter()
            .any(|a| a.message.contains("Denied chest access"))
    );
    assert!(
        report
            .annotations
            .iter()
            .any(|a| a.message.contains("Audit summary"))
    );

    let stored = engine.list_annotations(&rec_id).unwrap();
    assert_eq!(stored.len(), report.annotations.len());
}
