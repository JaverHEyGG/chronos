use chronos_plugin::{PluginHost, SUPPORTED_API_VERSION};
use chronos_protocol::{AnnotationSeverity, Event, EventKind, PluginManifest};
use serde_json::Map;
use sha2::{Digest, Sha256};

fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn sample_event(seq: u64, name: &str) -> Event {
    Event {
        recording_id: "rec-1".into(),
        seq,
        ts_us: seq * 100,
        kind: EventKind::Action,
        name: name.into(),
        params: Map::new(),
        result: None,
        parent: None,
        interaction: Some(1),
        source: "keyhold".into(),
    }
}

fn valid_wat() -> &'static str {
    r#"
    (module
      (import "chronos" "log" (func $log (param i32 i32)))
      (memory (export "memory") 2)
      (data (i32.const 1024) "{\"annotations\":[{\"seq\":1,\"severity\":\"warning\",\"message\":\"wat-seen\"}]}")
      (data (i32.const 1280) "{\"annotations\":[{\"seq\":0,\"severity\":\"info\",\"message\":\"wat-done\"}]}")
      (data (i32.const 1408) "hello-from-wat")
      (func (export "chronos_alloc") (param $len i32) (result i32)
        (i32.const 256)
      )
      (func (export "chronos_on_event") (param $ptr i32) (param $len i32) (result i64)
        (call $log (i32.const 1408) (i32.const 14))
        ;; (1024 << 32) | 69
        (i64.or
          (i64.shl (i64.const 1024) (i64.const 32))
          (i64.const 69))
      )
      (func (export "chronos_finish") (result i64)
        ;; (1280 << 32) | 66
        (i64.or
          (i64.shl (i64.const 1280) (i64.const 32))
          (i64.const 66))
      )
    )
    "#
}

#[test]
fn valid_wat_plugin_executes_and_returns_annotations_and_logs() {
    let host = PluginHost::new(vec![]).unwrap();
    let wasm = wat::parse_str(valid_wat()).unwrap();
    let manifest = PluginManifest {
        id: "wat-test".into(),
        name: "WAT Test".into(),
        version: "0.1.0".into(),
        api_version: SUPPORTED_API_VERSION,
        description: "".into(),
        entry: "plugin.wasm".into(),
        sha256: sha256_hex(&wasm),
        permissions: vec![],
    };
    host.validate_manifest_and_wasm(&manifest, &wasm).unwrap();

    let report = host.execute_bytes("wat-test", &wasm, &[sample_event(1, "chest.open_denied")]);
    assert!(report.ok, "unexpected error: {:?}", report.error);
    assert_eq!(report.annotations.len(), 2);
    assert_eq!(report.annotations[0].severity, AnnotationSeverity::Warning);
    assert_eq!(report.annotations[0].message, "wat-seen");
    assert_eq!(report.annotations[1].message, "wat-done");
    assert_eq!(report.logs, vec!["hello-from-wat"]);
}

#[test]
fn infinite_loop_hits_fuel_limit() {
    let host = PluginHost::new(vec![]).unwrap();
    let wat_src = r#"
    (module
      (memory (export "memory") 1)
      (func (export "chronos_alloc") (param i32) (result i32) (i32.const 0))
      (func (export "chronos_on_event") (param i32 i32) (result i64)
        (loop $l
          br $l
        )
        (i64.const 0)
      )
    )
    "#;
    let wasm = wat::parse_str(wat_src).unwrap();
    let report = host.execute_bytes("loop-plugin", &wasm, &[sample_event(1, "a")]);
    assert!(!report.ok);
    let err = report.error.unwrap().to_lowercase();
    assert!(err.contains("fuel"), "expected fuel error, got: {err}");
}

#[test]
fn excessive_memory_growth_fails() {
    let host = PluginHost::new(vec![]).unwrap();
    let wat_src = r#"
    (module
      (memory (export "memory") 1)
      (func (export "chronos_alloc") (param i32) (result i32) (i32.const 0))
      (func (export "chronos_on_event") (param i32 i32) (result i64)
        ;; 600 pages = 37.5 MiB > 32 MiB limit; memory.grow returns -1
        (if (i32.eq (memory.grow (i32.const 600)) (i32.const -1))
          (then (unreachable))
        )
        (i64.const 0)
      )
    )
    "#;
    let wasm = wat::parse_str(wat_src).unwrap();
    let report = host.execute_bytes("oom-plugin", &wasm, &[sample_event(1, "a")]);
    assert!(!report.ok);
}

#[test]
fn rejects_wasi_import_bad_sha_and_bad_id() {
    let host = PluginHost::new(vec![]).unwrap();
    let wasi_wat = r#"
    (module
      (import "wasi_snapshot_preview1" "fd_write" (func (param i32 i32 i32 i32) (result i32)))
      (memory (export "memory") 1)
      (func (export "chronos_alloc") (param i32) (result i32) (i32.const 0))
      (func (export "chronos_on_event") (param i32 i32) (result i64) (i64.const 0))
    )
    "#;
    let wasi_wasm = wat::parse_str(wasi_wat).unwrap();
    let m_wasi = PluginManifest {
        id: "wasi-bad".into(),
        name: "Bad".into(),
        version: "0.1.0".into(),
        api_version: SUPPORTED_API_VERSION,
        description: "".into(),
        entry: "plugin.wasm".into(),
        sha256: sha256_hex(&wasi_wasm),
        permissions: vec![],
    };
    let err = host
        .validate_manifest_and_wasm(&m_wasi, &wasi_wasm)
        .unwrap_err()
        .to_string();
    assert!(err.contains("disallowed import"), "got: {err}");

    // Bad sha256
    let good_wasm = wat::parse_str(valid_wat()).unwrap();
    let mut m_bad_sha = m_wasi.clone();
    m_bad_sha.id = "good-id".into();
    m_bad_sha.sha256 = "0000".repeat(16);
    let err_sha = host
        .validate_manifest_and_wasm(&m_bad_sha, &good_wasm)
        .unwrap_err()
        .to_string();
    assert!(err_sha.contains("sha256 mismatch"), "got: {err_sha}");

    // Bad id
    let mut m_bad_id = m_bad_sha;
    m_bad_id.id = "INVALID_ID!".into();
    m_bad_id.sha256 = sha256_hex(&good_wasm);
    let err_id = host
        .validate_manifest_and_wasm(&m_bad_id, &good_wasm)
        .unwrap_err()
        .to_string();
    assert!(err_id.contains("invalid plugin id"), "got: {err_id}");
}
