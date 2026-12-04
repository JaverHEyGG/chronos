use std::path::PathBuf;
use std::sync::Arc;

use chronos_core::{
    DEFAULT_ADAPTER_ADDR, DemoSessionInfo, DemoStepResult, Engine, EngineConfig, EngineStatus,
};
use chronos_inspector::{BehaviorGraph, StateChange};
use chronos_plugin::{DiscoveredPlugin, PluginRunReport};
use chronos_protocol::{
    Event, HookSpec, PatchApplicationRecord, PatchRule, Recording, RecordingBundle, RecordingId,
    Snapshot, StoredAnnotation,
};
use chronos_replay::{PatchSetOption, ReplayMode, ReplayState};
use chronos_timeline::{EventFilter, RelatedEvents, TimelinePage};
use tauri::{Emitter, Manager, State};

struct AppState {
    engine: Arc<Engine>,
}

fn map_err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[tauri::command]
async fn engine_status(state: State<'_, AppState>) -> Result<EngineStatus, String> {
    Ok(state.engine.status().await)
}

#[tauri::command]
fn recordings_list(state: State<'_, AppState>) -> Result<Vec<Recording>, String> {
    state.engine.list_recordings().map_err(map_err)
}

#[tauri::command]
fn recording_get(state: State<'_, AppState>, id: String) -> Result<Recording, String> {
    state.engine.get_recording(&id).map_err(map_err)
}

#[tauri::command]
fn recording_rename(state: State<'_, AppState>, id: String, name: String) -> Result<(), String> {
    state.engine.rename_recording(&id, &name).map_err(map_err)
}

#[tauri::command]
fn recording_delete(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.engine.delete_recording(&id).map_err(map_err)
}

#[tauri::command]
fn recording_export_file(
    state: State<'_, AppState>,
    id: String,
    path: String,
) -> Result<(), String> {
    let bundle = state.engine.export_recording(&id).map_err(map_err)?;
    let json = serde_json::to_string_pretty(&bundle).map_err(map_err)?;
    std::fs::write(path, json).map_err(map_err)
}

#[tauri::command]
fn recording_import_file(state: State<'_, AppState>, path: String) -> Result<RecordingId, String> {
    let raw = std::fs::read_to_string(path).map_err(map_err)?;
    let bundle: RecordingBundle = serde_json::from_str(&raw).map_err(map_err)?;
    state.engine.import_recording(bundle).map_err(map_err)
}

#[tauri::command]
fn events_query(
    state: State<'_, AppState>,
    recording_id: String,
    filter: EventFilter,
) -> Result<TimelinePage, String> {
    state
        .engine
        .query_events(&recording_id, &filter)
        .map_err(map_err)
}

#[tauri::command]
fn event_get(state: State<'_, AppState>, recording_id: String, seq: u64) -> Result<Event, String> {
    state.engine.get_event(&recording_id, seq).map_err(map_err)
}

#[tauri::command]
fn events_related(
    state: State<'_, AppState>,
    recording_id: String,
    seq: u64,
) -> Result<RelatedEvents, String> {
    state
        .engine
        .related_events(&recording_id, seq)
        .map_err(map_err)
}

#[tauri::command]
fn behavior_graph(
    state: State<'_, AppState>,
    recording_id: String,
    root_or_interaction: Option<u64>,
) -> Result<BehaviorGraph, String> {
    state
        .engine
        .behavior_graph(&recording_id, root_or_interaction)
        .map_err(map_err)
}

#[tauri::command]
fn snapshots_list(
    state: State<'_, AppState>,
    recording_id: String,
) -> Result<Vec<Snapshot>, String> {
    state.engine.list_snapshots(&recording_id).map_err(map_err)
}

#[tauri::command]
fn snapshot_get(
    state: State<'_, AppState>,
    recording_id: String,
    seq: u64,
) -> Result<Snapshot, String> {
    state
        .engine
        .get_snapshot(&recording_id, seq)
        .map_err(map_err)
}

#[tauri::command]
fn snapshots_diff(
    state: State<'_, AppState>,
    recording_id: String,
    seq_a: u64,
    seq_b: u64,
) -> Result<Vec<StateChange>, String> {
    state
        .engine
        .diff_snapshots(&recording_id, seq_a, seq_b)
        .map_err(map_err)
}

#[tauri::command]
async fn demo_start(
    state: State<'_, AppState>,
    seed: u64,
    record: bool,
    name: Option<String>,
) -> Result<DemoSessionInfo, String> {
    state
        .engine
        .demo_start(seed, record, name)
        .await
        .map_err(map_err)
}

#[tauri::command]
async fn demo_step(state: State<'_, AppState>, command: String) -> Result<DemoStepResult, String> {
    state.engine.demo_step(&command).await.map_err(map_err)
}

#[tauri::command]
async fn demo_state(state: State<'_, AppState>) -> Result<DemoSessionInfo, String> {
    Ok(state.engine.demo_state().await)
}

#[tauri::command]
async fn demo_end(state: State<'_, AppState>) -> Result<Option<Recording>, String> {
    state.engine.demo_end().await.map_err(map_err)
}

#[tauri::command]
async fn replay_start(
    state: State<'_, AppState>,
    recording_id: String,
    mode: ReplayMode,
    patch_set: PatchSetOption,
    speed: f64,
    auto_play: bool,
) -> Result<ReplayState, String> {
    state
        .engine
        .replay_start(recording_id, mode, patch_set, speed, auto_play)
        .await
        .map_err(map_err)
}

#[tauri::command]
async fn replay_pause(state: State<'_, AppState>) -> Result<ReplayState, String> {
    state.engine.replay_pause().await.map_err(map_err)
}

#[tauri::command]
async fn replay_resume(state: State<'_, AppState>) -> Result<ReplayState, String> {
    state.engine.replay_resume().await.map_err(map_err)
}

#[tauri::command]
async fn replay_step(state: State<'_, AppState>) -> Result<ReplayState, String> {
    state.engine.replay_step().await.map_err(map_err)
}

#[tauri::command]
async fn replay_set_speed(state: State<'_, AppState>, speed: f64) -> Result<ReplayState, String> {
    state.engine.replay_set_speed(speed).await.map_err(map_err)
}

#[tauri::command]
async fn replay_seek_checkpoint(
    state: State<'_, AppState>,
    seq: u64,
) -> Result<ReplayState, String> {
    state
        .engine
        .replay_seek_checkpoint(seq)
        .await
        .map_err(map_err)
}

#[tauri::command]
async fn replay_stop(state: State<'_, AppState>) -> Result<(), String> {
    state.engine.replay_stop().await;
    Ok(())
}

#[tauri::command]
fn replay_state(state: State<'_, AppState>) -> ReplayState {
    state.engine.replay_state()
}

#[tauri::command]
fn hooks_list(state: State<'_, AppState>) -> Vec<HookSpec> {
    state.engine.list_hooks()
}

#[tauri::command]
fn patches_list(state: State<'_, AppState>) -> Result<Vec<PatchRule>, String> {
    state.engine.list_patches().map_err(map_err)
}

#[tauri::command]
fn patch_validate(state: State<'_, AppState>, rule: PatchRule) -> Vec<String> {
    state.engine.validate_patch(&rule)
}

#[tauri::command]
fn patch_save(state: State<'_, AppState>, rule: PatchRule) -> Result<PatchRule, String> {
    state.engine.save_patch(rule).map_err(map_err)
}

#[tauri::command]
fn patch_set_enabled(
    state: State<'_, AppState>,
    id: String,
    enabled: bool,
) -> Result<PatchRule, String> {
    state
        .engine
        .set_patch_enabled(&id, enabled)
        .map_err(map_err)
}

#[tauri::command]
fn patch_delete(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.engine.delete_patch(&id).map_err(map_err)
}

#[tauri::command]
fn patches_import_file(state: State<'_, AppState>, path: String) -> Result<Vec<PatchRule>, String> {
    let raw = std::fs::read_to_string(path).map_err(map_err)?;
    state.engine.import_patches(&raw).map_err(map_err)
}

#[tauri::command]
fn patches_export_file(state: State<'_, AppState>, path: String) -> Result<(), String> {
    let json = state.engine.export_patches().map_err(map_err)?;
    std::fs::write(path, json).map_err(map_err)
}

#[tauri::command]
fn patch_applications(
    state: State<'_, AppState>,
    limit: Option<usize>,
) -> Result<Vec<PatchApplicationRecord>, String> {
    state
        .engine
        .list_patch_applications(limit.unwrap_or(200))
        .map_err(map_err)
}

#[tauri::command]
async fn plugins_list(state: State<'_, AppState>) -> Result<Vec<DiscoveredPlugin>, String> {
    Ok(state.engine.list_plugins().await)
}

#[tauri::command]
async fn plugins_reload(state: State<'_, AppState>) -> Result<Vec<DiscoveredPlugin>, String> {
    Ok(state.engine.reload_plugins().await)
}

#[tauri::command]
async fn plugin_run(
    state: State<'_, AppState>,
    plugin_id: String,
    recording_id: String,
) -> Result<PluginRunReport, String> {
    state
        .engine
        .run_plugin(&plugin_id, &recording_id)
        .await
        .map_err(map_err)
}

#[tauri::command]
fn annotations_list(
    state: State<'_, AppState>,
    recording_id: String,
) -> Result<Vec<StoredAnnotation>, String> {
    state
        .engine
        .list_annotations(&recording_id)
        .map_err(map_err)
}

pub fn run() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .try_init();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let app_data = app.path().app_data_dir()?;
            std::fs::create_dir_all(&app_data)?;
            let db_path = app_data.join("chronos.db");

            let mut plugin_paths = vec![app_data.join("plugins")];
            if let Ok(res_dir) = app.path().resource_dir() {
                plugin_paths.push(res_dir.join("plugins"));
            }
            // Also check repo plugins/dist during development
            let dev_dist = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/dist");
            if dev_dist.is_dir() {
                plugin_paths.push(dev_dist);
            }

            let engine = tauri::async_runtime::block_on(Engine::start(EngineConfig {
                db_path: Some(db_path),
                adapter_addr: DEFAULT_ADAPTER_ADDR.into(),
                plugin_paths,
            }))?;

            // Forward live events & replay state to frontend
            let mut live_rx = engine.subscribe_live();
            let app_handle_live = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    match live_rx.recv().await {
                        Ok(notice) => {
                            let _ = app_handle_live.emit("chronos://live-event", &notice);
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(_) => break,
                    }
                }
            });

            let mut replay_rx = engine.subscribe_replay();
            let app_handle_replay = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    match replay_rx.recv().await {
                        Ok(st) => {
                            let _ = app_handle_replay.emit("chronos://replay", &st);
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(_) => break,
                    }
                }
            });

            let engine_status_clone = engine.clone();
            let app_handle_status = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let mut ticker = tokio::time::interval(std::time::Duration::from_secs(2));
                loop {
                    ticker.tick().await;
                    let st = engine_status_clone.status().await;
                    let _ = app_handle_status.emit("chronos://status", &st);
                }
            });

            app.manage(AppState { engine });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            engine_status,
            recordings_list,
            recording_get,
            recording_rename,
            recording_delete,
            recording_export_file,
            recording_import_file,
            events_query,
            event_get,
            events_related,
            behavior_graph,
            snapshots_list,
            snapshot_get,
            snapshots_diff,
            demo_start,
            demo_step,
            demo_state,
            demo_end,
            replay_start,
            replay_pause,
            replay_resume,
            replay_step,
            replay_set_speed,
            replay_seek_checkpoint,
            replay_stop,
            replay_state,
            hooks_list,
            patches_list,
            patch_validate,
            patch_save,
            patch_set_enabled,
            patch_delete,
            patches_import_file,
            patches_export_file,
            patch_applications,
            plugins_list,
            plugins_reload,
            plugin_run,
            annotations_list,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Chronos desktop");
}
