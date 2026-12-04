use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use chronos_patch::{HookRegistry, PatchEngine};
use chronos_protocol::{
    ClientMessage, EventDraft, EventKind, GameInfo, HookSpec, MAX_WIRE_LINE_BYTES,
    PROTOCOL_VERSION, ServerMessage,
};
use chronos_recorder::{LiveEventNotice, Recorder, RecordingHandle, RecordingMeta};
use chronos_storage::Storage;
use serde_json::{Map, json};
use thiserror::Error;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, oneshot};

const READ_TIMEOUT: Duration = Duration::from_secs(300);

#[derive(Debug, Error)]
pub enum AdapterError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, AdapterError>;

pub trait GameAdapter: Send + Sync {
    fn adapter_name(&self) -> &str;
    fn game_info(&self) -> GameInfo;
    fn hooks(&self) -> Vec<HookSpec>;
}

pub struct AdapterServerHandle {
    pub local_addr: SocketAddr,
    pub active_sessions: Arc<AtomicUsize>,
    shutdown_tx: Option<oneshot::Sender<()>>,
}

impl AdapterServerHandle {
    pub fn active_sessions(&self) -> usize {
        self.active_sessions.load(Ordering::SeqCst)
    }

    pub fn shutdown(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
    }
}

impl Drop for AdapterServerHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[derive(Clone)]
pub struct AdapterServerContext {
    pub storage: Storage,
    pub patch_engine: PatchEngine,
    pub hook_registry: HookRegistry,
    pub live_tx: broadcast::Sender<LiveEventNotice>,
}

pub async fn start_tcp_server(
    bind_addr: &str,
    ctx: AdapterServerContext,
) -> Result<AdapterServerHandle> {
    let listener = TcpListener::bind(bind_addr).await?;
    let local_addr = listener.local_addr()?;
    let active_sessions = Arc::new(AtomicUsize::new(0));
    let (shutdown_tx, mut shutdown_rx) = oneshot::channel();

    let sessions_counter = active_sessions.clone();
    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = &mut shutdown_rx => {
                    break;
                }
                accept_res = listener.accept() => {
                    match accept_res {
                        Ok((stream, peer)) => {
                            let c = ctx.clone();
                            let counter = sessions_counter.clone();
                            tokio::spawn(async move {
                                counter.fetch_add(1, Ordering::SeqCst);
                                if let Err(e) = handle_connection(stream, peer, c).await {
                                    tracing::debug!("adapter session {peer} ended: {e}");
                                }
                                counter.fetch_sub(1, Ordering::SeqCst);
                            });
                        }
                        Err(e) => {
                            tracing::error!("adapter accept error: {e}");
                            break;
                        }
                    }
                }
            }
        }
    });

    Ok(AdapterServerHandle {
        local_addr,
        active_sessions,
        shutdown_tx: Some(shutdown_tx),
    })
}

async fn read_line_limited<R: AsyncBufReadExt + Unpin>(
    reader: &mut R,
    buf: &mut Vec<u8>,
) -> std::io::Result<Option<String>> {
    buf.clear();
    let mut total = 0usize;
    loop {
        let available = reader.fill_buf().await?;
        if available.is_empty() {
            if buf.is_empty() {
                return Ok(None);
            }
            let s = String::from_utf8(std::mem::take(buf))
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
            return Ok(Some(s));
        }
        if let Some(pos) = available.iter().position(|&b| b == b'\n') {
            let take = pos + 1;
            total += take;
            if total > MAX_WIRE_LINE_BYTES {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "wire line exceeds 1 MiB limit",
                ));
            }
            buf.extend_from_slice(&available[..pos]);
            reader.consume(take);
            if buf.ends_with(b"\r") {
                buf.pop();
            }
            let s = String::from_utf8(std::mem::take(buf))
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
            return Ok(Some(s));
        } else {
            let len = available.len();
            total += len;
            if total > MAX_WIRE_LINE_BYTES {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "wire line exceeds 1 MiB limit",
                ));
            }
            buf.extend_from_slice(available);
            reader.consume(len);
        }
    }
}

async fn send_msg<W: AsyncWriteExt + Unpin>(
    writer: &mut W,
    msg: &ServerMessage,
) -> std::io::Result<()> {
    let mut line = serde_json::to_string(msg)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    line.push('\n');
    writer.write_all(line.as_bytes()).await?;
    writer.flush().await?;
    Ok(())
}

async fn handle_connection(
    stream: TcpStream,
    _peer: SocketAddr,
    ctx: AdapterServerContext,
) -> std::io::Result<()> {
    let (read_half, mut write_half) = stream.into_split();
    let mut reader = BufReader::new(read_half);
    let mut buf = Vec::with_capacity(4096);

    // Expect Hello first
    let first_line =
        match tokio::time::timeout(READ_TIMEOUT, read_line_limited(&mut reader, &mut buf)).await {
            Ok(Ok(Some(line))) => line,
            Ok(Ok(None)) => return Ok(()),
            Ok(Err(e)) => {
                let _ = send_msg(
                    &mut write_half,
                    &ServerMessage::Error {
                        message: e.to_string(),
                    },
                )
                .await;
                return Err(e);
            }
            Err(_) => {
                let _ = send_msg(
                    &mut write_half,
                    &ServerMessage::Error {
                        message: "read timeout".into(),
                    },
                )
                .await;
                return Ok(());
            }
        };

    let hello_msg: ClientMessage = match serde_json::from_str(&first_line) {
        Ok(m) => m,
        Err(e) => {
            let _ = send_msg(
                &mut write_half,
                &ServerMessage::Error {
                    message: format!("invalid message: {e}"),
                },
            )
            .await;
            return Ok(());
        }
    };

    let (game, adapter, hooks, seed) = match hello_msg {
        ClientMessage::Hello {
            protocol,
            game,
            adapter,
            capabilities: _,
            hooks,
            seed,
        } => {
            if protocol != PROTOCOL_VERSION {
                let _ = send_msg(
                    &mut write_half,
                    &ServerMessage::Error {
                        message: format!("unsupported protocol version {protocol}"),
                    },
                )
                .await;
                return Ok(());
            }
            (game, adapter, hooks, seed)
        }
        _ => {
            let _ = send_msg(
                &mut write_half,
                &ServerMessage::Error {
                    message: "expected hello message first".into(),
                },
            )
            .await;
            return Ok(());
        }
    };

    if !hooks.is_empty() {
        ctx.hook_registry.register_for_game(&game.id, hooks.clone());
        let _ = ctx.storage.save_hooks(&game.id, &hooks);
    }

    let session_id = uuid::Uuid::new_v4().to_string();
    let handle: RecordingHandle = Recorder::start(
        ctx.storage.clone(),
        RecordingMeta {
            id: None,
            name: format!("{} ({})", game.name, adapter.name),
            game_id: game.id.clone(),
            game_name: game.name.clone(),
            adapter: format!("{}:{}", adapter.name, adapter.version),
            seed,
            replay_of: None,
            deterministic: seed.is_some() && game.id == "keyhold",
        },
        ctx.live_tx.clone(),
    )
    .map_err(|e| std::io::Error::other(e.to_string()))?;

    let recording_id = handle.recording_id().to_string();
    send_msg(
        &mut write_half,
        &ServerMessage::Welcome {
            session_id,
            recording_id: Some(recording_id),
        },
    )
    .await?;

    let mut cid_to_seq: HashMap<u64, u64> = HashMap::new();
    let mut last_seq: Option<u64> = None;
    let mut clean_bye = false;

    loop {
        let line_opt = match tokio::time::timeout(
            READ_TIMEOUT,
            read_line_limited(&mut reader, &mut buf),
        )
        .await
        {
            Ok(Ok(opt)) => opt,
            Ok(Err(e)) => {
                let _ = send_msg(
                    &mut write_half,
                    &ServerMessage::Error {
                        message: e.to_string(),
                    },
                )
                .await;
                break;
            }
            Err(_) => {
                let _ = send_msg(
                    &mut write_half,
                    &ServerMessage::Error {
                        message: "read timeout".into(),
                    },
                )
                .await;
                break;
            }
        };

        let Some(line) = line_opt else {
            break;
        };
        if line.trim().is_empty() {
            continue;
        }

        let msg: ClientMessage = match serde_json::from_str(&line) {
            Ok(m) => m,
            Err(e) => {
                let _ = send_msg(
                    &mut write_half,
                    &ServerMessage::Error {
                        message: format!("invalid message: {e}"),
                    },
                )
                .await;
                break;
            }
        };

        match msg {
            ClientMessage::Hello { .. } => {
                let _ = send_msg(
                    &mut write_half,
                    &ServerMessage::Error {
                        message: "unexpected duplicate hello".into(),
                    },
                )
                .await;
                break;
            }
            ClientMessage::Event {
                cid,
                kind,
                name,
                params,
                result,
                parent_cid,
            } => {
                if kind == EventKind::Input
                    && let Some(cmd) = params.get("command").and_then(|v| v.as_str())
                {
                    let _ = handle.record_input_sync(cmd.to_string());
                }
                let parent = parent_cid.and_then(|p| cid_to_seq.get(&p).copied());
                let ev = handle
                    .record_event(EventDraft {
                        kind,
                        name,
                        params,
                        result,
                        parent,
                        interaction: None,
                        source: Some(game.id.clone()),
                    })
                    .await
                    .map_err(|e| std::io::Error::other(e.to_string()))?;
                cid_to_seq.insert(cid, ev.seq);
                last_seq = Some(ev.seq);
            }
            ClientMessage::Snapshot {
                after_cid,
                label,
                state,
            } => {
                let seq = cid_to_seq
                    .get(&after_cid)
                    .copied()
                    .or(last_seq)
                    .unwrap_or(0);
                let _ = handle.record_snapshot(seq, label, state).await;
            }
            ClientMessage::Decide {
                request_id,
                hook,
                context,
                default,
            } => {
                let decision =
                    ctx.patch_engine
                        .evaluate(&game.id, &hook, &context, default.clone());

                let mut params = context;
                params.insert("default".into(), default);
                if let Ok(dec_ev) = handle
                    .record_event(EventDraft {
                        kind: EventKind::Decision,
                        name: hook.clone(),
                        params,
                        result: Some(decision.value.clone()),
                        parent: last_seq,
                        interaction: None,
                        source: Some(game.id.clone()),
                    })
                    .await
                {
                    last_seq = Some(dec_ev.seq);
                    for app in &decision.applied {
                        let mut p = Map::new();
                        p.insert("patch_id".into(), json!(app.patch_id));
                        p.insert("patch_name".into(), json!(app.patch_name));
                        p.insert("hook".into(), json!(hook));
                        p.insert("before".into(), app.before.clone());
                        p.insert("after".into(), app.after.clone());
                        let _ = handle
                            .record_event(EventDraft {
                                kind: EventKind::PatchApplied,
                                name: "patch.applied".into(),
                                params: p,
                                result: Some(app.after.clone()),
                                parent: Some(dec_ev.seq),
                                interaction: None,
                                source: Some("chronos-patch".into()),
                            })
                            .await;
                    }
                }

                send_msg(
                    &mut write_half,
                    &ServerMessage::Decision {
                        request_id,
                        value: decision.value,
                        applied: decision.applied,
                    },
                )
                .await?;
            }
            ClientMessage::Bye => {
                clean_bye = true;
                break;
            }
        }
    }

    if clean_bye {
        let _ = handle.finish().await;
    } else {
        let _ = handle.abort().await;
    }

    Ok(())
}
