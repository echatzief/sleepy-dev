use anyhow::Result;
use rusqlite::types::Value as SqlValue;
use rusqlite::{params, params_from_iter};

use crate::db::{Database, RUN_SELECT, RunPatch, enc, get_run, now, run_row, to_json};
use crate::types::*;

impl Database {
    pub async fn insert_run(&self, run: &Run) -> Result<Run> {
        let run = run.clone();
        let overrides = to_json(&run.overrides)?;
        self.call(move |c| {
            c.execute(
                "INSERT INTO runs (id, repo_id, title, prompt, status, base_branch, base_sha, branch, change_type, workspace_path,
                    overrides_json, review_pass, pr_title, pr_body, pr_draft, pr_url, error, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?18)",
                params![
                    run.id,
                    run.repo_id,
                    run.title,
                    run.prompt,
                    enc(&run.status),
                    run.base_branch,
                    run.base_sha,
                    run.branch,
                    enc(&run.change_type),
                    run.workspace_path,
                    overrides,
                    run.review_pass,
                    run.pr_title,
                    run.pr_body,
                    run.pr_draft,
                    run.pr_url,
                    run.error,
                    now()
                ],
            )?;
            get_run(c, &run.id)
        })
        .await
    }

    pub async fn get_run(&self, id: &str) -> Result<Run> {
        let id = id.to_owned();
        self.call(move |c| get_run(c, &id)).await
    }

    pub async fn list_runs(&self) -> Result<Vec<Run>> {
        self.call(|c| {
            let mut st = c.prepare(&format!("{RUN_SELECT} ORDER BY r.created_at DESC, r.id"))?;
            let rows = st.query_map([], run_row)?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
        .await
    }

    pub async fn runs_for_repo(&self, repo_id: Id) -> Result<Vec<Run>> {
        self.call(move |c| {
            let mut st = c.prepare(&format!(
                "{RUN_SELECT} WHERE r.repo_id = ?1 ORDER BY r.created_at DESC"
            ))?;
            let rows = st.query_map([repo_id], run_row)?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
        .await
    }

    pub async fn run_image(&self, id: &str) -> Result<Option<String>> {
        let id = id.to_owned();
        self.call(move |c| {
            Ok(c.query_row("SELECT image FROM runs WHERE id = ?1", [id], |r| r.get(0))?)
        })
        .await
    }

    pub async fn update_run(&self, id: &str, patch: RunPatch) -> Result<Run> {
        let id = id.to_owned();
        self.call(move |c| {
            let mut sets: Vec<&str> = vec!["updated_at = ?"];
            let mut vals: Vec<SqlValue> = vec![now().into()];
            let mut put = |col: &'static str, v: SqlValue| {
                sets.push(col);
                vals.push(v);
            };
            if let Some(s) = patch.status {
                put("status = ?", enc(&s).into());
            }
            if let Some(e) = patch.error {
                put("error = ?", e.map_or(SqlValue::Null, SqlValue::from));
            }
            if let Some(v) = patch.branch {
                put("branch = ?", v.into());
            }
            if let Some(v) = patch.change_type {
                put("change_type = ?", enc(&v).into());
            }
            if let Some(v) = patch.base_sha {
                put("base_sha = ?", v.into());
            }
            if let Some(v) = patch.workspace_path {
                put(
                    "workspace_path = ?",
                    v.map_or(SqlValue::Null, SqlValue::from),
                );
            }
            if let Some(v) = patch.image {
                put("image = ?", v.into());
            }
            if let Some(v) = patch.review_pass {
                put("review_pass = ?", i64::from(v).into());
            }
            if let Some(v) = patch.pr_title {
                put("pr_title = ?", v.into());
            }
            if let Some(v) = patch.pr_body {
                put("pr_body = ?", v.into());
            }
            if let Some(v) = patch.pr_draft {
                put("pr_draft = ?", i64::from(v).into());
            }
            if let Some(v) = patch.pr_url {
                put("pr_url = ?", v.into());
            }
            vals.push(id.clone().into());
            let sql = format!("UPDATE runs SET {} WHERE id = ?", sets.join(", "));
            if c.execute(&sql, params_from_iter(vals))? == 0 {
                anyhow::bail!("run {id} not found");
            }
            get_run(c, &id)
        })
        .await
    }

    /// Delete a run. Its stages, events, plan versions, findings, validations and feedback go
    /// with it through the `ON DELETE CASCADE` foreign keys (`foreign_keys = ON`).
    pub async fn delete_run(&self, id: &str) -> Result<()> {
        let id = id.to_owned();
        self.call(move |c| {
            if c.execute("DELETE FROM runs WHERE id = ?1", [&id])? == 0 {
                anyhow::bail!("run {id} not found");
            }
            Ok(())
        })
        .await
    }

    pub async fn recover_interrupted(&self) -> Result<Vec<RunId>> {
        self.call(|c| {
            let tx = c.transaction()?;
            let ts = now();
            tx.execute(
                "UPDATE stages SET status = 'failed', error = 'interrupted: the app quit while this stage was running',
                    finished_at = ?1 WHERE status IN ('running', 'queued')",
                [&ts],
            )?;
            let ids: Vec<RunId> = {
                let mut st = tx.prepare(
                    "SELECT id FROM runs WHERE status IN ('planning', 'implementing', 'reviewing', 'writing_pr', 'pushing')",
                )?;
                st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?
            };
            for id in &ids {
                tx.execute(
                    "UPDATE runs SET status = 'failed', error = 'interrupted: the app quit while the run was working',
                        updated_at = ?2 WHERE id = ?1",
                    params![id, ts],
                )?;
            }
            tx.commit()?;
            Ok(ids)
        })
        .await
    }

    pub async fn run_detail(&self, run_id: &str) -> Result<RunDetail> {
        Ok(RunDetail {
            run: self.get_run(run_id).await?,
            stages: self.list_stages(run_id).await?,
            plan_versions: self.list_plan_versions(run_id).await?,
            findings: self.list_findings(run_id).await?,
            validations: self.list_validations(run_id).await?,
            feedback: self.list_feedback(run_id).await?,
        })
    }
}
