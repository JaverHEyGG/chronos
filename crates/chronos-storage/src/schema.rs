use rusqlite::Connection;
use thiserror::Error;

pub const CURRENT_SCHEMA_VERSION: u32 = 2;

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("serialization error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("invalid data: {0}")]
    Invalid(String),
}

pub type Result<T> = std::result::Result<T, StorageError>;

pub fn migrate(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        r#"
        PRAGMA foreign_keys = ON;
        CREATE TABLE IF NOT EXISTS schema_version (
            version INTEGER PRIMARY KEY
        );
        "#,
    )?;

    let current: Option<u32> = conn
        .query_row("SELECT MAX(version) FROM schema_version", [], |r| r.get(0))
        .unwrap_or(None);

    if current.unwrap_or(0) < 1 {
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS recordings (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                game_id TEXT NOT NULL,
                game_name TEXT NOT NULL,
                adapter TEXT NOT NULL,
                created_at TEXT NOT NULL,
                ended_at TEXT,
                status TEXT NOT NULL,
                event_count INTEGER NOT NULL DEFAULT 0,
                seed INTEGER,
                replay_of TEXT,
                deterministic INTEGER NOT NULL DEFAULT 0,
                inputs_json TEXT NOT NULL DEFAULT '[]'
            );

            CREATE TABLE IF NOT EXISTS events (
                recording_id TEXT NOT NULL,
                seq INTEGER NOT NULL,
                ts_us INTEGER NOT NULL,
                kind TEXT NOT NULL,
                name TEXT NOT NULL,
                params TEXT NOT NULL,
                result TEXT,
                parent INTEGER,
                interaction INTEGER,
                source TEXT NOT NULL,
                PRIMARY KEY (recording_id, seq),
                FOREIGN KEY (recording_id) REFERENCES recordings(id) ON DELETE CASCADE
            );

            CREATE INDEX IF NOT EXISTS idx_events_rec_name ON events(recording_id, name);
            CREATE INDEX IF NOT EXISTS idx_events_rec_interaction ON events(recording_id, interaction);
            CREATE INDEX IF NOT EXISTS idx_events_rec_kind ON events(recording_id, kind);

            CREATE TABLE IF NOT EXISTS snapshots (
                recording_id TEXT NOT NULL,
                seq INTEGER NOT NULL,
                label TEXT NOT NULL,
                state TEXT NOT NULL,
                PRIMARY KEY (recording_id, seq),
                FOREIGN KEY (recording_id) REFERENCES recordings(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS patches (
                id TEXT PRIMARY KEY,
                json TEXT NOT NULL,
                enabled INTEGER NOT NULL,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS annotations (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                recording_id TEXT NOT NULL,
                seq INTEGER NOT NULL,
                plugin_id TEXT NOT NULL,
                severity TEXT NOT NULL,
                message TEXT NOT NULL,
                FOREIGN KEY (recording_id) REFERENCES recordings(id) ON DELETE CASCADE
            );

            CREATE INDEX IF NOT EXISTS idx_annotations_rec ON annotations(recording_id, seq);

            INSERT OR REPLACE INTO schema_version(version) VALUES (1);
            "#,
        )?;
    }

    if current.unwrap_or(0) < 2 {
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS hooks (
                game_id TEXT NOT NULL,
                name TEXT NOT NULL,
                json TEXT NOT NULL,
                PRIMARY KEY (game_id, name)
            );

            INSERT OR REPLACE INTO schema_version(version) VALUES (2);
            "#,
        )?;
    }

    Ok(())
}
