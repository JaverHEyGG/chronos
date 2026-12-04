use chronos_protocol::{Event, EventKind};
use chronos_storage::{Storage, StorageError, row_to_event};
use rusqlite::types::Value as SqlValue;
use rusqlite::{OptionalExtension, params_from_iter};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum TimelineError {
    #[error("storage error: {0}")]
    Storage(#[from] StorageError),
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
}

pub type Result<T> = std::result::Result<T, TimelineError>;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EventFilter {
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub kinds: Vec<EventKind>,
    #[serde(default)]
    pub name_prefix: Option<String>,
    #[serde(default)]
    pub interaction: Option<u64>,
    #[serde(default)]
    pub seq_range: Option<(u64, u64)>,
    #[serde(default)]
    pub limit: Option<usize>,
    #[serde(default)]
    pub offset: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimelinePage {
    pub events: Vec<Event>,
    pub total: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RelatedEvents {
    pub event: Event,
    pub parent: Option<Event>,
    pub children: Vec<Event>,
    pub interaction_root: Option<Event>,
    pub interaction_events: Vec<Event>,
    pub prev_same_name: Option<Event>,
    pub next_same_name: Option<Event>,
}

pub fn query_events(
    storage: &Storage,
    recording_id: &str,
    filter: &EventFilter,
) -> Result<TimelinePage> {
    storage
        .with_conn(|conn| {
            let mut where_clauses = vec!["recording_id = ?".to_string()];
            let mut sql_params: Vec<SqlValue> = vec![SqlValue::Text(recording_id.to_string())];

            if let Some(ref text) = filter.text {
                let trimmed = text.trim();
                if !trimmed.is_empty() {
                    let pattern = format!("%{trimmed}%");
                    where_clauses.push(
                        "(name LIKE ? OR params LIKE ? OR COALESCE(result, '') LIKE ?)".into(),
                    );
                    sql_params.push(SqlValue::Text(pattern.clone()));
                    sql_params.push(SqlValue::Text(pattern.clone()));
                    sql_params.push(SqlValue::Text(pattern));
                }
            }

            if !filter.kinds.is_empty() {
                let placeholders: Vec<&str> = filter.kinds.iter().map(|_| "?").collect();
                where_clauses.push(format!("kind IN ({})", placeholders.join(",")));
                for k in &filter.kinds {
                    sql_params.push(SqlValue::Text(k.as_str().to_string()));
                }
            }

            if let Some(ref prefix) = filter.name_prefix {
                let trimmed = prefix.trim();
                if !trimmed.is_empty() {
                    where_clauses.push("name LIKE ?".into());
                    sql_params.push(SqlValue::Text(format!("{trimmed}%")));
                }
            }

            if let Some(interaction) = filter.interaction {
                where_clauses.push("interaction = ?".into());
                sql_params.push(SqlValue::Integer(interaction as i64));
            }

            if let Some((start, end)) = filter.seq_range {
                where_clauses.push("seq >= ? AND seq <= ?".into());
                sql_params.push(SqlValue::Integer(start as i64));
                sql_params.push(SqlValue::Integer(end as i64));
            }

            let where_sql = where_clauses.join(" AND ");
            let count_sql = format!("SELECT COUNT(*) FROM events WHERE {where_sql}");
            let total: i64 = conn.query_row(&count_sql, params_from_iter(sql_params.iter()), |r| {
                r.get(0)
            })?;

            let mut query_sql = format!(
                "SELECT recording_id, seq, ts_us, kind, name, params, result, parent, interaction, source \
                 FROM events WHERE {where_sql} ORDER BY seq ASC"
            );
            if let Some(limit) = filter.limit {
                query_sql.push_str(&format!(" LIMIT {}", limit));
                if let Some(offset) = filter.offset {
                    query_sql.push_str(&format!(" OFFSET {}", offset));
                }
            } else if let Some(offset) = filter.offset {
                query_sql.push_str(&format!(" LIMIT -1 OFFSET {}", offset));
            }

            let mut stmt = conn.prepare(&query_sql)?;
            let rows = stmt.query_map(params_from_iter(sql_params.iter()), row_to_event)?;
            let mut events = Vec::new();
            for r in rows {
                events.push(r?);
            }
            Ok(TimelinePage {
                events,
                total: total as usize,
            })
        })
        .map_err(TimelineError::Storage)
}

pub fn related(storage: &Storage, recording_id: &str, seq: u64) -> Result<RelatedEvents> {
    let event = storage.get_event(recording_id, seq)?;
    storage
        .with_conn(|conn| {
            let parent = if let Some(p) = event.parent {
                conn.query_row(
                    "SELECT recording_id, seq, ts_us, kind, name, params, result, parent, interaction, source \
                     FROM events WHERE recording_id = ?1 AND seq = ?2",
                    rusqlite::params![recording_id, p as i64],
                    row_to_event,
                )
                .optional()?
            } else {
                None
            };

            let mut child_stmt = conn.prepare(
                "SELECT recording_id, seq, ts_us, kind, name, params, result, parent, interaction, source \
                 FROM events WHERE recording_id = ?1 AND parent = ?2 ORDER BY seq ASC",
            )?;
            let children: Vec<Event> = child_stmt
                .query_map(rusqlite::params![recording_id, seq as i64], row_to_event)?
                .collect::<std::result::Result<Vec<_>, _>>()?;

            let interaction_root = if let Some(inter) = event.interaction {
                conn.query_row(
                    "SELECT recording_id, seq, ts_us, kind, name, params, result, parent, interaction, source \
                     FROM events WHERE recording_id = ?1 AND seq = ?2",
                    rusqlite::params![recording_id, inter as i64],
                    row_to_event,
                )
                .optional()?
            } else {
                None
            };

            let interaction_events = if let Some(inter) = event.interaction {
                let mut stmt = conn.prepare(
                    "SELECT recording_id, seq, ts_us, kind, name, params, result, parent, interaction, source \
                     FROM events WHERE recording_id = ?1 AND interaction = ?2 ORDER BY seq ASC",
                )?;
                stmt.query_map(rusqlite::params![recording_id, inter as i64], row_to_event)?
                    .collect::<std::result::Result<Vec<_>, _>>()?
            } else {
                Vec::new()
            };

            let prev_same_name = conn
                .query_row(
                    "SELECT recording_id, seq, ts_us, kind, name, params, result, parent, interaction, source \
                     FROM events WHERE recording_id = ?1 AND name = ?2 AND seq < ?3 ORDER BY seq DESC LIMIT 1",
                    rusqlite::params![recording_id, &event.name, seq as i64],
                    row_to_event,
                )
                .optional()?;

            let next_same_name = conn
                .query_row(
                    "SELECT recording_id, seq, ts_us, kind, name, params, result, parent, interaction, source \
                     FROM events WHERE recording_id = ?1 AND name = ?2 AND seq > ?3 ORDER BY seq ASC LIMIT 1",
                    rusqlite::params![recording_id, &event.name, seq as i64],
                    row_to_event,
                )
                .optional()?;

            Ok(RelatedEvents {
                event,
                parent,
                children,
                interaction_root,
                interaction_events,
                prev_same_name,
                next_same_name,
            })
        })
        .map_err(TimelineError::Storage)
}
