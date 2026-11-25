use anyhow::{Context, Result};
use rusqlite::{OptionalExtension, params};

use crate::db::{Database, now, to_json};
use crate::types::*;

impl Database {
    pub async fn get_settings(&self) -> Result<GlobalSettings> {
        self.call(|c| {
            let json: String =
                c.query_row("SELECT json FROM settings WHERE id = 1", [], |r| r.get(0))?;
            serde_json::from_str(&json).context("parsing stored settings")
        })
        .await
    }

    pub async fn save_settings(&self, settings: &GlobalSettings) -> Result<()> {
        let json = to_json(settings)?;
        self.call(move |c| {
            c.execute("INSERT INTO settings (id, json) VALUES (1, ?1) ON CONFLICT(id) DO UPDATE SET json = excluded.json", params![json])?;
            Ok(())
        })
        .await
    }

    pub async fn get_models_cache(&self) -> Result<Option<Vec<ModelInfo>>> {
        self.call(|c| {
            let json: Option<String> = c
                .query_row("SELECT json FROM models_cache WHERE id = 1", [], |r| {
                    r.get(0)
                })
                .optional()?;
            json.map(|j| serde_json::from_str(&j).context("parsing models cache"))
                .transpose()
        })
        .await
    }

    pub async fn save_models_cache(&self, models: &[ModelInfo]) -> Result<()> {
        let json = to_json(&models)?;
        self.call(move |c| {
            c.execute(
                "INSERT INTO models_cache (id, json, fetched_at) VALUES (1, ?1, ?2)
                 ON CONFLICT(id) DO UPDATE SET json = excluded.json, fetched_at = excluded.fetched_at",
                params![json, now()],
            )?;
            Ok(())
        })
        .await
    }
}
