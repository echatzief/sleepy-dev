use anyhow::{Result, bail};

use crate::types::{GlobalSettings, Repo, Role, RoleModel, RoleModelOverrides, Run, RunStatus};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    ApprovePlan,
    EditPlan,
    PlanFeedback,
    ApproveChanges,
    RejectChanges,
    UpdatePr,
    ApprovePr,
    CancelStage,
    RetryStage,
    Abandon,
    DeleteWorkspace,
    DeleteRun,
}

impl Action {
    fn label(self) -> &'static str {
        match self {
            Action::ApprovePlan => "approve the plan",
            Action::EditPlan => "edit the plan",
            Action::PlanFeedback => "send plan feedback",
            Action::ApproveChanges => "approve the changes",
            Action::RejectChanges => "reject the changes",
            Action::UpdatePr => "edit the pull request",
            Action::ApprovePr => "approve the pull request",
            Action::CancelStage => "cancel the stage",
            Action::RetryStage => "retry the stage",
            Action::Abandon => "abandon the run",
            Action::DeleteWorkspace => "delete the workspace",
            Action::DeleteRun => "delete the run",
        }
    }
}

pub fn is_working(status: RunStatus) -> bool {
    matches!(
        status,
        RunStatus::Planning
            | RunStatus::Implementing
            | RunStatus::Reviewing
            | RunStatus::WritingPr
            | RunStatus::Pushing
    )
}

pub fn allowed(action: Action, status: RunStatus) -> bool {
    use RunStatus::*;
    match action {
        Action::ApprovePlan | Action::EditPlan | Action::PlanFeedback => {
            status == AwaitingPlanReview
        }
        Action::ApproveChanges | Action::RejectChanges => status == AwaitingChangeReview,
        Action::UpdatePr | Action::ApprovePr => status == AwaitingPrApproval,
        Action::CancelStage => is_working(status),
        Action::RetryStage => status == Failed,
        Action::Abandon => !matches!(status, Completed | Abandoned),
        Action::DeleteWorkspace => matches!(status, Completed | Failed | Abandoned),
        Action::DeleteRun => matches!(status, Completed | Abandoned),
    }
}

pub fn check(action: Action, run: &Run) -> Result<()> {
    if !allowed(action, run.status) {
        bail!(
            "cannot {}: the run is {}",
            action.label(),
            status_label(run.status)
        );
    }
    Ok(())
}

pub fn status_label(status: RunStatus) -> &'static str {
    match status {
        RunStatus::Planning => "planning",
        RunStatus::AwaitingPlanReview => "waiting for plan review",
        RunStatus::Implementing => "implementing",
        RunStatus::Reviewing => "reviewing",
        RunStatus::AwaitingChangeReview => "waiting for change review",
        RunStatus::WritingPr => "writing the pull request",
        RunStatus::AwaitingPrApproval => "waiting for pull request approval",
        RunStatus::Pushing => "pushing",
        RunStatus::Completed => "completed",
        RunStatus::Failed => "failed",
        RunStatus::Abandoned => "abandoned",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewNext {
    Pass(u32),
    Done { cap_hit: bool },
}

/// Review-loop rule. `completed_pass` is 0 right after the implementer. A pass is clean when it
/// reports no `fixed`/`open` findings and its validation passed. Stop at the first clean pass or
/// when `max_passes` passes ran.
pub fn review_next(completed_pass: u32, clean: bool, max_passes: u32) -> ReviewNext {
    if completed_pass > 0 && clean {
        return ReviewNext::Done { cap_hit: false };
    }
    if completed_pass >= max_passes {
        return ReviewNext::Done {
            cap_hit: completed_pass > 0,
        };
    }
    ReviewNext::Pass(completed_pass + 1)
}

pub fn effective_max_passes(global: &GlobalSettings, repo: &Repo, run: &Run) -> u32 {
    run.overrides
        .review_max_passes
        .or(repo.settings.review_max_passes)
        .unwrap_or(global.review_max_passes)
}

fn role_override(o: &RoleModelOverrides, role: Role) -> Option<&RoleModel> {
    match role {
        Role::Planner => o.planner.as_ref(),
        Role::Implementer => o.implementer.as_ref(),
        Role::Reviewer => o.reviewer.as_ref(),
        Role::PrWriter => o.pr_writer.as_ref(),
    }
}

pub fn effective_role_model(
    global: &GlobalSettings,
    repo: &Repo,
    run: &Run,
    role: Role,
) -> RoleModel {
    role_override(&run.overrides.roles, role)
        .or_else(|| role_override(&repo.settings.roles, role))
        .cloned()
        .unwrap_or_else(|| match role {
            Role::Planner => global.roles.planner.clone(),
            Role::Implementer => global.roles.implementer.clone(),
            Role::Reviewer => global.roles.reviewer.clone(),
            Role::PrWriter => global.roles.pr_writer.clone(),
        })
}

pub fn run_title(title: Option<&str>, prompt: &str) -> String {
    if let Some(t) = title.map(str::trim).filter(|t| !t.is_empty()) {
        return t.to_owned();
    }
    let line = prompt
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("Untitled run");
    if line.chars().count() <= 80 {
        return line.to_owned();
    }
    let cut: String = line.chars().take(79).collect();
    format!("{}…", cut.trim_end())
}

pub fn slugify(text: &str) -> String {
    let mut slug = String::new();
    for c in text.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
        if slug.len() >= 40 {
            break;
        }
    }
    slug.truncate(40);
    let slug = slug.trim_matches('-');
    if slug.is_empty() {
        "run".to_owned()
    } else {
        slug.to_owned()
    }
}

pub fn branch_name(pattern: &str, id: &str, slug: &str, change_type: &str) -> Result<String> {
    let name = pattern
        .trim()
        .replace("{id}", id)
        .replace("{slug}", slug)
        .replace("{type}", change_type);
    validate_branch_name(&name)?;
    Ok(name)
}

pub fn validate_branch_pattern(pattern: &str) -> Result<()> {
    if !pattern.contains("{id}") && !pattern.contains("{slug}") {
        bail!("branch pattern `{pattern}` must contain {{id}} or {{slug}}");
    }
    branch_name(pattern, "abc123", "slug", "feature").map(|_| ())
}

fn validate_branch_name(name: &str) -> Result<()> {
    let bad = name.is_empty()
        || name.starts_with(['-', '/', '.'])
        || name.ends_with(['/', '.'])
        || name.ends_with(".lock")
        || name.contains("..")
        || name.contains("//")
        || name.contains("@{")
        || name == "@"
        || name
            .split('/')
            .any(|c| c.starts_with('.') || c.ends_with(".lock"))
        || name
            .chars()
            .any(|c| c.is_ascii_control() || c.is_whitespace() || "~^:?*[\\{}".contains(c));
    if bad {
        bail!("`{name}` is not a valid git branch name");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delete_run_only_for_completed_or_abandoned() {
        use RunStatus::*;
        for status in [Completed, Abandoned] {
            assert!(allowed(Action::DeleteRun, status), "{status:?}");
        }
        for status in [
            Planning,
            AwaitingPlanReview,
            Implementing,
            Reviewing,
            AwaitingChangeReview,
            WritingPr,
            AwaitingPrApproval,
            Pushing,
            Failed,
        ] {
            assert!(!allowed(Action::DeleteRun, status), "{status:?}");
        }
    }
}
