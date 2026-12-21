use crate::ci::{detect_platform, CiPlatform};
use crate::diff_summary::DiffCounts;
use crate::observer_client::{ChangePlan, ExecutionQueued, ExecutionSummary, PlanProgress};
use crate::pr_preview::PrPreviewLabels;
use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy)]
pub enum OutputSink {
    GithubOutput,
    GitlabDotenv,
    AzureLogging,
    BitbucketStorage,
    Stdout,
}

pub fn detect_sink(platform: CiPlatform) -> OutputSink {
    match platform {
        CiPlatform::Github => OutputSink::GithubOutput,
        CiPlatform::Gitlab => OutputSink::GitlabDotenv,
        CiPlatform::Azure => OutputSink::AzureLogging,
        CiPlatform::Bitbucket => OutputSink::BitbucketStorage,
        CiPlatform::Local => OutputSink::Stdout,
    }
}

fn format_azure_line(key: &str, value: &str) -> String {
    format!("##vso[task.setvariable variable={key}]{value}")
}

fn append_kv_file(path: &str, pairs: &[(&str, String)]) -> io::Result<()> {
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    for (key, value) in pairs {
        writeln!(file, "{key}={value}")?;
    }
    Ok(())
}

fn write_outputs(sink: OutputSink, pairs: &[(&str, String)]) -> io::Result<()> {
    match sink {
        OutputSink::GithubOutput => match std::env::var("GITHUB_OUTPUT") {
            Ok(path) => append_kv_file(&path, pairs),
            // A second JSON line breaks `json.load` on the primary document (#264).
            Err(_) => Ok(()),
        },
        OutputSink::GitlabDotenv => match std::env::var("DESLICER_DOTENV_PATH") {
            Ok(path) => append_kv_file(&path, pairs),
            Err(_) => Ok(()),
        },
        OutputSink::AzureLogging => {
            let mut stdout = io::stdout();
            for (key, value) in pairs {
                writeln!(stdout, "{}", format_azure_line(key, value))?;
            }
            Ok(())
        }
        OutputSink::BitbucketStorage => {
            let dir = std::env::var("BITBUCKET_PIPE_STORAGE_DIR").unwrap_or_else(|_| ".".into());
            let path = PathBuf::from(dir).join("deslicer-output.env");
            append_kv_file(&path.to_string_lossy(), pairs)
        }
        // Local runs already printed the primary document. Do not add another.
        OutputSink::Stdout => Ok(()),
    }
}

fn append_github_step_summary(markdown: &str) -> io::Result<()> {
    if markdown.trim().is_empty() {
        return Ok(());
    }
    let path = match std::env::var("GITHUB_STEP_SUMMARY") {
        Ok(path) => path,
        Err(_) => return Ok(()),
    };
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(file, "{markdown}")?;
    Ok(())
}

fn emit_to_sink(pairs: &[(&str, String)]) -> i32 {
    emit_to_sink_with_fallback(pairs, true)
}

fn emit_to_sink_with_fallback(pairs: &[(&str, String)], stdout_fallback: bool) -> i32 {
    let platform = detect_platform(None);
    let sink = detect_sink(platform);
    if !stdout_fallback {
        match sink {
            OutputSink::Stdout => return 0,
            OutputSink::GithubOutput if std::env::var("GITHUB_OUTPUT").is_err() => return 0,
            OutputSink::GitlabDotenv if std::env::var("DESLICER_DOTENV_PATH").is_err() => return 0,
            _ => {}
        }
    }
    match write_outputs(sink, pairs) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("output write failed: {e}");
            1
        }
    }
}

pub fn emit_message(key_values: &[(&str, String)]) -> i32 {
    emit_to_sink(key_values)
}

pub fn diff_count_pairs(counts: &DiffCounts) -> Vec<(&'static str, String)> {
    vec![
        ("diff_total", counts.total.to_string()),
        ("diff_additions", counts.additions.to_string()),
        ("diff_modifications", counts.modifications.to_string()),
        ("diff_deletions", counts.deletions.to_string()),
        ("diff_has_destructive", counts.has_destructive.to_string()),
    ]
}

pub fn emit_diff_counts(counts: &DiffCounts) -> i32 {
    emit_to_sink(&diff_count_pairs(counts))
}

const ALREADY_SYNCED_SUMMARY: &str =
    "No change plan required. Compiled settings already match the host.";

fn is_already_synced(status: &str) -> bool {
    status == "no_changes"
}

fn plan_summary_markdown(
    title: &str,
    plan: &ChangePlan,
    diff: Option<&DiffCounts>,
    preview: Option<&PrPreviewLabels>,
) -> String {
    let mut lines = vec![
        format!("## {title}"),
        String::new(),
        format!("| Field | Value |"),
        format!("| --- | --- |"),
        format!("| Plan ID | `{}` |", plan.external_id()),
        format!("| Row ID | `{}` |", plan.id),
        format!("| Status | **{}** |", plan.status),
    ];
    if is_already_synced(&plan.status) {
        lines.push("| Outcome | No change plan required |".to_string());
    }
    let summary = plan.display_summary();
    if !summary.is_empty() {
        lines.push(format!("| Summary | {summary} |"));
    }
    if let Some(counts) = diff {
        lines.push(format!(
            "| Changes | {} (+{} / ~{} / -{}) |",
            counts.total, counts.additions, counts.modifications, counts.deletions
        ));
        if counts.has_destructive {
            lines.push("| Destructive | yes |".to_string());
        }
    }
    let mut body = lines.join("\n");
    if is_already_synced(&plan.status) {
        body.push_str("\n\n");
        body.push_str(ALREADY_SYNCED_SUMMARY);
        body.push_str(" There is nothing to approve or run.");
    }
    if let Some(labels) = preview {
        body.push_str("\n\n");
        body.push_str(&labels.markdown_section());
    }
    body
}

pub fn pr_preview_pairs(labels: &PrPreviewLabels) -> Vec<(&'static str, String)> {
    vec![
        ("pr_touched_apps", labels.pr_touched_apps.join(",")),
        (
            "also_still_drifted_apps",
            labels.also_still_drifted_apps.join(","),
        ),
        ("pr_preview_summary", labels.human_summary()),
    ]
}

pub fn emit_change_plan(plan: &ChangePlan) -> i32 {
    emit_change_plan_with_diff(plan, None, None)
}

pub fn emit_change_plan_with_diff(
    plan: &ChangePlan,
    diff: Option<&DiffCounts>,
    preview: Option<&PrPreviewLabels>,
) -> i32 {
    let mut doc = crate::plan_next::change_plan_success_doc(plan);
    if crate::idempotency::take_replayed() {
        if let Some(obj) = doc.as_object_mut() {
            obj.insert("replayed".into(), serde_json::json!(true));
        }
    }
    let _ = crate::json_doc::print_success_compact(&doc);
    emit_plan_metadata(plan, diff, preview, true)
}

/// Preserve CI outputs without adding JSON records to a human-readable display.
pub fn emit_change_plan_ci_outputs(plan: &ChangePlan) -> i32 {
    emit_plan_metadata(plan, None, None, false)
}

fn emit_plan_metadata(
    plan: &ChangePlan,
    diff: Option<&DiffCounts>,
    preview: Option<&PrPreviewLabels>,
    stdout_fallback: bool,
) -> i32 {
    let summary = if is_already_synced(&plan.status) {
        ALREADY_SYNCED_SUMMARY.to_string()
    } else if let Some(labels) = preview.filter(|value| !value.is_empty()) {
        let base = if let Some(counts) = diff {
            counts.human_summary()
        } else {
            plan.display_summary()
        };
        if base.is_empty() {
            labels.human_summary()
        } else {
            format!("{base}; {}", labels.human_summary())
        }
    } else if let Some(counts) = diff {
        counts.human_summary()
    } else {
        plan.display_summary()
    };
    let mut pairs = vec![
        ("plan_id", plan.external_id().to_string()),
        ("plan_row_id", plan.id.clone()),
        ("plan_status", plan.status.clone()),
        ("plan_summary", summary),
    ];
    if is_already_synced(&plan.status) {
        pairs.push(("plan_outcome", "already_synced".to_string()));
    }
    if let Some(counts) = diff {
        pairs.extend(diff_count_pairs(counts));
    }
    if let Some(labels) = preview {
        pairs.extend(pr_preview_pairs(labels));
    }
    let _ =
        append_github_step_summary(&plan_summary_markdown("Deslicer plan", plan, diff, preview));
    emit_to_sink_with_fallback(&pairs, stdout_fallback)
}

pub fn emit_change_plans(plans: &[ChangePlan]) -> i32 {
    if let [plan] = plans {
        return emit_change_plan(plan);
    }
    let _ = crate::json_doc::print_success_compact(plans);
    let plan_ids: Vec<String> = plans
        .iter()
        .map(|plan| plan.external_id().to_string())
        .collect();
    let first = plans.first();
    let pairs = vec![
        (
            "plan_id",
            first
                .map(ChangePlan::external_id)
                .unwrap_or_default()
                .to_string(),
        ),
        ("plan_ids", plan_ids.join(",")),
        ("plan_count", plans.len().to_string()),
        (
            "plan_status",
            first.map(|plan| plan.status.clone()).unwrap_or_default(),
        ),
    ];
    let _ = append_github_step_summary(&plans_summary_markdown(plans));
    emit_to_sink(&pairs)
}

fn plans_summary_markdown(plans: &[ChangePlan]) -> String {
    let mut lines = vec![
        "## Deslicer plans".to_string(),
        String::new(),
        "| Environment plan | Status |".to_string(),
        "| --- | --- |".to_string(),
    ];
    for plan in plans {
        lines.push(format!(
            "| `{}` | **{}** |",
            plan.external_id(),
            plan.status
        ));
    }
    if plans.iter().any(|plan| is_already_synced(&plan.status)) {
        lines.push(String::new());
        lines.push(ALREADY_SYNCED_SUMMARY.to_string());
    }
    lines.join("\n")
}

pub fn emit_plan_progress(progress: &PlanProgress) -> i32 {
    emit_plan_status(None, progress, None, crate::cli::LogFormat::Json)
}

pub fn emit_plan_status(
    plan: Option<&ChangePlan>,
    progress: &PlanProgress,
    diff: Option<&DiffCounts>,
    format: crate::cli::LogFormat,
) -> i32 {
    match format {
        crate::cli::LogFormat::Json => {
            let mut doc = serde_json::to_value(progress).unwrap_or_else(|_| serde_json::json!({}));
            if let (Some(obj), Some(plan)) = (doc.as_object_mut(), plan) {
                obj.insert("status".to_string(), serde_json::json!(plan.status));
            }
            let _ = crate::json_doc::print_success_compact(&doc);
        }
        crate::cli::LogFormat::Human => {
            print!("{}", human_plan_status(plan, progress));
        }
    }
    let plan_status = plan.map(|p| p.status.as_str()).unwrap_or_default();
    let plan_summary = if is_already_synced(plan_status) {
        ALREADY_SYNCED_SUMMARY.to_string()
    } else {
        plan.map(ChangePlan::display_summary).unwrap_or_default()
    };
    let mut pairs = vec![
        ("plan_id", progress.plan_id.clone()),
        ("progress_status", progress.progress_status.clone()),
        ("total_items", progress.total_items.to_string()),
        (
            "fully_completed_items",
            progress.fully_completed_items.to_string(),
        ),
        ("plan_status", plan_status.to_string()),
        ("plan_summary", plan_summary),
    ];
    if is_already_synced(plan_status) {
        pairs.push(("plan_outcome", "already_synced".to_string()));
    }
    if let Some(counts) = diff {
        pairs.extend(diff_count_pairs(counts));
    }
    if let Some(plan) = plan {
        let _ = append_github_step_summary(&plan_summary_markdown(
            "Deslicer plan status",
            plan,
            diff,
            None,
        ));
    }
    emit_to_sink(&pairs)
}

fn human_plan_status(plan: Option<&ChangePlan>, progress: &PlanProgress) -> String {
    let status = plan.map(|row| row.status.as_str()).unwrap_or("-");
    let name = plan.and_then(|row| row.name.as_deref()).unwrap_or("-");
    format!(
        "Plan ID: {}\nStatus: {status}\nName: {name}\nProgress: {} ({}/{})\n",
        progress.plan_id,
        progress.progress_status,
        progress.fully_completed_items,
        progress.total_items,
    )
}

pub fn emit_execution_queued(execution: &ExecutionQueued) -> i32 {
    let _ = crate::json_doc::print_success_compact(execution);
    let pairs = [
        ("execution_id", execution.execution_id.clone()),
        ("execution_status", execution.status.clone()),
        ("jobs_total", execution.jobs_total.to_string()),
        ("plan_id", execution.plan_id.clone().unwrap_or_default()),
    ];
    let summary = format!(
        "## Deslicer deploy queued\n\n| Field | Value |\n| --- | --- |\n| Execution | `{}` |\n| Status | **{}** |\n| Jobs | {} |",
        execution.execution_id, execution.status, execution.jobs_total
    );
    let _ = append_github_step_summary(&summary);
    emit_to_sink(&pairs)
}

pub fn emit_execution_summary(summary: &ExecutionSummary) -> i32 {
    let _ = crate::json_doc::print_success_compact(summary);
    let pairs = [
        ("execution_id", summary.execution_id.clone()),
        ("execution_status", summary.status.clone()),
        ("jobs_total", summary.jobs_total.to_string()),
        ("jobs_succeeded", summary.jobs_succeeded.to_string()),
        ("jobs_failed", summary.jobs_failed.to_string()),
    ];
    let md = format!(
        "## Deslicer deploy result\n\n| Field | Value |\n| --- | --- |\n| Execution | `{}` |\n| Status | **{}** |\n| Jobs | {}/{} succeeded |",
        summary.execution_id,
        summary.status,
        summary.jobs_succeeded,
        summary.jobs_total
    );
    let _ = append_github_step_summary(&md);
    emit_to_sink(&pairs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn format_azure_line_sets_task_variable() {
        let line = format_azure_line("plan_id", "abc-123");
        assert_eq!(line, "##vso[task.setvariable variable=plan_id]abc-123");
    }

    #[test]
    fn github_output_appends_kv() {
        let _guard = ENV_LOCK.lock().unwrap();
        let file = tempfile::NamedTempFile::new().unwrap();
        let path = file.path().to_string_lossy().into_owned();
        std::env::set_var("GITHUB_OUTPUT", &path);
        let pairs = [("plan_id", "gh-plan".to_string())];
        write_outputs(OutputSink::GithubOutput, &pairs).unwrap();
        std::env::remove_var("GITHUB_OUTPUT");
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.contains("plan_id=gh-plan"));
    }

    #[test]
    fn gitlab_dotenv_appends_kv() {
        let _guard = ENV_LOCK.lock().unwrap();
        let file = tempfile::NamedTempFile::new().unwrap();
        let path = file.path().to_string_lossy().into_owned();
        std::env::set_var("DESLICER_DOTENV_PATH", &path);
        let pairs = [("plan_status", "approved".to_string())];
        write_outputs(OutputSink::GitlabDotenv, &pairs).unwrap();
        std::env::remove_var("DESLICER_DOTENV_PATH");
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.contains("plan_status=approved"));
    }

    #[test]
    fn github_missing_env_does_not_require_a_stdout_fallback() {
        let _guard = ENV_LOCK.lock().unwrap();
        std::env::remove_var("GITHUB_OUTPUT");
        let pairs = [("plan_id", "fallback".to_string())];
        write_outputs(OutputSink::GithubOutput, &pairs).unwrap();
        write_outputs(OutputSink::Stdout, &pairs).unwrap();
    }

    #[test]
    fn step_summary_appends_markdown() {
        let _guard = ENV_LOCK.lock().unwrap();
        let file = tempfile::NamedTempFile::new().unwrap();
        let path = file.path().to_string_lossy().into_owned();
        std::env::set_var("GITHUB_STEP_SUMMARY", &path);
        let plan = ChangePlan {
            id: "row".into(),
            plan_id: Some("ext".into()),
            status: "pending_approval".into(),
            name: None,
            summary: None,
            created_at: None,
            updated_at: None,
        };
        let _ = append_github_step_summary(&plan_summary_markdown("Test", &plan, None, None));
        std::env::remove_var("GITHUB_STEP_SUMMARY");
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.contains("pending_approval"));
        assert!(content.contains("ext"));
    }

    #[test]
    fn step_summary_includes_pr_preview_labels() {
        let labels = PrPreviewLabels {
            pr_touched_apps: vec!["demo_ci_app".into()],
            also_still_drifted_apps: vec!["TA-linux".into()],
        };
        let plan = ChangePlan {
            id: "row".into(),
            plan_id: Some("ext".into()),
            status: "pending_approval".into(),
            name: None,
            summary: None,
            created_at: None,
            updated_at: None,
        };
        let markdown = plan_summary_markdown("Test", &plan, None, Some(&labels));
        assert!(markdown.contains("This PR touches"));
        assert!(markdown.contains("demo_ci_app"));
        assert!(markdown.contains("Also still drifted"));
        assert!(markdown.contains("TA-linux"));
    }

    #[test]
    fn plans_summary_lists_each_plan() {
        let plans = [
            ChangePlan {
                id: "row-1".into(),
                plan_id: Some("ext-1".into()),
                status: "draft".into(),
                name: None,
                summary: None,
                created_at: None,
                updated_at: None,
            },
            ChangePlan {
                id: "row-2".into(),
                plan_id: Some("ext-2".into()),
                status: "pending_approval".into(),
                name: None,
                summary: None,
                created_at: None,
                updated_at: None,
            },
        ];
        let markdown = plans_summary_markdown(&plans);
        assert!(markdown.contains("ext-1"));
        assert!(markdown.contains("ext-2"));
    }

    #[test]
    fn human_status_names_plan_and_progress() {
        let plan = ChangePlan {
            id: "row".into(),
            plan_id: Some("ext".into()),
            status: "pending_approval".into(),
            name: Some("workers".into()),
            summary: None,
            created_at: None,
            updated_at: None,
        };
        let progress = PlanProgress {
            plan_id: "ext".into(),
            progress_status: "partial".into(),
            total_items: 3,
            fully_completed_items: 1,
        };
        let text = human_plan_status(Some(&plan), &progress);
        assert!(text.contains("Plan ID: ext"));
        assert!(text.contains("Status: pending_approval"));
        assert!(text.contains("Name: workers"));
        assert!(text.contains("Progress: partial (1/3)"));
        assert!(!text.contains('{'));
    }

    #[test]
    fn already_synced_summary_names_the_outcome() {
        let plan = ChangePlan {
            id: "row".into(),
            plan_id: Some("ext".into()),
            status: "no_changes".into(),
            name: None,
            summary: None,
            created_at: None,
            updated_at: None,
        };
        let markdown = plan_summary_markdown("Deslicer plan", &plan, None, None);
        assert!(markdown.contains("No change plan required"));
        assert!(markdown.contains(ALREADY_SYNCED_SUMMARY));
        assert!(markdown.contains("nothing to approve"));
    }
}
