pub mod schema;

use std::path::Path;
use std::sync::{Arc, Mutex};

use chrono::Utc;
use chronos_protocol::{
    AnnotationSeverity, Event, EventKind, HookSpec, PatchApplicationRecord, PatchRule, Recording,
    RecordingBundle, RecordingId, RecordingStatus, Snapshot, StoredAnnotation,
};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::{Map, Value};

pub use schema::{CURRENT_SCHEMA_VERSION, Result, StorageError};

#[derive(Clone)]
pub struct Storage {
    conn: Arc<Mutex<Connection>>,
}

impl Storage {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        schema::migrate(&conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        schema::migrate(&conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn with_conn<F, T>(&self, f: F) -> Result<T>
    where
        F: FnOnce(&Connection) -> Result<T>,
    {
        let guard = self
            .conn
            .lock()
            .map_err(|_| StorageError::Invalid("database mutex poisoned".into()))?;
        f(&guard)
    }

    pub fn with_conn_mut<F, T>(&self, f: F) -> Result<T>
    where
        F: FnOnce(&mut Connection) -> Result<T>,
    {
        let mut guard = self
            .conn
            .lock()
            .map_err(|_| StorageError::Invalid("database mutex poisoned".into()))?;
        f(&mut guard)
    }

    pub fn schema_version(&self) -> Result<u32> {
        self.with_conn(|conn| {
            let v: u32 =
                conn.query_row("SELECT MAX(version) FROM schema_version", [], |r| r.get(0))?;
            Ok(v)
        })
    }

    pub fn create_recording(&self, rec: &Recording) -> Result<()> {
        let inputs_json = serde_json::to_string(&rec.inputs)?;
        self.with_conn(|conn| {
            conn.execute(
                r#"INSERT INTO recordings (
                    id, name, game_id, game_name, adapter, created_at, ended_at,
                    status, event_count, seed, replay_of, deterministic, inputs_json
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)"#,
                params![
                    rec.id,
                    rec.name,
                    rec.game_id,
                    rec.game_name,
                    rec.adapter,
                    rec.created_at,
                    rec.ended_at,
                    rec.status.as_str(),
                    rec.event_count as i64,
                    rec.seed.map(|s| s as i64),
                    rec.replay_of,
                    if rec.deterministic { 1i64 } else { 0i64 },
                    inputs_json,
                ],
            )?;
            Ok(())
        })
    }

    pub fn finish_recording(
        &self,
        id: &str,
        status: RecordingStatus,
        ended_at: &str,
        event_count: u64,
        inputs: &[String],
    ) -> Result<()> {
        let inputs_json = serde_json::to_string(inputs)?;
        self.with_conn(|conn| {
            let changed = conn.execute(
                "UPDATE recordings SET status = ?1, ended_at = ?2, event_count = ?3, inputs_json = ?4 WHERE id = ?5",
                params![status.as_str(), ended_at, event_count as i64, inputs_json, id],
            )?;
            if changed == 0 {
                return Err(StorageError::NotFound(format!("recording {id}")));
            }
            Ok(())
        })
    }

    pub fn update_recording_progress(
        &self,
        id: &str,
        event_count: u64,
        inputs: &[String],
    ) -> Result<()> {
        let inputs_json = serde_json::to_string(inputs)?;
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE recordings SET event_count = ?1, inputs_json = ?2 WHERE id = ?3",
                params![event_count as i64, inputs_json, id],
            )?;
            Ok(())
        })
    }

    pub fn list_recordings(&self) -> Result<Vec<Recording>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                r#"SELECT id, name, game_id, game_name, adapter, created_at, ended_at,
                          status, event_count, seed, replay_of, deterministic, inputs_json
                   FROM recordings ORDER BY created_at DESC"#,
            )?;
            let rows = stmt.query_map([], row_to_recording)?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            Ok(out)
        })
    }

    pub fn get_recording(&self, id: &str) -> Result<Recording> {
        self.with_conn(|conn| {
            conn.query_row(
                r#"SELECT id, name, game_id, game_name, adapter, created_at, ended_at,
                          status, event_count, seed, replay_of, deterministic, inputs_json
                   FROM recordings WHERE id = ?1"#,
                params![id],
                row_to_recording,
            )
            .optional()?
            .ok_or_else(|| StorageError::NotFound(format!("recording {id}")))
        })
    }

    pub fn rename_recording(&self, id: &str, name: &str) -> Result<()> {
        self.with_conn(|conn| {
            let changed = conn.execute(
                "UPDATE recordings SET name = ?1 WHERE id = ?2",
                params![name, id],
            )?;
            if changed == 0 {
                return Err(StorageError::NotFound(format!("recording {id}")));
            }
            Ok(())
        })
    }

    pub fn delete_recording(&self, id: &str) -> Result<()> {
        self.with_conn(|conn| {
            let changed = conn.execute("DELETE FROM recordings WHERE id = ?1", params![id])?;
            if changed == 0 {
                return Err(StorageError::NotFound(format!("recording {id}")));
            }
            Ok(())
        })
    }

    pub fn insert_events_and_snapshots(
        &self,
        recording_id: &str,
        events: &[Event],
        snapshots: &[Snapshot],
        total_events: Option<u64>,
        inputs: Option<&[String]>,
    ) -> Result<()> {
        let inputs_json = inputs.map(serde_json::to_string).transpose()?;
        self.with_conn_mut(|conn| {
            let tx = conn.transaction()?;
            if !events.is_empty() {
                let mut stmt = tx.prepare_cached(
                    r#"INSERT INTO events (
                        recording_id, seq, ts_us, kind, name, params, result, parent, interaction, source
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)"#,
                )?;
                for ev in events {
                    let params_str = serde_json::to_string(&ev.params)?;
                    let result_str = ev.result.as_ref().map(serde_json::to_string).transpose()?;
                    stmt.execute(params![
                        ev.recording_id,
                        ev.seq as i64,
                        ev.ts_us as i64,
                        ev.kind.as_str(),
                        ev.name,
                        params_str,
                        result_str,
                        ev.parent.map(|v| v as i64),
                        ev.interaction.map(|v| v as i64),
                        ev.source,
                    ])?;
                }
            }
            if !snapshots.is_empty() {
                let mut stmt = tx.prepare_cached(
                    r#"INSERT OR REPLACE INTO snapshots (recording_id, seq, label, state)
                       VALUES (?1, ?2, ?3, ?4)"#,
                )?;
                for snap in snapshots {
                    let state_str = serde_json::to_string(&snap.state)?;
                    stmt.execute(params![
                        snap.recording_id,
                        snap.seq as i64,
                        snap.label,
                        state_str,
                    ])?;
                }
            }
            if let Some(count) = total_events {
                if let Some(ref inp) = inputs_json {
                    tx.execute(
                        "UPDATE recordings SET event_count = ?1, inputs_json = ?2 WHERE id = ?3",
                        params![count as i64, inp, recording_id],
                    )?;
                } else {
                    tx.execute(
                        "UPDATE recordings SET event_count = ?1 WHERE id = ?2",
                        params![count as i64, recording_id],
                    )?;
                }
            }
            tx.commit()?;
            Ok(())
        })
    }

    pub fn list_events(&self, recording_id: &str) -> Result<Vec<Event>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                r#"SELECT recording_id, seq, ts_us, kind, name, params, result, parent, interaction, source
                   FROM events WHERE recording_id = ?1 ORDER BY seq ASC"#,
            )?;
            let rows = stmt.query_map(params![recording_id], row_to_event)?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            Ok(out)
        })
    }

    pub fn get_event(&self, recording_id: &str, seq: u64) -> Result<Event> {
        self.with_conn(|conn| {
            conn.query_row(
                r#"SELECT recording_id, seq, ts_us, kind, name, params, result, parent, interaction, source
                   FROM events WHERE recording_id = ?1 AND seq = ?2"#,
                params![recording_id, seq as i64],
                row_to_event,
            )
            .optional()?
            .ok_or_else(|| StorageError::NotFound(format!("event {recording_id}#{seq}")))
        })
    }

    pub fn list_snapshots(&self, recording_id: &str) -> Result<Vec<Snapshot>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT recording_id, seq, label, state FROM snapshots WHERE recording_id = ?1 ORDER BY seq ASC",
            )?;
            let rows = stmt.query_map(params![recording_id], row_to_snapshot)?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            Ok(out)
        })
    }

    pub fn get_snapshot(&self, recording_id: &str, seq: u64) -> Result<Snapshot> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT recording_id, seq, label, state FROM snapshots WHERE recording_id = ?1 AND seq = ?2",
                params![recording_id, seq as i64],
                row_to_snapshot,
            )
            .optional()?
            .ok_or_else(|| StorageError::NotFound(format!("snapshot {recording_id}#{seq}")))
        })
    }

    pub fn export_recording(&self, recording_id: &str) -> Result<RecordingBundle> {
        let recording = self.get_recording(recording_id)?;
        let events = self.list_events(recording_id)?;
        let snapshots = self.list_snapshots(recording_id)?;
        Ok(RecordingBundle {
            format_version: 1,
            recording,
            events,
            snapshots,
        })
    }

    pub fn import_recording(&self, mut bundle: RecordingBundle) -> Result<RecordingId> {
        if bundle.format_version != 1 {
            return Err(StorageError::Invalid(format!(
                "unsupported bundle format_version {}",
                bundle.format_version
            )));
        }
        // Assign a fresh ID if one already exists
        let exists = self.get_recording(&bundle.recording.id).is_ok();
        if exists {
            let new_id = uuid::Uuid::new_v4().to_string();
            bundle.recording.id = new_id.clone();
            for ev in &mut bundle.events {
                ev.recording_id = new_id.clone();
            }
            for s in &mut bundle.snapshots {
                s.recording_id = new_id.clone();
            }
        }
        bundle.recording.event_count = bundle.events.len() as u64;
        self.create_recording(&bundle.recording)?;
        self.insert_events_and_snapshots(
            &bundle.recording.id,
            &bundle.events,
            &bundle.snapshots,
            Some(bundle.events.len() as u64),
            None,
        )?;
        Ok(bundle.recording.id)
    }

    pub fn list_patches(&self) -> Result<Vec<PatchRule>> {
        self.with_conn(|conn| {
            let mut stmt =
                conn.prepare("SELECT json FROM patches ORDER BY created_at ASC, id ASC")?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
            let mut out = Vec::new();
            for row in rows {
                let raw = row?;
                out.push(serde_json::from_str(&raw)?);
            }
            Ok(out)
        })
    }

    pub fn save_patch(&self, patch: &PatchRule) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let json = serde_json::to_string(patch)?;
        let enabled = if patch.enabled { 1i64 } else { 0i64 };
        self.with_conn(|conn| {
            conn.execute(
                r#"INSERT INTO patches (id, json, enabled, created_at, updated_at)
                   VALUES (?1, ?2, ?3, ?4, ?4)
                   ON CONFLICT(id) DO UPDATE SET
                     json = excluded.json,
                     enabled = excluded.enabled,
                     updated_at = excluded.updated_at"#,
                params![patch.id, json, enabled, now],
            )?;
            Ok(())
        })
    }

    pub fn set_patch_enabled(&self, id: &str, enabled: bool) -> Result<PatchRule> {
        let mut patch = self.get_patch(id)?;
        patch.enabled = enabled;
        self.save_patch(&patch)?;
        Ok(patch)
    }

    pub fn get_patch(&self, id: &str) -> Result<PatchRule> {
        self.with_conn(|conn| {
            let json: Option<String> = conn
                .query_row("SELECT json FROM patches WHERE id = ?1", params![id], |r| {
                    r.get(0)
                })
                .optional()?;
            let raw = json.ok_or_else(|| StorageError::NotFound(format!("patch {id}")))?;
            Ok(serde_json::from_str(&raw)?)
        })
    }

    pub fn delete_patch(&self, id: &str) -> Result<()> {
        self.with_conn(|conn| {
            let changed = conn.execute("DELETE FROM patches WHERE id = ?1", params![id])?;
            if changed == 0 {
                return Err(StorageError::NotFound(format!("patch {id}")));
            }
            Ok(())
        })
    }

    pub fn list_patch_applications(&self, limit: usize) -> Result<Vec<PatchApplicationRecord>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                r#"SELECT e.recording_id, r.name, e.seq, e.ts_us, e.params
                   FROM events e
                   JOIN recordings r ON r.id = e.recording_id
                   WHERE e.kind = 'patch_applied'
                   ORDER BY r.created_at DESC, e.seq DESC
                   LIMIT ?1"#,
            )?;
            let rows = stmt.query_map(params![limit as i64], |r| {
                let params_str: String = r.get(4)?;
                let map: Map<String, Value> = serde_json::from_str(&params_str).unwrap_or_default();
                Ok(PatchApplicationRecord {
                    recording_id: r.get(0)?,
                    recording_name: r.get(1)?,
                    seq: r.get::<_, i64>(2)? as u64,
                    ts_us: r.get::<_, i64>(3)? as u64,
                    patch_id: map
                        .get("patch_id")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    patch_name: map
                        .get("patch_name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    hook: map
                        .get("hook")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    before: map.get("before").cloned().unwrap_or(Value::Null),
                    after: map.get("after").cloned().unwrap_or(Value::Null),
                })
            })?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            Ok(out)
        })
    }

    pub fn replace_annotations(
        &self,
        recording_id: &str,
        plugin_id: &str,
        annotations: &[StoredAnnotation],
    ) -> Result<()> {
        self.with_conn_mut(|conn| {
            let tx = conn.transaction()?;
            tx.execute(
                "DELETE FROM annotations WHERE recording_id = ?1 AND plugin_id = ?2",
                params![recording_id, plugin_id],
            )?;
            {
                let mut stmt = tx.prepare_cached(
                    "INSERT INTO annotations (recording_id, seq, plugin_id, severity, message) VALUES (?1, ?2, ?3, ?4, ?5)",
                )?;
                for a in annotations {
                    stmt.execute(params![
                        a.recording_id,
                        a.seq as i64,
                        a.plugin_id,
                        a.severity.as_str(),
                        a.message,
                    ])?;
                }
            }
            tx.commit()?;
            Ok(())
        })
    }

    pub fn list_annotations(&self, recording_id: &str) -> Result<Vec<StoredAnnotation>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT recording_id, seq, plugin_id, severity, message FROM annotations WHERE recording_id = ?1 ORDER BY seq ASC, id ASC",
            )?;
            let rows = stmt.query_map(params![recording_id], |r| {
                let sev_str: String = r.get(3)?;
                let severity = AnnotationSeverity::parse(&sev_str).unwrap_or(AnnotationSeverity::Info);
                Ok(StoredAnnotation {
                    recording_id: r.get(0)?,
                    seq: r.get::<_, i64>(1)? as u64,
                    plugin_id: r.get(2)?,
                    severity,
                    message: r.get(4)?,
                })
            })?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            Ok(out)
        })
    }

    pub fn save_hooks(&self, game_id: &str, hooks: &[HookSpec]) -> Result<()> {
        self.with_conn_mut(|conn| {
            let tx = conn.transaction()?;
            {
                let mut stmt = tx.prepare_cached(
                    "INSERT INTO hooks (game_id, name, json) VALUES (?1, ?2, ?3)
                     ON CONFLICT(game_id, name) DO UPDATE SET json = excluded.json",
                )?;
                for h in hooks {
                    let mut normalized = h.clone();
                    if normalized.game_id.is_none() {
                        normalized.game_id = Some(game_id.to_string());
                    }
                    let json = serde_json::to_string(&normalized)?;
                    stmt.execute(params![game_id, normalized.name, json])?;
                }
            }
            tx.commit()?;
            Ok(())
        })
    }

    pub fn list_hooks(&self) -> Result<Vec<HookSpec>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare("SELECT json FROM hooks ORDER BY game_id ASC, name ASC")?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
            let mut out = Vec::new();
            for row in rows {
                let raw = row?;
                out.push(serde_json::from_str(&raw)?);
            }
            Ok(out)
        })
    }
}

pub fn row_to_recording(row: &Row<'_>) -> rusqlite::Result<Recording> {
    let status_str: String = row.get(7)?;
    let status = RecordingStatus::parse(&status_str).unwrap_or(RecordingStatus::Aborted);
    let inputs_str: String = row.get(12)?;
    let inputs: Vec<String> = serde_json::from_str(&inputs_str).unwrap_or_default();
    Ok(Recording {
        id: row.get(0)?,
        name: row.get(1)?,
        game_id: row.get(2)?,
        game_name: row.get(3)?,
        adapter: row.get(4)?,
        created_at: row.get(5)?,
        ended_at: row.get(6)?,
        status,
        event_count: row.get::<_, i64>(8)? as u64,
        seed: row.get::<_, Option<i64>>(9)?.map(|v| v as u64),
        replay_of: row.get(10)?,
        deterministic: row.get::<_, i64>(11)? != 0,
        inputs,
    })
}

pub fn row_to_event(row: &Row<'_>) -> rusqlite::Result<Event> {
    let kind_str: String = row.get(3)?;
    let kind = EventKind::parse(&kind_str).unwrap_or(EventKind::Log);
    let params_str: String = row.get(5)?;
    let params: Map<String, Value> = serde_json::from_str(&params_str).unwrap_or_default();
    let result_str: Option<String> = row.get(6)?;
    let result: Option<Value> = result_str.and_then(|s| serde_json::from_str(&s).ok());
    Ok(Event {
        recording_id: row.get(0)?,
        seq: row.get::<_, i64>(1)? as u64,
        ts_us: row.get::<_, i64>(2)? as u64,
        kind,
        name: row.get(4)?,
        params,
        result,
        parent: row.get::<_, Option<i64>>(7)?.map(|v| v as u64),
        interaction: row.get::<_, Option<i64>>(8)?.map(|v| v as u64),
        source: row.get(9)?,
    })
}

pub fn row_to_snapshot(row: &Row<'_>) -> rusqlite::Result<Snapshot> {
    let state_str: String = row.get(3)?;
    let state: Value = serde_json::from_str(&state_str).unwrap_or(Value::Null);
    Ok(Snapshot {
        recording_id: row.get(0)?,
        seq: row.get::<_, i64>(1)? as u64,
        label: row.get(2)?,
        state,
    })
}
