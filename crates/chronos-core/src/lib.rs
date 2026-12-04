use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use chronos_adapter::{AdapterServerContext, AdapterServerHandle, start_tcp_server};
use chronos_inspector::{BehaviorGraph, StateChange, build_graph, diff};
use chronos_patch::{
    HookRegistry, PatchEngine, export_patches_json, parse_patch_file, validate_patch,
};
use chronos_plugin::{DiscoveredPlugin, PluginError, PluginHost, PluginRunReport};
use chronos_protocol::{
    Event, HookSpec, PatchApplicationRecord, PatchRule, Recording, RecordingBundle, RecordingId,
    Snapshot, StoredAnnotation,
};
use chronos_recorder::{LiveEventNotice, Recorder, RecorderError, RecordingHandle, RecordingMeta};
use chronos_replay::{
    Divergence, PatchSetOption, RecordedInstrumentation, ReplayError, ReplayManager, ReplayMode,
    ReplayState, StartReplayRequest,
};
use chronos_storage::{Storage, StorageError};
use chronos_timeline::{
    EventFilter, RelatedEvents, TimelineError, TimelinePage, query_events, related,
};
use keyhold::{Game as KeyholdGame, NullInstrumentation};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;
use tokio::sync::{Mutex, broadcast};

pub const DEFAULT_ADAPTER_ADDR: &str = "127.0.0.1:47821";

#[derive(Debug, Error)]
pub enum EngineError {
    #[error("storage error: {0}")]
    Storage(#[from] StorageError),
    #[error("recorder error: {0}")]
    Recorder(#[from] RecorderError),
    #[error("timeline error: {0}")]
    Timeline(#[from] TimelineError),
    #[error("replay error: {0}")]
    Replay(#[from] ReplayError),
    #[error("patch error: {0}")]
    Patch(#[from] chronos_patch::PatchError),
    #[error("plugin error: {0}")]
    Plugin(#[from] PluginError),
    #[error("validation error: {0}")]
    Validation(String),
    #[error("no active demo session")]
    NoDemoSession,
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, EngineError>;

#[derive(Debug, Clone)]
pub struct EngineConfig {
    pub db_path: Option<PathBuf>,
    pub adapter_addr: String,
    pub plugin_paths: Vec<PathBuf>,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            db_path: None,
            adapter_addr: "127.0.0.1:0".into(),
            plugin_paths: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DemoStepResult {
    pub message: String,
    pub state: Value,
    pub available_actions: Vec<String>,
    pub new_events: Vec<Event>,
    pub recording_id: Option<RecordingId>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DemoSessionInfo {
    pub active: bool,
    pub seed: u64,
    pub recording_id: Option<RecordingId>,
    pub state: Option<Value>,
    pub available_actions: Vec<String>,
}

struct ActiveDemo {
    seed: u64,
    game: KeyholdGame,
    handle: Option<RecordingHandle>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineStatus {
    pub version: String,
    pub db_path: String,
    pub adapter_addr: String,
    pub adapter_bound: bool,
    pub adapter_error: Option<String>,
    pub live_sessions: usize,
    pub active_recording_id: Option<RecordingId>,
}

pub struct Engine {
    storage: Storage,
    db_path_label: String,
    patch_engine: PatchEngine,
    hook_registry: HookRegistry,
    replay_manager: ReplayManager,
    plugin_host: Mutex<PluginHost>,
    live_tx: broadcast::Sender<LiveEventNotice>,
    replay_tx: broadcast::Sender<ReplayState>,
    demo: Mutex<Option<ActiveDemo>>,
    adapter_handle: Mutex<Option<AdapterServerHandle>>,
    adapter_status: RwLock<(String, bool, Option<String>)>,
}

impl Engine {
    pub async fn start(config: EngineConfig) -> Result<Arc<Self>> {
        let (storage, db_path_label) = match &config.db_path {
            Some(path) => (Storage::open(path)?, path.to_string_lossy().to_string()),
            None => (Storage::open_in_memory()?, ":memory:".to_string()),
        };

        let existing_patches = storage.list_patches()?;
        let patch_engine = PatchEngine::new(existing_patches);
        let hook_registry = HookRegistry::new();
        hook_registry.register_for_game(keyhold::GAME_ID, KeyholdGame::hooks());
        for hook in storage.list_hooks()? {
            let game = hook.game_id.clone().unwrap_or_default();
            if !game.is_empty() {
                hook_registry.register_for_game(&game, vec![hook]);
            }
        }

        let (live_tx, _) = broadcast::channel(512);
        let (replay_tx, _) = broadcast::channel(128);
        let replay_manager = ReplayManager::new(
            storage.clone(),
            patch_engine.clone(),
            live_tx.clone(),
            replay_tx.clone(),
        );
        let plugin_host = PluginHost::new(config.plugin_paths)?;

        let (adapter_handle, adapter_status) = if config.adapter_addr.trim().is_empty() {
            (None, (String::new(), false, None))
        } else {
            let ctx = AdapterServerContext {
                storage: storage.clone(),
                patch_engine: patch_engine.clone(),
                hook_registry: hook_registry.clone(),
                live_tx: live_tx.clone(),
            };
            match start_tcp_server(&config.adapter_addr, ctx).await {
                Ok(h) => {
                    let addr = h.local_addr.to_string();
                    (Some(h), (addr, true, None))
                }
                Err(e) => {
                    tracing::warn!("adapter TCP bind failed on {}: {e}", config.adapter_addr);
                    (
                        None,
                        (config.adapter_addr.clone(), false, Some(e.to_string())),
                    )
                }
            }
        };

        let engine = Arc::new(Self {
            storage,
            db_path_label,
            patch_engine,
            hook_registry,
            replay_manager,
            plugin_host: Mutex::new(plugin_host),
            live_tx,
            replay_tx,
            demo: Mutex::new(None),
            adapter_handle: Mutex::new(adapter_handle),
            adapter_status: RwLock::new(adapter_status),
        });

        Ok(engine)
    }

    pub fn storage(&self) -> &Storage {
        &self.storage
    }

    pub fn patch_engine(&self) -> &PatchEngine {
        &self.patch_engine
    }

    pub fn hook_registry(&self) -> &HookRegistry {
        &self.hook_registry
    }

    pub fn subscribe_live(&self) -> broadcast::Receiver<LiveEventNotice> {
        self.live_tx.subscribe()
    }

    pub fn subscribe_replay(&self) -> broadcast::Receiver<ReplayState> {
        self.replay_tx.subscribe()
    }

    pub fn live_sender(&self) -> broadcast::Sender<LiveEventNotice> {
        self.live_tx.clone()
    }

    pub async fn status(&self) -> EngineStatus {
        let (addr, bound, err) = self
            .adapter_status
            .read()
            .expect("adapter status lock")
            .clone();
        let remote_sessions = self
            .adapter_handle
            .lock()
            .await
            .as_ref()
            .map(|h| h.active_sessions())
            .unwrap_or(0);
        let active_recording_id = self
            .demo
            .lock()
            .await
            .as_ref()
            .and_then(|d| d.handle.as_ref().map(|h| h.recording_id().to_string()));
        EngineStatus {
            version: env!("CARGO_PKG_VERSION").to_string(),
            db_path: self.db_path_label.clone(),
            adapter_addr: addr,
            adapter_bound: bound,
            adapter_error: err,
            live_sessions: remote_sessions + usize::from(active_recording_id.is_some()),
            active_recording_id,
        }
    }

    pub async fn shutdown(&self) {
        self.replay_manager.stop().await;
        let _ = self.demo_end().await;
        if let Some(mut handle) = self.adapter_handle.lock().await.take() {
            handle.shutdown();
        }
    }

    // --- Demo session API ---

    pub async fn demo_start(
        &self,
        seed: u64,
        record: bool,
        name: Option<String>,
    ) -> Result<DemoSessionInfo> {
        // Finish any previous session cleanly
        let _ = self.demo_end().await;

        let game = KeyholdGame::new(seed);
        let state = game.state();
        let actions = game.available_actions();

        let handle = if record {
            let rec_name = name
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("Keyhold (seed {seed})"));
            Some(Recorder::start(
                self.storage.clone(),
                RecordingMeta {
                    id: None,
                    name: rec_name,
                    game_id: keyhold::GAME_ID.into(),
                    game_name: keyhold::GAME_NAME.into(),
                    adapter: "in-process".into(),
                    seed: Some(seed),
                    replay_of: None,
                    deterministic: true,
                },
                self.live_tx.clone(),
            )?)
        } else {
            None
        };
        let recording_id = handle.as_ref().map(|h| h.recording_id().to_string());

        *self.demo.lock().await = Some(ActiveDemo { seed, game, handle });

        Ok(DemoSessionInfo {
            active: true,
            seed,
            recording_id,
            state: Some(state),
            available_actions: actions,
        })
    }

    pub async fn demo_step(&self, command: &str) -> Result<DemoStepResult> {
        let mut guard = self.demo.lock().await;
        let Some(demo) = guard.as_mut() else {
            return Err(EngineError::NoDemoSession);
        };

        let (outcome, new_events, recording_id) = match &demo.handle {
            Some(handle) => {
                handle.record_input_sync(command)?;
                let mut instr = RecordedInstrumentation::new(
                    keyhold::GAME_ID,
                    handle.clone(),
                    Some(self.patch_engine.clone()),
                );
                let outcome = demo.game.step(command, &mut instr);
                handle.flush().await?;
                (
                    outcome,
                    instr.collected,
                    Some(handle.recording_id().to_string()),
                )
            }
            None => {
                let mut instr = NullInstrumentation::new();
                let outcome = demo.game.step(command, &mut instr);
                (outcome, Vec::new(), None)
            }
        };

        Ok(DemoStepResult {
            message: outcome.message,
            state: outcome.state,
            available_actions: demo.game.available_actions(),
            new_events,
            recording_id,
        })
    }

    pub async fn demo_state(&self) -> DemoSessionInfo {
        let guard = self.demo.lock().await;
        match guard.as_ref() {
            Some(demo) => DemoSessionInfo {
                active: true,
                seed: demo.seed,
                recording_id: demo.handle.as_ref().map(|h| h.recording_id().to_string()),
                state: Some(demo.game.state()),
                available_actions: demo.game.available_actions(),
            },
            None => DemoSessionInfo {
                active: false,
                seed: 0,
                recording_id: None,
                state: None,
                available_actions: Vec::new(),
            },
        }
    }

    pub async fn demo_end(&self) -> Result<Option<Recording>> {
        let existing = self.demo.lock().await.take();
        if let Some(demo) = existing
            && let Some(handle) = demo.handle
        {
            let rec = handle.finish().await?;
            return Ok(Some(rec));
        }
        Ok(None)
    }

    // --- Recordings / Timeline / Inspector ---

    pub fn list_recordings(&self) -> Result<Vec<Recording>> {
        Ok(self.storage.list_recordings()?)
    }

    pub fn get_recording(&self, id: &str) -> Result<Recording> {
        Ok(self.storage.get_recording(id)?)
    }

    pub fn rename_recording(&self, id: &str, name: &str) -> Result<()> {
        Ok(self.storage.rename_recording(id, name)?)
    }

    pub fn delete_recording(&self, id: &str) -> Result<()> {
        Ok(self.storage.delete_recording(id)?)
    }

    pub fn export_recording(&self, id: &str) -> Result<RecordingBundle> {
        Ok(self.storage.export_recording(id)?)
    }

    pub fn import_recording(&self, bundle: RecordingBundle) -> Result<RecordingId> {
        Ok(self.storage.import_recording(bundle)?)
    }

    pub fn query_events(&self, recording_id: &str, filter: &EventFilter) -> Result<TimelinePage> {
        Ok(query_events(&self.storage, recording_id, filter)?)
    }

    pub fn get_event(&self, recording_id: &str, seq: u64) -> Result<Event> {
        Ok(self.storage.get_event(recording_id, seq)?)
    }

    pub fn related_events(&self, recording_id: &str, seq: u64) -> Result<RelatedEvents> {
        Ok(related(&self.storage, recording_id, seq)?)
    }

    pub fn behavior_graph(
        &self,
        recording_id: &str,
        root_or_interaction: Option<u64>,
    ) -> Result<BehaviorGraph> {
        let events = self.storage.list_events(recording_id)?;
        Ok(build_graph(&events, root_or_interaction))
    }

    pub fn list_snapshots(&self, recording_id: &str) -> Result<Vec<Snapshot>> {
        Ok(self.storage.list_snapshots(recording_id)?)
    }

    pub fn get_snapshot(&self, recording_id: &str, seq: u64) -> Result<Snapshot> {
        Ok(self.storage.get_snapshot(recording_id, seq)?)
    }

    pub fn diff_snapshots(
        &self,
        recording_id: &str,
        seq_a: u64,
        seq_b: u64,
    ) -> Result<Vec<StateChange>> {
        let a = self.storage.get_snapshot(recording_id, seq_a)?;
        let b = self.storage.get_snapshot(recording_id, seq_b)?;
        Ok(diff(&a.state, &b.state))
    }

    pub fn list_annotations(&self, recording_id: &str) -> Result<Vec<StoredAnnotation>> {
        Ok(self.storage.list_annotations(recording_id)?)
    }

    // --- Patches & Hooks ---

    pub fn list_hooks(&self) -> Vec<HookSpec> {
        self.hook_registry.list()
    }

    pub fn list_patches(&self) -> Result<Vec<PatchRule>> {
        Ok(self.storage.list_patches()?)
    }

    pub fn validate_patch(&self, rule: &PatchRule) -> Vec<String> {
        validate_patch(rule, &self.hook_registry)
    }

    pub fn save_patch(&self, mut rule: PatchRule) -> Result<PatchRule> {
        if rule.id.trim().is_empty() {
            rule.id = uuid::Uuid::new_v4().to_string();
        }
        let errors = validate_patch(&rule, &self.hook_registry);
        if !errors.is_empty() {
            return Err(EngineError::Validation(errors.join("; ")));
        }
        self.storage.save_patch(&rule)?;
        self.patch_engine.upsert_rule(rule.clone());
        Ok(rule)
    }

    pub fn set_patch_enabled(&self, id: &str, enabled: bool) -> Result<PatchRule> {
        let updated = self.storage.set_patch_enabled(id, enabled)?;
        self.patch_engine.set_enabled(id, enabled);
        Ok(updated)
    }

    pub fn delete_patch(&self, id: &str) -> Result<()> {
        self.storage.delete_patch(id)?;
        self.patch_engine.remove_rule(id);
        Ok(())
    }

    pub fn import_patches(&self, json_str: &str) -> Result<Vec<PatchRule>> {
        let rules = parse_patch_file(json_str)?;
        let mut saved = Vec::with_capacity(rules.len());
        for mut rule in rules {
            if rule.id.trim().is_empty() {
                rule.id = uuid::Uuid::new_v4().to_string();
            }
            if self
                .hook_registry
                .get(&rule.target.game, &rule.target.hook)
                .is_some()
            {
                saved.push(self.save_patch(rule)?);
            } else {
                if rule.name.trim().is_empty()
                    || rule.target.game.trim().is_empty()
                    || rule.target.hook.trim().is_empty()
                {
                    return Err(EngineError::Validation(
                        "patch name, target game, and target hook cannot be empty".into(),
                    ));
                }
                self.storage.save_patch(&rule)?;
                self.patch_engine.upsert_rule(rule.clone());
                saved.push(rule);
            }
        }
        Ok(saved)
    }

    pub fn export_patches(&self) -> Result<String> {
        let rules = self.storage.list_patches()?;
        Ok(export_patches_json(&rules)?)
    }

    pub fn list_patch_applications(&self, limit: usize) -> Result<Vec<PatchApplicationRecord>> {
        Ok(self.storage.list_patch_applications(limit)?)
    }

    // --- Replay ---

    pub async fn replay_start(
        &self,
        recording_id: String,
        mode: ReplayMode,
        patch_set: PatchSetOption,
        speed: f64,
        auto_play: bool,
    ) -> Result<ReplayState> {
        Ok(self
            .replay_manager
            .start(StartReplayRequest {
                recording_id,
                mode,
                patch_set,
                speed,
                auto_play,
            })
            .await?)
    }

    pub async fn replay_pause(&self) -> Result<ReplayState> {
        Ok(self.replay_manager.pause().await?)
    }

    pub async fn replay_resume(&self) -> Result<ReplayState> {
        Ok(self.replay_manager.resume().await?)
    }

    pub async fn replay_step(&self) -> Result<ReplayState> {
        Ok(self.replay_manager.step().await?)
    }

    pub async fn replay_set_speed(&self, speed: f64) -> Result<ReplayState> {
        Ok(self.replay_manager.set_speed(speed).await?)
    }

    pub async fn replay_seek_checkpoint(&self, seq: u64) -> Result<ReplayState> {
        Ok(self.replay_manager.seek_checkpoint(seq).await?)
    }

    pub async fn replay_stop(&self) {
        self.replay_manager.stop().await;
    }

    pub fn replay_state(&self) -> ReplayState {
        self.replay_manager.state()
    }

    pub async fn replay_reexecute_immediate(
        &self,
        recording_id: &str,
        patch_set: PatchSetOption,
    ) -> Result<(RecordingId, Option<Divergence>)> {
        Ok(self
            .replay_manager
            .reexecute_immediate(recording_id, patch_set)
            .await?)
    }

    // --- Plugins ---

    pub async fn list_plugins(&self) -> Vec<DiscoveredPlugin> {
        self.plugin_host.lock().await.list()
    }

    pub async fn reload_plugins(&self) -> Vec<DiscoveredPlugin> {
        self.plugin_host.lock().await.reload()
    }

    pub async fn run_plugin(&self, plugin_id: &str, recording_id: &str) -> Result<PluginRunReport> {
        let events = self.storage.list_events(recording_id)?;
        let report = self.plugin_host.lock().await.run_loaded(plugin_id, &events);
        if report.ok {
            let stored: Vec<StoredAnnotation> = report
                .annotations
                .iter()
                .map(|a| StoredAnnotation {
                    recording_id: recording_id.to_string(),
                    seq: a.seq,
                    plugin_id: plugin_id.to_string(),
                    severity: a.severity,
                    message: a.message.clone(),
                })
                .collect();
            self.storage
                .replace_annotations(recording_id, plugin_id, &stored)?;
        }
        Ok(report)
    }
}
