use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use chrono::Utc;
use chronos_protocol::{
    Event, EventDraft, EventKind, Recording, RecordingId, RecordingStatus, Snapshot,
};
use chronos_storage::{Storage, StorageError};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::{broadcast, mpsc, oneshot};

const BATCH_SIZE: usize = 50;
const FLUSH_INTERVAL: Duration = Duration::from_millis(100);

#[derive(Debug, Error)]
pub enum RecorderError {
    #[error("storage error: {0}")]
    Storage(#[from] StorageError),
    #[error("recorder task closed")]
    Closed,
}

pub type Result<T> = std::result::Result<T, RecorderError>;

#[derive(Debug, Clone)]
pub struct RecordingMeta {
    pub id: Option<RecordingId>,
    pub name: String,
    pub game_id: String,
    pub game_name: String,
    pub adapter: String,
    pub seed: Option<u64>,
    pub replay_of: Option<RecordingId>,
    pub deterministic: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveEventNotice {
    pub recording_id: RecordingId,
    pub event: Event,
}

enum RecorderMsg {
    Event(Event),
    Snapshot(Snapshot),
    Input(String),
    Flush(oneshot::Sender<()>),
    Finish {
        status: RecordingStatus,
        ack: oneshot::Sender<Result<Recording>>,
    },
}

#[derive(Clone)]
pub struct RecordingHandle {
    recording_id: RecordingId,
    default_source: String,
    started_at: Instant,
    next_seq: Arc<AtomicU64>,
    current_interaction: Arc<AtomicU64>,
    tx: mpsc::UnboundedSender<RecorderMsg>,
    live_tx: broadcast::Sender<LiveEventNotice>,
}

pub struct Recorder;

impl Recorder {
    pub fn start(
        storage: Storage,
        meta: RecordingMeta,
        live_tx: broadcast::Sender<LiveEventNotice>,
    ) -> Result<RecordingHandle> {
        let recording_id = meta
            .id
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let rec = Recording {
            id: recording_id.clone(),
            name: meta.name,
            game_id: meta.game_id.clone(),
            game_name: meta.game_name,
            adapter: meta.adapter,
            created_at: Utc::now().to_rfc3339(),
            ended_at: None,
            status: RecordingStatus::Recording,
            event_count: 0,
            seed: meta.seed,
            replay_of: meta.replay_of,
            deterministic: meta.deterministic,
            inputs: Vec::new(),
        };
        storage.create_recording(&rec)?;

        let (tx, rx) = mpsc::unbounded_channel();
        let handle = RecordingHandle {
            recording_id: recording_id.clone(),
            default_source: meta.game_id,
            started_at: Instant::now(),
            next_seq: Arc::new(AtomicU64::new(1)),
            current_interaction: Arc::new(AtomicU64::new(0)),
            tx,
            live_tx,
        };

        tokio::spawn(run_writer(storage, recording_id, rx));
        Ok(handle)
    }
}

impl RecordingHandle {
    pub fn recording_id(&self) -> &str {
        &self.recording_id
    }

    pub fn elapsed_us(&self) -> u64 {
        self.started_at.elapsed().as_micros() as u64
    }

    pub fn record_event_sync(&self, draft: EventDraft) -> Result<Event> {
        let seq = self.next_seq.fetch_add(1, Ordering::SeqCst);
        let ts_us = self.elapsed_us();
        let interaction = if draft.kind == EventKind::Input {
            self.current_interaction.store(seq, Ordering::SeqCst);
            Some(seq)
        } else if let Some(explicit) = draft.interaction {
            Some(explicit)
        } else {
            let cur = self.current_interaction.load(Ordering::SeqCst);
            if cur > 0 { Some(cur) } else { None }
        };

        let event = Event {
            recording_id: self.recording_id.clone(),
            seq,
            ts_us,
            kind: draft.kind,
            name: draft.name,
            params: draft.params,
            result: draft.result,
            parent: draft.parent,
            interaction,
            source: draft.source.unwrap_or_else(|| self.default_source.clone()),
        };

        self.tx
            .send(RecorderMsg::Event(event.clone()))
            .map_err(|_| RecorderError::Closed)?;

        let _ = self.live_tx.send(LiveEventNotice {
            recording_id: self.recording_id.clone(),
            event: event.clone(),
        });

        Ok(event)
    }

    pub async fn record_event(&self, draft: EventDraft) -> Result<Event> {
        self.record_event_sync(draft)
    }

    pub fn record_snapshot_sync(
        &self,
        seq: u64,
        label: impl Into<String>,
        state: serde_json::Value,
    ) -> Result<()> {
        let snap = Snapshot {
            recording_id: self.recording_id.clone(),
            seq,
            label: label.into(),
            state,
        };
        self.tx
            .send(RecorderMsg::Snapshot(snap))
            .map_err(|_| RecorderError::Closed)?;
        Ok(())
    }

    pub async fn record_snapshot(
        &self,
        seq: u64,
        label: impl Into<String>,
        state: serde_json::Value,
    ) -> Result<()> {
        self.record_snapshot_sync(seq, label, state)
    }

    pub fn record_input_sync(&self, input: impl Into<String>) -> Result<()> {
        self.tx
            .send(RecorderMsg::Input(input.into()))
            .map_err(|_| RecorderError::Closed)?;
        Ok(())
    }

    pub async fn record_input(&self, input: impl Into<String>) -> Result<()> {
        self.record_input_sync(input)
    }

    pub async fn flush(&self) -> Result<()> {
        let (ack_tx, ack_rx) = oneshot::channel();
        self.tx
            .send(RecorderMsg::Flush(ack_tx))
            .map_err(|_| RecorderError::Closed)?;
        ack_rx.await.map_err(|_| RecorderError::Closed)?;
        Ok(())
    }

    pub async fn finish(&self) -> Result<Recording> {
        self.terminate(RecordingStatus::Complete).await
    }

    pub async fn abort(&self) -> Result<Recording> {
        self.terminate(RecordingStatus::Aborted).await
    }

    async fn terminate(&self, status: RecordingStatus) -> Result<Recording> {
        let (ack_tx, ack_rx) = oneshot::channel();
        self.tx
            .send(RecorderMsg::Finish { status, ack: ack_tx })
            .map_err(|_| RecorderError::Closed)?;
        ack_rx.await.map_err(|_| RecorderError::Closed)?
    }
}

async fn run_writer(
    storage: Storage,
    recording_id: String,
    mut rx: mpsc::UnboundedReceiver<RecorderMsg>,
) {
    let mut events_buf: Vec<Event> = Vec::with_capacity(BATCH_SIZE);
    let mut snaps_buf: Vec<Snapshot> = Vec::new();
    let mut inputs: Vec<String> = Vec::new();
    let mut total_events: u64 = 0;
    let mut ticker = tokio::time::interval(FLUSH_INTERVAL);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    loop {
        tokio::select! {
            _ = ticker.tick() => {
                if !events_buf.is_empty() || !snaps_buf.is_empty() {
                    if let Err(e) = flush_batch(&storage, &recording_id, &mut events_buf, &mut snaps_buf, total_events, &inputs).await {
                        tracing::error!("recorder periodic flush failed: {e}");
                    }
                }
            }
            msg = rx.recv() => {
                match msg {
                    Some(RecorderMsg::Event(ev)) => {
                        total_events = total_events.max(ev.seq);
                        events_buf.push(ev);
                        if events_buf.len() >= BATCH_SIZE {
                            if let Err(e) = flush_batch(&storage, &recording_id, &mut events_buf, &mut snaps_buf, total_events, &inputs).await {
                                tracing::error!("recorder batch flush failed: {e}");
                            }
                        }
                    }
                    Some(RecorderMsg::Snapshot(snap)) => {
                        snaps_buf.push(snap);
                    }
                    Some(RecorderMsg::Input(inp)) => {
                        inputs.push(inp);
                    }
                    Some(RecorderMsg::Flush(ack)) => {
                        let _ = flush_batch(&storage, &recording_id, &mut events_buf, &mut snaps_buf, total_events, &inputs).await;
                        let _ = ack.send(());
                    }
                    Some(RecorderMsg::Finish { status, ack }) => {
                        let res = async {
                            flush_batch(&storage, &recording_id, &mut events_buf, &mut snaps_buf, total_events, &inputs).await?;
                            let st = storage.clone();
                            let rid = recording_id.clone();
                            let inp = inputs.clone();
                            let ended_at = Utc::now().to_rfc3339();
                            tokio::task::spawn_blocking(move || {
                                st.finish_recording(&rid, status, &ended_at, total_events, &inp)?;
                                st.get_recording(&rid)
                            })
                            .await
                            .map_err(|_| RecorderError::Closed)?
                            .map_err(RecorderError::Storage)
                        }.await;
                        let _ = ack.send(res);
                        break;
                    }
                    None => {
                        let _ = flush_batch(&storage, &recording_id, &mut events_buf, &mut snaps_buf, total_events, &inputs).await;
                        let st = storage.clone();
                        let rid = recording_id.clone();
                        let inp = inputs.clone();
                        let ended_at = Utc::now().to_rfc3339();
                        let _ = tokio::task::spawn_blocking(move || {
                            let _ = st.finish_recording(&rid, RecordingStatus::Aborted, &ended_at, total_events, &inp);
                        }).await;
                        break;
                    }
                }
            }
        }
    }
}

async fn flush_batch(
    storage: &Storage,
    recording_id: &str,
    events: &mut Vec<Event>,
    snaps: &mut Vec<Snapshot>,
    total_events: u64,
    inputs: &[String],
) -> Result<()> {
    if events.is_empty() && snaps.is_empty() {
        return Ok(());
    }
    let evs = std::mem::take(events);
    let sn = std::mem::take(snaps);
    let st = storage.clone();
    let rid = recording_id.to_string();
    let inp = inputs.to_vec();
    tokio::task::spawn_blocking(move || {
        st.insert_events_and_snapshots(&rid, &evs, &sn, Some(total_events), Some(&inp))
    })
    .await
    .map_err(|_| RecorderError::Closed)??;
    Ok(())
}
