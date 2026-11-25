//! Task messages sent as the first prompt of each agent stage, plus the strict output contract and
//! the artifact-fix follow-up.

use std::fmt::Write as _;

use crate::runtime::CONTAINER_ARTIFACTS;
use crate::types::{ChangeFeedback, DiffSide, Finding, FindingStatus, Severity, ValidationResult};

/// Artifact file names under `/jobless-developer/run` (host: `runs/<id>/artifacts`).
pub const PLAN_FILE: &str = "plan.md";
pub const IMPLEMENTATION_SUMMARY_FILE: &str = "implementation-summary.md";
pub const VALIDATION_COMMANDS_FILE: &str = "validation-commands.json";
pub const PR_FILE: &str = "pr.json";

pub fn findings_file(pass: u32) -> String {
    format!("findings-pass-{pass}.json")
}

pub fn review_summary_file(pass: u32) -> String {
    format!("review-summary-pass-{pass}.md")
}

/// Diffs longer than this are truncated in task messages (agents can run `git diff` themselves).
pub const DIFF_LIMIT: usize = 60_000;
/// Validation output carried into prompts.
const VALIDATION_OUTPUT_LIMIT: usize = 6_000;

/// Inputs shared by all stages.
#[derive(Debug, Clone)]
pub struct RunContext {
    pub title: String,
    pub prompt: String,
    pub base_branch: String,
    pub base_sha: String,
    pub branch: String,
}

#[derive(Debug, Clone, Default)]
pub struct PlannerInput {
    /// Latest plan version when revising.
    pub previous_plan: Option<String>,
    /// Plan-review feedback.
    pub plan_feedback: Option<String>,
    /// Change-review feedback that sent the run back to planning.
    pub change_feedback: Option<ChangeFeedback>,
    /// Current diff vs base when the branch already has changes.
    pub diff: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ImplementerInput {
    pub plan: String,
    /// Feedback from the user's change review (rejection to the implementer).
    pub change_feedback: Option<ChangeFeedback>,
    /// Current diff vs base when the branch already has changes.
    pub diff: Option<String>,
    /// Required checks the host runs afterwards; empty → the agent reports its own.
    pub validation_commands: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ReviewerInput {
    pub plan: String,
    pub pass: u32,
    pub max_passes: u32,
    pub diff: String,
    /// Findings of earlier passes in this review loop.
    pub previous_findings: Vec<Finding>,
    /// Failed checks of the previous stage (implementer or previous pass).
    pub validation_failures: Vec<ValidationResult>,
    /// The user's latest change-review feedback, if the loop follows a rejection.
    pub change_feedback: Option<ChangeFeedback>,
    pub validation_commands: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct PrWriterInput {
    pub plan: String,
    pub diff: String,
    /// Findings of the last review pass still `open`.
    pub open_findings: Vec<Finding>,
    /// Latest validation results.
    pub validations: Vec<ValidationResult>,
}

pub fn planner_task(run: &RunContext, input: &PlannerInput) -> String {
    let mut m = String::new();
    let revising = input.previous_plan.is_some();
    if revising {
        m.push_str("# Task: revise the implementation plan\n\n");
    } else {
        m.push_str("# Task: write an implementation plan\n\n");
    }
    request_section(&mut m, run);
    if let Some(plan) = &input.previous_plan {
        let _ = write!(m, "## Previous plan\n\n{}\n\n", fenced(plan, "markdown"));
    }
    if let Some(fb) = input
        .plan_feedback
        .as_deref()
        .filter(|f| !f.trim().is_empty())
    {
        let _ = write!(
            m,
            "## Reviewer feedback on the previous plan\n\nThe human reviewer asked for these changes. Address every point.\n\n{}\n\n",
            quote(fb)
        );
    }
    if let Some(fb) = &input.change_feedback {
        m.push_str("## Feedback on the implemented change\n\nThe human reviewed the implementation of the previous plan and sent the run back to planning. The branch keeps the existing implementation; the new plan describes how to get from the current state of the branch to the desired result.\n\n");
        change_feedback_section(&mut m, fb);
    }
    if let Some(diff) = &input.diff {
        diff_section(&mut m, "Current changes on the branch", diff, &run.base_sha);
    }
    m.push_str("## Instructions\n\n");
    if revising {
        m.push_str("Produce a complete, self-contained new version of the plan (not a delta) that incorporates the feedback. Keep the parts of the previous plan that remain valid.\n");
    } else {
        m.push_str("Investigate the repository and write the plan.\n");
    }
    m.push_str("Do not modify repository files.\n\n");
    let _ = write!(
        m,
        "## Output contract (required)\n\nWrite the complete plan as Markdown to `{CONTAINER_ARTIFACTS}/{PLAN_FILE}` (overwrite it if it exists). The pipeline reads only this file; your chat reply is not used.\n"
    );
    m
}

pub fn implementer_task(run: &RunContext, input: &ImplementerInput) -> String {
    let mut m = String::from("# Task: implement the approved plan\n\n");
    request_section(&mut m, run);
    let _ = write!(
        m,
        "## Approved plan\n\n{}\n\n",
        fenced(&input.plan, "markdown")
    );
    if let Some(fb) = &input.change_feedback {
        m.push_str("## Change review feedback (address all of it)\n\nThe human reviewed the current changes on the branch and requested the following. Work on top of the existing changes; keep what is good, fix what the feedback asks for.\n\n");
        change_feedback_section(&mut m, fb);
    }
    if let Some(diff) = &input.diff {
        diff_section(
            &mut m,
            "Existing changes on the branch",
            diff,
            &run.base_sha,
        );
    }
    m.push_str("## Instructions\n\nImplement the plan completely, add or update tests, and verify with the project's build, tests and linters.\n\n");
    validation_contract(&mut m, &input.validation_commands);
    let _ = write!(
        m,
        "## Output contract (required)\n\n- Write `{CONTAINER_ARTIFACTS}/{IMPLEMENTATION_SUMMARY_FILE}`: a Markdown summary of what you changed (by file), deviations from the plan and why, the verification you ran and its results, and anything the reviewer should look at closely.\n"
    );
    if input.validation_commands.is_empty() {
        validation_commands_contract(&mut m);
    }
    m.push_str("\nThe pipeline commits your changes to the run branch after you finish; do not commit yourself.\n");
    m
}

pub fn reviewer_task(run: &RunContext, input: &ReviewerInput) -> String {
    let mut m = format!(
        "# Task: review pass {} of at most {}\n\n",
        input.pass, input.max_passes
    );
    request_section(&mut m, run);
    let _ = write!(
        m,
        "## Approved plan\n\n{}\n\n",
        fenced(&input.plan, "markdown")
    );
    if let Some(fb) = &input.change_feedback {
        m.push_str("## Latest change review feedback from the human\n\nThe implementer was asked to address this; check that it was.\n\n");
        change_feedback_section(&mut m, fb);
    }
    if !input.previous_findings.is_empty() {
        m.push_str("## Findings from earlier review passes\n\nThese were reported (and `fixed` ones fixed) by earlier passes. Verify the fixes are correct; do not re-report dismissed findings unless the reason is wrong.\n\n");
        for f in &input.previous_findings {
            m.push_str(&finding_line(f));
        }
        m.push('\n');
    }
    if !input.validation_failures.is_empty() {
        m.push_str("## Failing checks from the previous stage (must be fixed)\n\n");
        validation_failures_section(&mut m, &input.validation_failures);
    }
    diff_section(&mut m, "Changes under review", &input.diff, &run.base_sha);
    m.push_str("## Instructions\n\nReview the change, fix the findings that are worth fixing, and verify with the project's build and tests.\n\n");
    validation_contract(&mut m, &input.validation_commands);
    let pass = input.pass;
    let _ = write!(
        m,
        "## Output contract (required)\n\n\
         1. Write `{CONTAINER_ARTIFACTS}/{findings}` with exactly this JSON shape:\n\n\
         ```json\n{{\"findings\": [{{\"severity\": \"critical|major|minor|nit\", \"file\": \"path/relative/to/repo\" or null, \"line\": 42 or null, \"title\": \"short title\", \"description\": \"what is wrong and why it matters\", \"status\": \"fixed|dismissed|open\", \"reason\": \"why dismissed / why still open\" or null}}]}}\n```\n\n\
         Include every finding you fixed, dismissed or left open. `reason` is required for `dismissed` and `open`. Use `{{\"findings\": []}}` if the change needs nothing.\n\
         2. Write `{CONTAINER_ARTIFACTS}/{summary}`: a short Markdown summary of the review — overall assessment, what you fixed, what remains.\n",
        findings = findings_file(pass),
        summary = review_summary_file(pass),
    );
    if input.validation_commands.is_empty() {
        validation_commands_contract(&mut m);
    }
    m.push_str("\nThe pipeline commits your fixes to the run branch after you finish; do not commit yourself.\n");
    m
}

pub fn pr_writer_task(run: &RunContext, input: &PrWriterInput) -> String {
    let mut m = String::from("# Task: write the pull request title and description\n\n");
    request_section(&mut m, run);
    let _ = write!(
        m,
        "Pull request: `{}` → `{}`.\n\n## Approved plan\n\n{}\n\n",
        run.branch,
        run.base_branch,
        fenced(&input.plan, "markdown")
    );
    if !input.validations.is_empty() {
        m.push_str("## Verification results\n\n");
        for v in &input.validations {
            let _ = writeln!(
                m,
                "- `{}` → exit code {} ({})",
                v.command,
                v.exit_code,
                if v.ok { "passed" } else { "failed" }
            );
        }
        m.push('\n');
    }
    if !input.open_findings.is_empty() {
        m.push_str("## Open review findings (mention them under notes for reviewers)\n\n");
        for f in &input.open_findings {
            m.push_str(&finding_line(f));
        }
        m.push('\n');
    }
    diff_section(&mut m, "Changes", &input.diff, &run.base_sha);
    let _ = write!(
        m,
        "## Output contract (required)\n\nWrite `{CONTAINER_ARTIFACTS}/{PR_FILE}` with exactly this JSON shape:\n\n```json\n{{\"title\": \"PR title\", \"body\": \"Markdown description\"}}\n```\n\nDo not modify repository files.\n"
    );
    m
}

/// Follow-up prompt when required artifacts are missing or invalid.
pub fn artifact_fix_message(problems: &[String]) -> String {
    let mut m = String::from(
        "The required output files are missing or invalid, so the pipeline cannot continue:\n\n",
    );
    for p in problems {
        let _ = writeln!(m, "- {p}");
    }
    m.push_str("\nFix the output files now, following the output contract from the task exactly. Do not redo the rest of the work.\n");
    m
}

// ---- sections ------------------------------------------------------------------------------------

fn request_section(m: &mut String, run: &RunContext) {
    let _ = write!(
        m,
        "## Request\n\nTitle: {}\n\n{}\n\nBase branch: `{}` (base commit `{}`); working branch: `{}`.\n\n",
        run.title,
        quote(&run.prompt),
        run.base_branch,
        run.base_sha,
        run.branch
    );
}

fn change_feedback_section(m: &mut String, fb: &ChangeFeedback) {
    if !fb.summary.trim().is_empty() {
        let _ = write!(m, "{}\n\n", quote(&fb.summary));
    }
    if !fb.comments.is_empty() {
        m.push_str("Line comments:\n\n");
        for c in &fb.comments {
            let side = match c.side {
                DiffSide::New => "new",
                DiffSide::Old => "old (removed code)",
            };
            let _ = writeln!(
                m,
                "- `{}:{}` ({side}): {}",
                c.file,
                c.line,
                c.body.trim().replace('\n', "\n  ")
            );
        }
        m.push('\n');
    }
}

fn diff_section(m: &mut String, heading: &str, diff: &str, base_sha: &str) {
    let _ = write!(
        m,
        "## {heading}\n\nAll changes relative to the base commit: run `git diff {base_sha}` in `/workspace` (includes uncommitted changes).\n\n"
    );
    if diff.trim().is_empty() {
        m.push_str("(no changes yet)\n\n");
        return;
    }
    if diff.len() <= DIFF_LIMIT {
        let _ = write!(m, "{}\n\n", fenced(diff, "diff"));
    } else {
        let mut cut = DIFF_LIMIT;
        while !diff.is_char_boundary(cut) {
            cut -= 1;
        }
        let cut = diff[..cut].rfind('\n').map_or(cut, |i| i + 1);
        let _ = write!(
            m,
            "The diff is {} bytes; only the first {} are shown. Run `git diff {base_sha}` (or `git diff --stat {base_sha}`) to see the rest.\n\n{}\n\n",
            diff.len(),
            cut,
            fenced(&diff[..cut], "diff")
        );
    }
}

fn validation_contract(m: &mut String, commands: &[String]) {
    if commands.is_empty() {
        m.push_str("No validation commands are configured for this repository: choose the relevant build/test/lint commands yourself, run them, and report them as described below.\n\n");
    } else {
        m.push_str("After you finish, the pipeline runs these required checks in `/workspace`; they must pass:\n\n");
        for c in commands {
            let _ = writeln!(m, "- `{c}`");
        }
        m.push('\n');
    }
}

fn validation_commands_contract(m: &mut String) {
    let _ = writeln!(
        m,
        "- Write `{CONTAINER_ARTIFACTS}/{VALIDATION_COMMANDS_FILE}`: a JSON array of the build/test/lint commands you ran to verify the final state, each `{{\"command\": \"<shell command run in /workspace>\", \"exitCode\": <exit code of its last run>}}`. Use `[]` only if there is genuinely nothing to run."
    );
}

fn validation_failures_section(m: &mut String, failures: &[ValidationResult]) {
    for v in failures {
        let _ = writeln!(m, "- `{}` exited with {}:", v.command, v.exit_code);
        if !v.output.trim().is_empty() {
            let _ = writeln!(
                m,
                "\n{}\n",
                fenced(tail(&v.output, VALIDATION_OUTPUT_LIMIT), "text")
            );
        }
    }
    m.push('\n');
}

fn finding_line(f: &Finding) -> String {
    let severity = match f.severity {
        Severity::Critical => "critical",
        Severity::Major => "major",
        Severity::Minor => "minor",
        Severity::Nit => "nit",
    };
    let status = match f.status {
        FindingStatus::Fixed => "fixed",
        FindingStatus::Dismissed => "dismissed",
        FindingStatus::Open => "open",
    };
    let loc = match (&f.file, f.line) {
        (Some(file), Some(line)) => format!(" `{file}:{line}`"),
        (Some(file), None) => format!(" `{file}`"),
        _ => String::new(),
    };
    let reason = f
        .reason
        .as_deref()
        .map(|r| format!(" — reason: {r}"))
        .unwrap_or_default();
    format!(
        "- pass {} [{severity}/{status}]{loc} **{}**: {}{reason}\n",
        f.pass,
        f.title,
        f.description.trim().replace('\n', " ")
    )
}

/// Markdown blockquote.
fn quote(text: &str) -> String {
    text.trim()
        .lines()
        .map(|l| {
            if l.is_empty() {
                ">".to_owned()
            } else {
                format!("> {l}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Code fence that cannot be closed by the content.
fn fenced(text: &str, lang: &str) -> String {
    let mut fence = String::from("```");
    while text.contains(&fence) {
        fence.push('`');
    }
    format!("{fence}{lang}\n{}\n{fence}", text.trim_end())
}

fn tail(s: &str, max: usize) -> &str {
    let mut start = s.len().saturating_sub(max);
    while !s.is_char_boundary(start) {
        start += 1;
    }
    &s[start..]
}
