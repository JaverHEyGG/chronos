use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{AdapterInfo, EventKind, GameInfo, HookSpec, PatchApplication, RecordingId};

pub const PROTOCOL_VERSION: u32 = 1;
pub const MAX_WIRE_LINE_BYTES: usize = 1024 * 1024; // 1 MiB

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMessage {
    Hello {
        protocol: u32,
        game: GameInfo,
        adapter: AdapterInfo,
        #[serde(default)]
        capabilities: Vec<String>,
        #[serde(default)]
        hooks: Vec<HookSpec>,
        #[serde(default)]
        seed: Option<u64>,
    },
    Event {
        cid: u64,
        kind: EventKind,
        name: String,
        #[serde(default)]
        params: Map<String, Value>,
        #[serde(default)]
        result: Option<Value>,
        #[serde(default)]
        parent_cid: Option<u64>,
    },
    Snapshot {
        after_cid: u64,
        label: String,
        state: Value,
    },
    Decide {
        request_id: String,
        hook: String,
        #[serde(default)]
        context: Map<String, Value>,
        default: Value,
    },
    Bye,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    Welcome {
        session_id: String,
        #[serde(default)]
        recording_id: Option<RecordingId>,
    },
    Error {
        message: String,
    },
    Decision {
        request_id: String,
        value: Value,
        #[serde(default)]
        applied: Vec<PatchApplication>,
    },
}
