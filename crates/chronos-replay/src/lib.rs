use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use chronos_patch::PatchEngine;
use chronos_protocol::{Event, EventDraft, EventKind, RecordingId};
use chronos_recorder::{LiveEventNotice, Recorder, RecorderError, RecordingHandle, RecordingMeta};
use chronos_storage::{Storage, StorageError};
use keyhold::{Game as KeyholdGame, Instrumentation};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use thiserror::Error;
use tokio::sync::{broadcast, mpsc, oneshot};

#[derive(Debug, Error)]
pub enum ReplayError {
    #[error("storage error: {0}")]
    Storage(#[from] StorageError),
    #[error("recorder error: {0}")]
    Recorder(#[from] RecorderError),
    #[error("recording is not deterministic or missing seed")]
    NotDeterministic,
    #[error("unsupported game for re-execution: {0}")]
    UnsupportedGame(String),
    #[error("invalid speed {0}; allowed: 0.25, 0.5, 1, 2, 4, 8")]
    InvalidSpeed(f64),
    #[error("no active replay session")]
    NoSession,
}

pub type Result<T> = std::result::Result<T, ReplayError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplayMode {
    Playback,
    ReExecution,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PatchSetOption {
    Original,
    Current,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventSummary {
    pub seq: u64,
    pub kind: EventKind,
    pub name: String,
    pub params: Map<String, Value>,
    pub result: Option<Value>,
}

impl From<&Event> for EventSummary {
    fn from(e: &Event) -> Self {
        Self {
            seq: e.seq,
            kind: e.kind,
            name: e.name.clone(),
            params: e.params.clone(),
            result: e.result.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Divergence {
    pub first_seq: u64,
    pub expected: Option<EventSummary>,
    pub actual: Option<EventSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplayState {
    pub active: bool,
    pub mode: ReplayMode,
    pub recording_id: RecordingId,
    pub target_recording_id: Option<RecordingId>,
    pub cursor: usize,
    pub total: usize,
    pub playing: bool,
    pub finished: bool,
    pub speed: f64,
    pub current_event: Option<Event>,
    pub divergence: Option<Divergence>,
}

impl Default for ReplayState {
    fn default() -> Self {
        Self {
            active: false,
            mode: ReplayMode::Playback,
            recording_id: String::new(),
            target_recording_id: None,
            cursor: 0,
            total: 0,
            playing: false,
            finished: false,
            speed: 1.0,
            current_event: None,
            divergence: None,
        }
    }
}

pub trait Replayable: Send {
    fn step(&mut self, input: &str, instr: &mut dyn Instrumentation);
}

impl Replayable for KeyholdGame {
    fn step(&mut self, input: &str, instr: &mut dyn Instrumentation) {
        Game_step_adapter(self, input, instr);
    }
}

#[allow(non_snake_case)]
fn Game_step_adapter(game: &mut KeyholdGame, input: &str, instr: &mut dyn Instrumentation) {
    let _ = game.step(input, instr);
}

pub type GameFactory = Arc<dyn Fn(u64) -> Box<dyn Replayable> + Send + Sync>;

/// Bridge between synchronous game `Instrumentation` and `RecordingHandle` + `PatchEngine`.
pub struct RecordedInstrumentation {
    pub game_id: String,
    pub handle: RecordingHandle,
    pub patch_engine: Option<PatchEngine>,
    pub collected: Vec<Event>,
}

impl RecordedInstrumentation {
    pub fn new(
        game_id: impl Into<String>,
        handle: RecordingHandle,
        patch_engine: Option<PatchEngine>,
    ) -> Self {
        Self {
            game_id: game_id.into(),
            handle,
            patch_engine,
            collected: Vec::new(),
        }
    }
}

impl Instrumentation for RecordedInstrumentation {
    fn event(&mut self, ev: EventDraft) -> u64 {
        let recorded = self
            .handle
            .record_event_sync(ev)
            .expect("recorder channel open");
        let seq = recorded.seq;
        self.collected.push(recorded);
        seq
    }

    fn snapshot(&mut self, after_ref: u64, label: &str, state: Value) {
        let _ = self.handle.record_snapshot_sync(after_ref, label, state);
    }

    fn decide(
        &mut self,
        parent_ref: Option<u64>,
        hook: &str,
        context: Map<String, Value>,
        default: Value,
    ) -> Value {
        let decision = match &self.patch_engine {
            Some(pe) => pe.evaluate(&self.game_id, hook, &context, default.clone()),
            None => chronos_protocol::Decision {
                value: default.clone(),
                applied: Vec::new(),
            },
        };

        let mut params = context;
        params.insert("default".into(), default);

        let dec_event = self
            .handle
            .record_event_sync(EventDraft {
                kind: EventKind::Decision,
                name: hook.to_string(),
                params,
                result: Some(decision.value.clone()),
                parent: parent_ref,
                interaction: None,
                source: Some(self.game_id.clone()),
            })
            .expect("recorder channel open");
        let dec_seq = dec_event.seq;
        self.collected.push(dec_event);

        for app in &decision.applied {
            let mut p = Map::new();
            p.insert("patch_id".into(), json!(app.patch_id));
            p.insert("patch_name".into(), json!(app.patch_name));
            p.insert("hook".into(), json!(hook));
            p.insert("before".into(), app.before.clone());
            p.insert("after".into(), app.after.clone());
            let pa_ev = self
                .handle
                .record_event_sync(EventDraft {
                    kind: EventKind::PatchApplied,
                    name: "patch.applied".into(),
                    params: p,
                    result: Some(app.after.clone()),
                    parent: Some(dec_seq),
                    interaction: None,
                    source: Some("chronos-patch".into()),
                })
                .expect("recorder channel open");
            self.collected.push(pa_ev);
        }

        decision.value
    }
}

#[derive(Debug, Clone)]
pub struct StartReplayRequest {
    pub recording_id: RecordingId,
    pub mode: ReplayMode,
    pub patch_set: PatchSetOption,
    pub speed: f64,
    pub auto_play: bool,
}

enum ControlCmd {
    Pause,
    Resume,
    Step,
    SetSpeed(f64),
    SeekCheckpoint(u64),
    Stop(oneshot::Sender<()>),
}

pub struct ReplayManager {
    storage: Storage,
    patch_engine: PatchEngine,
    live_tx: broadcast::Sender<LiveEventNotice>,
    replay_tx: broadcast::Sender<ReplayState>,
    factories: Arc<RwLock<HashMap<String, GameFactory>>>,
    state: Arc<RwLock<ReplayState>>,
    cmd_tx: Arc<tokio::sync::Mutex<Option<mpsc::UnboundedSender<ControlCmd>>>>,
}

impl ReplayManager {
    pub fn new(
        storage: Storage,
        patch_engine: PatchEngine,
        live_tx: broadcast::Sender<LiveEventNotice>,
        replay_tx: broadcast::Sender<ReplayState>,
    ) -> Self {
        let mut map: HashMap<String, GameFactory> = HashMap::new();
        map.insert(
            keyhold::GAME_ID.to_string(),
            Arc::new(|seed| Box::new(KeyholdGame::new(seed))),
        );
        Self {
            storage,
            patch_engine,
            live_tx,
            replay_tx,
            factories: Arc::new(RwLock::new(map)),
            state: Arc::new(RwLock::new(ReplayState::default())),
            cmd_tx: Arc::new(tokio::sync::Mutex::new(None)),
        }
    }

    pub fn register_game(&self, game_id: impl Into<String>, factory: GameFactory) {
        self.factories
            .write()
            .expect("factories lock")
            .insert(game_id.into(), factory);
    }

    pub fn state(&self) -> ReplayState {
        self.state.read().expect("replay state lock").clone()
    }

    pub async fn stop(&self) {
        let existing = self.cmd_tx.lock().await.take();
        if let Some(tx) = existing {
            let (ack_tx, ack_rx) = oneshot::channel();
            if tx.send(ControlCmd::Stop(ack_tx)).is_ok() {
                let _ = ack_rx.await;
            }
        }
        let mut st = self.state.write().expect("replay state lock");
        st.active = false;
        st.playing = false;
        let snap = st.clone();
        drop(st);
        let _ = self.replay_tx.send(snap);
    }

    pub async fn start(&self, req: StartReplayRequest) -> Result<ReplayState> {
        validate_speed(req.speed)?;
        self.stop().await;

        let recording = self.storage.get_recording(&req.recording_id)?;
        let source_events = self.storage.list_events(&req.recording_id)?;

        match req.mode {
            ReplayMode::Playback => {
                let (tx, rx) = mpsc::unbounded_channel();
                *self.cmd_tx.lock().await = Some(tx);

                let init = ReplayState {
                    active: true,
                    mode: ReplayMode::Playback,
                    recording_id: req.recording_id,
                    target_recording_id: None,
                    cursor: 0,
                    total: source_events.len(),
                    playing: req.auto_play,
                    finished: source_events.is_empty(),
                    speed: req.speed,
                    current_event: None,
                    divergence: None,
                };
                *self.state.write().expect("replay state lock") = init.clone();
                let _ = self.replay_tx.send(init.clone());

                tokio::spawn(run_playback_loop(
                    source_events,
                    req.speed,
                    req.auto_play,
                    rx,
                    self.state.clone(),
                    self.replay_tx.clone(),
                ));
                Ok(init)
            }
            ReplayMode::ReExecution => {
                if !recording.deterministic {
                    return Err(ReplayError::NotDeterministic);
                }
                let seed = recording.seed.ok_or(ReplayError::NotDeterministic)?;
                let factory = self
                    .factories
                    .read()
                    .expect("factories lock")
                    .get(&recording.game_id)
                    .cloned()
                    .ok_or_else(|| ReplayError::UnsupportedGame(recording.game_id.clone()))?;

                let patch_label = match req.patch_set {
                    PatchSetOption::Original => "original",
                    PatchSetOption::Current => "current",
                };
                let handle = Recorder::start(
                    self.storage.clone(),
                    RecordingMeta {
                        id: None,
                        name: format!("Replay of {} ({})", recording.name, patch_label),
                        game_id: recording.game_id.clone(),
                        game_name: recording.game_name.clone(),
                        adapter: "replay-engine".into(),
                        seed: Some(seed),
                        replay_of: Some(recording.id.clone()),
                        deterministic: true,
                    },
                    self.live_tx.clone(),
                )?;
                let target_id = handle.recording_id().to_string();

                let (tx, rx) = mpsc::unbounded_channel();
                *self.cmd_tx.lock().await = Some(tx);

                let total_inputs = recording.inputs.len();
                let init = ReplayState {
                    active: true,
                    mode: ReplayMode::ReExecution,
                    recording_id: req.recording_id,
                    target_recording_id: Some(target_id),
                    cursor: 0,
                    total: total_inputs,
                    playing: req.auto_play,
                    finished: total_inputs == 0,
                    speed: req.speed,
                    current_event: None,
                    divergence: None,
                };
                *self.state.write().expect("replay state lock") = init.clone();
                let _ = self.replay_tx.send(init.clone());

                let game = factory(seed);
                let pe = match req.patch_set {
                    PatchSetOption::Original => None,
                    PatchSetOption::Current => Some(self.patch_engine.clone()),
                };

                tokio::spawn(run_reexec_loop(
                    recording.game_id,
                    recording.inputs,
                    source_events,
                    game,
                    handle,
                    pe,
                    req.speed,
                    req.auto_play,
                    rx,
                    self.state.clone(),
                    self.replay_tx.clone(),
                ));
                Ok(init)
            }
        }
    }

    pub async fn pause(&self) -> Result<ReplayState> {
        self.send_cmd(ControlCmd::Pause).await?;
        Ok(self.state())
    }

    pub async fn resume(&self) -> Result<ReplayState> {
        self.send_cmd(ControlCmd::Resume).await?;
        Ok(self.state())
    }

    pub async fn step(&self) -> Result<ReplayState> {
        self.send_cmd(ControlCmd::Step).await?;
        tokio::task::yield_now().await;
        Ok(self.state())
    }

    pub async fn set_speed(&self, speed: f64) -> Result<ReplayState> {
        validate_speed(speed)?;
        self.send_cmd(ControlCmd::SetSpeed(speed)).await?;
        Ok(self.state())
    }

    pub async fn seek_checkpoint(&self, seq: u64) -> Result<ReplayState> {
        self.send_cmd(ControlCmd::SeekCheckpoint(seq)).await?;
        tokio::task::yield_now().await;
        Ok(self.state())
    }

    async fn send_cmd(&self, cmd: ControlCmd) -> Result<()> {
        let guard = self.cmd_tx.lock().await;
        let Some(ref tx) = *guard else {
            return Err(ReplayError::NoSession);
        };
        tx.send(cmd).map_err(|_| ReplayError::NoSession)
    }

    /// Synchronous/immediate re-execution for CLI and tests.
    pub async fn reexecute_immediate(
        &self,
        recording_id: &str,
        patch_set: PatchSetOption,
    ) -> Result<(RecordingId, Option<Divergence>)> {
        let recording = self.storage.get_recording(recording_id)?;
        if !recording.deterministic {
            return Err(ReplayError::NotDeterministic);
        }
        let seed = recording.seed.ok_or(ReplayError::NotDeterministic)?;
        let factory = self
            .factories
            .read()
            .expect("factories lock")
            .get(&recording.game_id)
            .cloned()
            .ok_or_else(|| ReplayError::UnsupportedGame(recording.game_id.clone()))?;

        let source_events = self.storage.list_events(recording_id)?;
        let patch_label = match patch_set {
            PatchSetOption::Original => "original",
            PatchSetOption::Current => "current",
        };
        let handle = Recorder::start(
            self.storage.clone(),
            RecordingMeta {
                id: None,
                name: format!("Replay of {} ({})", recording.name, patch_label),
                game_id: recording.game_id.clone(),
                game_name: recording.game_name.clone(),
                adapter: "replay-engine".into(),
                seed: Some(seed),
                replay_of: Some(recording.id.clone()),
                deterministic: true,
            },
            self.live_tx.clone(),
        )?;
        let target_id = handle.recording_id().to_string();
        let pe = match patch_set {
            PatchSetOption::Original => None,
            PatchSetOption::Current => Some(self.patch_engine.clone()),
        };

        let mut game = factory(seed);
        let mut instr = RecordedInstrumentation::new(&recording.game_id, handle.clone(), pe);
        for input in &recording.inputs {
            handle.record_input_sync(input.clone())?;
            game.step(input, &mut instr);
        }
        handle.finish().await?;

        let divergence = find_first_divergence(&source_events, &instr.collected);
        Ok((target_id, divergence))
    }
}

fn validate_speed(speed: f64) -> Result<()> {
    const ALLOWED: [f64; 6] = [0.25, 0.5, 1.0, 2.0, 4.0, 8.0];
    if ALLOWED.iter().any(|&s| (s - speed).abs() < 1e-6) {
        Ok(())
    } else {
        Err(ReplayError::InvalidSpeed(speed))
    }
}

async fn run_playback_loop(
    events: Vec<Event>,
    mut speed: f64,
    mut playing: bool,
    mut rx: mpsc::UnboundedReceiver<ControlCmd>,
    state: Arc<RwLock<ReplayState>>,
    replay_tx: broadcast::Sender<ReplayState>,
) {
    let mut cursor = 0usize;
    let total = events.len();

    loop {
        if playing && cursor < total {
            let delay = if cursor == 0 {
                Duration::from_millis(0)
            } else {
                let delta_us = events[cursor]
                    .ts_us
                    .saturating_sub(events[cursor - 1].ts_us);
                let ms = ((delta_us as f64 / 1000.0) / speed).clamp(0.0, 1000.0) as u64;
                Duration::from_millis(ms.max(10))
            };

            tokio::select! {
                _ = tokio::time::sleep(delay) => {
                    let ev = events[cursor].clone();
                    cursor += 1;
                    let finished = cursor >= total;
                    if finished {
                        playing = false;
                    }
                    update_and_emit(&state, &replay_tx, |s| {
                        s.cursor = cursor;
                        s.playing = playing;
                        s.finished = finished;
                        s.speed = speed;
                        s.current_event = Some(ev);
                    });
                }
                cmd = rx.recv() => {
                    if !handle_playback_cmd(cmd, &events, &mut cursor, &mut playing, &mut speed, &state, &replay_tx) {
                        break;
                    }
                }
            }
        } else {
            let cmd = rx.recv().await;
            if !handle_playback_cmd(
                cmd,
                &events,
                &mut cursor,
                &mut playing,
                &mut speed,
                &state,
                &replay_tx,
            ) {
                break;
            }
        }
    }
}

fn handle_playback_cmd(
    cmd: Option<ControlCmd>,
    events: &[Event],
    cursor: &mut usize,
    playing: &mut bool,
    speed: &mut f64,
    state: &Arc<RwLock<ReplayState>>,
    replay_tx: &broadcast::Sender<ReplayState>,
) -> bool {
    let total = events.len();
    match cmd {
        Some(ControlCmd::Pause) => {
            *playing = false;
            update_and_emit(state, replay_tx, |s| s.playing = false);
            true
        }
        Some(ControlCmd::Resume) => {
            if *cursor < total {
                *playing = true;
                update_and_emit(state, replay_tx, |s| {
                    s.playing = true;
                    s.finished = false;
                });
            }
            true
        }
        Some(ControlCmd::Step) => {
            *playing = false;
            if *cursor < total {
                let ev = events[*cursor].clone();
                *cursor += 1;
                let finished = *cursor >= total;
                update_and_emit(state, replay_tx, |s| {
                    s.cursor = *cursor;
                    s.playing = false;
                    s.finished = finished;
                    s.current_event = Some(ev);
                });
            }
            true
        }
        Some(ControlCmd::SetSpeed(sp)) => {
            *speed = sp;
            update_and_emit(state, replay_tx, |s| s.speed = sp);
            true
        }
        Some(ControlCmd::SeekCheckpoint(seq)) => {
            if let Some(pos) = events.iter().position(|e| e.seq == seq) {
                *cursor = pos + 1;
                let ev = events[pos].clone();
                let finished = *cursor >= total;
                if finished {
                    *playing = false;
                }
                update_and_emit(state, replay_tx, |s| {
                    s.cursor = *cursor;
                    s.finished = finished;
                    s.playing = *playing;
                    s.current_event = Some(ev);
                });
            }
            true
        }
        Some(ControlCmd::Stop(ack)) => {
            let _ = ack.send(());
            false
        }
        None => false,
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_reexec_loop(
    game_id: String,
    inputs: Vec<String>,
    source_events: Vec<Event>,
    mut game: Box<dyn Replayable>,
    handle: RecordingHandle,
    patch_engine: Option<PatchEngine>,
    mut speed: f64,
    mut playing: bool,
    mut rx: mpsc::UnboundedReceiver<ControlCmd>,
    state: Arc<RwLock<ReplayState>>,
    replay_tx: broadcast::Sender<ReplayState>,
) {
    let mut cursor = 0usize;
    let total = inputs.len();
    let mut instr = RecordedInstrumentation::new(game_id, handle.clone(), patch_engine);
    let mut divergence: Option<Divergence> = None;

    if total == 0 {
        let _ = handle.finish().await;
        update_and_emit(&state, &replay_tx, |s| {
            s.playing = false;
            s.finished = true;
        });
    }

    loop {
        if playing && cursor < total {
            let ms = (250.0 / speed).clamp(10.0, 1000.0) as u64;
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_millis(ms)) => {
                    let inp = &inputs[cursor];
                    let _ = handle.record_input_sync(inp.clone());
                    game.step(inp, &mut instr);
                    cursor += 1;
                    if divergence.is_none() {
                        divergence = find_first_divergence(&source_events, &instr.collected);
                    }
                    let finished = cursor >= total;
                    if finished {
                        playing = false;
                        let _ = handle.finish().await;
                    }
                    let last_ev = instr.collected.last().cloned();
                    let div_clone = divergence.clone();
                    update_and_emit(&state, &replay_tx, |s| {
                        s.cursor = cursor;
                        s.playing = playing;
                        s.finished = finished;
                        s.speed = speed;
                        s.current_event = last_ev;
                        s.divergence = div_clone;
                    });
                }
                cmd = rx.recv() => {
                    match cmd {
                        Some(ControlCmd::Pause) => {
                            playing = false;
                            update_and_emit(&state, &replay_tx, |s| s.playing = false);
                        }
                        Some(ControlCmd::Resume) => {
                            if cursor < total {
                                playing = true;
                                update_and_emit(&state, &replay_tx, |s| s.playing = true);
                            }
                        }
                        Some(ControlCmd::Step) => {
                            playing = false;
                            if cursor < total {
                                let inp = &inputs[cursor];
                                let _ = handle.record_input_sync(inp.clone());
                                game.step(inp, &mut instr);
                                cursor += 1;
                                if divergence.is_none() {
                                    divergence = find_first_divergence(&source_events, &instr.collected);
                                }
                                let finished = cursor >= total;
                                if finished {
                                    let _ = handle.finish().await;
                                }
                                let last_ev = instr.collected.last().cloned();
                                let div_clone = divergence.clone();
                                update_and_emit(&state, &replay_tx, |s| {
                                    s.cursor = cursor;
                                    s.playing = false;
                                    s.finished = finished;
                                    s.current_event = last_ev;
                                    s.divergence = div_clone;
                                });
                            }
                        }
                        Some(ControlCmd::SetSpeed(sp)) => {
                            speed = sp;
                            update_and_emit(&state, &replay_tx, |s| s.speed = sp);
                        }
                        Some(ControlCmd::SeekCheckpoint(_)) => {}
                        Some(ControlCmd::Stop(ack)) => {
                            if cursor < total {
                                let _ = handle.abort().await;
                            } else {
                                let _ = handle.finish().await;
                            }
                            let _ = ack.send(());
                            break;
                        }
                        None => {
                            let _ = handle.abort().await;
                            break;
                        }
                    }
                }
            }
        } else {
            match rx.recv().await {
                Some(ControlCmd::Pause) => {
                    playing = false;
                    update_and_emit(&state, &replay_tx, |s| s.playing = false);
                }
                Some(ControlCmd::Resume) => {
                    if cursor < total {
                        playing = true;
                        update_and_emit(&state, &replay_tx, |s| s.playing = true);
                    }
                }
                Some(ControlCmd::Step) => {
                    playing = false;
                    if cursor < total {
                        let inp = &inputs[cursor];
                        let _ = handle.record_input_sync(inp.clone());
                        game.step(inp, &mut instr);
                        cursor += 1;
                        if divergence.is_none() {
                            divergence = find_first_divergence(&source_events, &instr.collected);
                        }
                        let finished = cursor >= total;
                        if finished {
                            let _ = handle.finish().await;
                        }
                        let last_ev = instr.collected.last().cloned();
                        let div_clone = divergence.clone();
                        update_and_emit(&state, &replay_tx, |s| {
                            s.cursor = cursor;
                            s.playing = false;
                            s.finished = finished;
                            s.current_event = last_ev;
                            s.divergence = div_clone;
                        });
                    }
                }
                Some(ControlCmd::SetSpeed(sp)) => {
                    speed = sp;
                    update_and_emit(&state, &replay_tx, |s| s.speed = sp);
                }
                Some(ControlCmd::SeekCheckpoint(_)) => {}
                Some(ControlCmd::Stop(ack)) => {
                    if cursor < total {
                        let _ = handle.abort().await;
                    } else {
                        let _ = handle.finish().await;
                    }
                    let _ = ack.send(());
                    break;
                }
                None => {
                    let _ = handle.abort().await;
                    break;
                }
            }
        }
    }
}

fn update_and_emit<F: FnOnce(&mut ReplayState)>(
    state: &Arc<RwLock<ReplayState>>,
    replay_tx: &broadcast::Sender<ReplayState>,
    f: F,
) {
    let mut guard = state.write().expect("replay state lock");
    f(&mut guard);
    let snap = guard.clone();
    drop(guard);
    let _ = replay_tx.send(snap);
}

pub fn find_first_divergence(expected: &[Event], actual: &[Event]) -> Option<Divergence> {
    let common = expected.len().min(actual.len());
    for idx in 0..common {
        let e = &expected[idx];
        let a = &actual[idx];
        if e.kind != a.kind || e.name != a.name || e.params != a.params || e.result != a.result {
            return Some(Divergence {
                first_seq: a.seq,
                expected: Some(EventSummary::from(e)),
                actual: Some(EventSummary::from(a)),
            });
        }
    }
    if actual.len() > expected.len() {
        let a = &actual[common];
        return Some(Divergence {
            first_seq: a.seq,
            expected: None,
            actual: Some(EventSummary::from(a)),
        });
    }
    None
}
