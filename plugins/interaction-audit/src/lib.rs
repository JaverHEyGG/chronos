use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[link(wasm_import_module = "chronos")]
unsafe extern "C" {
    fn log(ptr: i32, len: i32);
}

#[derive(Default)]
struct State {
    in_buf: Vec<u8>,
    out_buf: Vec<u8>,
    total_events: u64,
    denied_count: u64,
    patched_count: u64,
    incomplete_checks: u64,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with_state<F, R>(f: F) -> R
where
    F: FnOnce(&mut State) -> R,
{
    let mut guard = STATE.lock().unwrap();
    let st = guard.get_or_insert_with(State::default);
    f(st)
}

fn host_log(msg: &str) {
    unsafe {
        log(msg.as_ptr() as i32, msg.len() as i32);
    }
}

#[derive(Deserialize)]
struct InputEvent {
    seq: u64,
    kind: String,
    name: String,
    #[serde(default)]
    params: serde_json::Map<String, Value>,
    #[serde(default)]
    result: Option<Value>,
}

#[derive(Serialize)]
struct Annotation {
    seq: u64,
    severity: &'static str,
    message: String,
}

#[derive(Serialize)]
struct OutputPayload {
    annotations: Vec<Annotation>,
}

fn pack_output(st: &mut State, payload: &OutputPayload) -> i64 {
    st.out_buf = serde_json::to_vec(payload).unwrap_or_else(|_| b"{}".to_vec());
    let ptr = st.out_buf.as_ptr() as u64;
    let len = st.out_buf.len() as u64;
    ((ptr << 32) | len) as i64
}

#[unsafe(no_mangle)]
pub extern "C" fn chronos_alloc(len: i32) -> i32 {
    if len <= 0 {
        return 0;
    }
    with_state(|st| {
        st.in_buf.resize(len as usize, 0);
        st.in_buf.as_mut_ptr() as i32
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn chronos_on_event(ptr: i32, len: i32) -> i64 {
    if ptr < 0 || len <= 0 {
        return 0;
    }
    let slice = unsafe { std::slice::from_raw_parts(ptr as *const u8, len as usize) };
    let Ok(ev) = serde_json::from_slice::<InputEvent>(slice) else {
        return 0;
    };

    with_state(|st| {
        st.total_events += 1;
        let mut annotations = Vec::new();

        if ev.name == "chest.open_denied" {
            st.denied_count += 1;
            let reason = ev
                .params
                .get("reason")
                .and_then(|v| v.as_str())
                .unwrap_or("locked");
            annotations.push(Annotation {
                seq: ev.seq,
                severity: "warning",
                message: format!("Denied chest access (reason: {reason})"),
            });
        }

        if ev.kind == "patch_applied" || ev.name == "patch.applied" {
            st.patched_count += 1;
            let patch_name = ev
                .params
                .get("patch_name")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown");
            let hook = ev
                .params
                .get("hook")
                .and_then(|v| v.as_str())
                .unwrap_or("?");
            annotations.push(Annotation {
                seq: ev.seq,
                severity: "info",
                message: format!("Patch '{patch_name}' modified hook '{hook}'"),
            });
        }

        if ev.kind == "check" && ev.result.is_none() {
            st.incomplete_checks += 1;
            annotations.push(Annotation {
                seq: ev.seq,
                severity: "warning",
                message: format!("Check '{}' produced no result", ev.name),
            });
        }

        if annotations.is_empty() {
            0
        } else {
            pack_output(st, &OutputPayload { annotations })
        }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn chronos_finish() -> i64 {
    with_state(|st| {
        let summary = format!(
            "Audit summary: {} events, {} denied, {} patched, {} incomplete checks",
            st.total_events, st.denied_count, st.patched_count, st.incomplete_checks
        );
        host_log(&summary);
        let payload = OutputPayload {
            annotations: vec![Annotation {
                seq: 0,
                severity: "info",
                message: summary,
            }],
        };
        pack_output(st, &payload)
    })
}
