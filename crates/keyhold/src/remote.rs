use chronos_adapter_sdk::{ChronosClient, HelloConfig};
use chronos_protocol::{AdapterInfo, EventDraft};
use serde_json::{Map, Value};

use crate::{Game, Instrumentation};

pub struct RemoteInstrumentation {
    client: ChronosClient,
    last_cid: u64,
}

impl RemoteInstrumentation {
    pub fn connect(addr: &str, seed: u64) -> chronos_adapter_sdk::Result<Self> {
        let client = ChronosClient::connect(
            addr,
            HelloConfig {
                game: Game::info(),
                adapter: AdapterInfo {
                    name: "keyhold-tcp".into(),
                    version: env!("CARGO_PKG_VERSION").into(),
                },
                capabilities: vec![
                    "events".into(),
                    "snapshots".into(),
                    "decisions".into(),
                ],
                hooks: Game::hooks(),
                seed: Some(seed),
            },
        )?;
        Ok(Self {
            client,
            last_cid: 0,
        })
    }

    pub fn recording_id(&self) -> Option<&str> {
        self.client.recording_id.as_deref()
    }

    pub fn close(self) -> chronos_adapter_sdk::Result<()> {
        self.client.close()
    }
}

impl Instrumentation for RemoteInstrumentation {
    fn event(&mut self, ev: EventDraft) -> u64 {
        match self
            .client
            .event(ev.kind, ev.name, ev.params, ev.result, ev.parent)
        {
            Ok(cid) => {
                self.last_cid = cid;
                cid
            }
            Err(_) => {
                self.last_cid += 1;
                self.last_cid
            }
        }
    }

    fn snapshot(&mut self, after_ref: u64, label: &str, state: Value) {
        let _ = self.client.snapshot(after_ref, label, state);
    }

    fn decide(
        &mut self,
        _parent_ref: Option<u64>,
        hook: &str,
        context: Map<String, Value>,
        default: Value,
    ) -> Value {
        self.client.decide(hook, context, default)
    }
}
