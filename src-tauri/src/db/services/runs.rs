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

#[cfg(test)]
mod tests {
    use crate::db::{Database, NewFinding, NewValidation, StageParams};
    use crate::types::*;

    async fn seed_run(db: &Database, id: &str) -> (Run, Stage) {
        let repo = db
            .insert_repo(Repo {
                id: 0,
                name: format!("repo-{id}"),
                kind: RepoKind::Local,
                local_path: Some(format!("/tmp/{id}")),
                remote_url: None,
                host_account_id: None,
                default_branch: "main".into(),
                settings: RepoSettings::default(),
                created_at: String::new(),
            })
            .await
            .unwrap();
        let run = db
            .insert_run(&Run {
                id: id.into(),
                repo_id: repo.id,
                repo_name: repo.name.clone(),
                title: "Title".into(),
                prompt: "Prompt".into(),
                status: RunStatus::Completed,
                base_branch: "main".into(),
                base_sha: None,
                branch: format!("feature/{id}"),
                change_type: ChangeType::default(),
                workspace_path: None,
                overrides: RunOverrides::default(),
                review_pass: 0,
                pr_title: None,
                pr_body: None,
                pr_draft: false,
                pr_url: None,
                error: None,
                usage: Usage::default(),
                created_at: String::new(),
                updated_at: String::new(),
            })
            .await
            .unwrap();
        let stage = db
            .insert_stage(id, StageKind::Reviewer, 1, None, &StageParams::default())
            .await
            .unwrap();
        db.insert_plan_version(id, "plan".into(), PlanAuthor::Planner, None)
            .await
            .unwrap();
        db.insert_findings(
            id,
            stage.id,
            1,
            vec![NewFinding {
                severity: Severity::Minor,
                file: None,
                line: None,
                title: "t".into(),
                description: "d".into(),
                status: FindingStatus::Open,
                reason: None,
            }],
        )
        .await
        .unwrap();
        db.insert_validation(
            id,
            stage.id,
            NewValidation {
                command: "true".into(),
                source: "repo".into(),
                exit_code: 0,
                output: String::new(),
            },
        )
        .await
        .unwrap();
        db.insert_feedback(
            id,
            &ChangeFeedbackInput {
                target: FeedbackTarget::Implementer,
                summary: "s".into(),
                comments: vec![],
            },
        )
        .await
        .unwrap();
        db.insert_event(&StageEvent {
            seq: db.next_event_seq(),
            run_id: id.into(),
            stage_id: stage.id,
            ts: crate::db::now(),
            body: StageEventBody::Log {
                level: "info".into(),
                message: "m".into(),
            },
        })
        .await
        .unwrap();
        (run, stage)
    }

    #[tokio::test]
    async fn delete_run_cascades_to_child_rows() {
        let db = Database::open_in_memory().unwrap();
        let (_, stage) = seed_run(&db, "gone").await;
        let (_, kept_stage) = seed_run(&db, "kept").await;

        db.delete_run("gone").await.unwrap();

        assert!(db.get_run("gone").await.is_err());
        assert!(db.list_stages("gone").await.unwrap().is_empty());
        assert!(db.list_plan_versions("gone").await.unwrap().is_empty());
        assert!(db.list_findings("gone").await.unwrap().is_empty());
        assert!(db.list_validations("gone").await.unwrap().is_empty());
        assert!(db.list_feedback("gone").await.unwrap().is_empty());
        assert!(db.list_events(stage.id).await.unwrap().is_empty());

        assert!(db.get_run("kept").await.is_ok());
        assert_eq!(db.list_stages("kept").await.unwrap().len(), 1);
        assert_eq!(db.list_findings("kept").await.unwrap().len(), 1);
        assert_eq!(db.list_events(kept_stage.id).await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn delete_unknown_run_errors() {
        let db = Database::open_in_memory().unwrap();
        assert!(db.delete_run("missing").await.is_err());
    }
}
