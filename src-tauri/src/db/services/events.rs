use anyhow::Result;
use rusqlite::params;

use crate::db::{Database, json_col, to_json};
use crate::types::*;

impl Database {
    /// Stores the event with `event.seq` (from `next_event_seq`) as its row id.
    pub async fn insert_event(&self, event: &StageEvent) -> Result<()> {
        let json = to_json(&event.body)?;
        let (seq, run_id, stage_id, ts) = (
            event.seq,
            event.run_id.clone(),
            event.stage_id,
            event.ts.clone(),
        );
        self.call(move |c| {
            c.execute(
                "INSERT INTO events (id, run_id, stage_id, ts, json) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![seq, run_id, stage_id, ts, json],
            )?;
            Ok(())
        })
        .await
    }

    /// Oldest first.
    pub async fn list_events(&self, stage_id: Id) -> Result<Vec<StageEvent>> {
        self.call(move |c| {
            let mut st = c.prepare(
                "SELECT id, run_id, stage_id, ts, json FROM events WHERE stage_id = ?1 ORDER BY id",
            )?;
            let rows = st.query_map([stage_id], |r| {
                Ok(StageEvent {
                    seq: r.get(0)?,
                    run_id: r.get(1)?,
                    stage_id: r.get(2)?,
                    ts: r.get(3)?,
                    body: json_col(&r.get::<_, String>(4)?)?,
                })
            })?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
        .await
    }
}
