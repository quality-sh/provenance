use super::support::{
    create_requirement, create_rule, diagnostic, diagnostic_for_field, git, init, provenance,
    REQUIREMENTS_SHARD, RULES_SHARD,
};
use provenance_macros::verifies;
use serde_json::{json, Value};

fn commit(repository: &std::path::Path, message: &str) {
    git(repository, &["add", "."]);
    git(repository, &["commit", "-m", message]);
}

fn check(repository: &std::path::Path) -> std::process::Output {
    provenance()
        .args([
            "check",
            "--repo",
            repository.to_str().unwrap(),
            "--format",
            "json",
        ])
        .output()
        .unwrap()
}

fn statements(report: &Value) -> &Value {
    report["categories"]
        .as_array()
        .unwrap()
        .iter()
        .find(|category| category["category"] == "statements")
        .unwrap()
}

fn diagnostics(report: &Value) -> Value {
    Value::Array(
        statements(report)["findings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|finding| finding["detail"].clone())
            .collect(),
    )
}

fn rewrite_field(repository: &std::path::Path, shard: &str, id: &str, field: &str, value: &str) {
    let path = repository.join(shard);
    let contents = std::fs::read_to_string(&path).unwrap();
    let rewritten = contents
        .lines()
        .map(|line| {
            let mut record: Value = serde_json::from_str(line).unwrap();
            if record["id"] == id {
                record[field] = json!(value);
            }
            serde_json::to_string(&record).unwrap()
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    std::fs::write(path, rewritten).unwrap();
}

fn rewrite_statement(repository: &std::path::Path, shard: &str, id: &str, statement: &str) {
    rewrite_field(repository, shard, id, "statement", statement);
}

#[test]
#[verifies("rule_ste_manual_changed_statement_report", examples)]
fn check_reports_only_new_and_statement_changed_records_against_git_head() {
    let directory = tempfile::tempdir().unwrap();
    let repo = directory.path();
    git(repo, &["init", "--initial-branch", "main"]);
    git(repo, &["config", "user.email", "test@example.test"]);
    git(repo, &["config", "user.name", "Test"]);
    init(repo);
    create_requirement(repo, "req_legacy", "Legacy statement");
    create_requirement(repo, "req_changed", "Original statement");
    commit(repo, "base");
    rewrite_statement(repo, REQUIREMENTS_SHARD, "req_legacy", "Legacy; invalid");
    commit(repo, "pin legacy invalid text");

    rewrite_statement(repo, REQUIREMENTS_SHARD, "req_changed", "Café; changed");
    create_rule(repo, "rule_added", "Rule added");
    rewrite_statement(repo, RULES_SHARD, "rule_added", "Rule; added");
    let output = check(repo);

    assert!(output.status.success(), "manual findings are informational");
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(statements(&report)["status"], "findings");
    assert_eq!(
        diagnostics(&report),
        json!([
            diagnostic("requirement", "req_changed", 5),
            diagnostic("rule", "rule_added", 4)
        ])
    );
}

#[test]
#[verifies("rule_ste_manual_changed_statement_report", examples)]
fn clean_repository_check_is_successful_and_has_no_statement_diagnostics() {
    let directory = tempfile::tempdir().unwrap();
    let repo = directory.path();
    git(repo, &["init", "--initial-branch", "main"]);
    git(repo, &["config", "user.email", "test@example.test"]);
    git(repo, &["config", "user.name", "Test"]);
    init(repo);
    create_requirement(repo, "req_clean", "Clean statement");
    commit(repo, "base");

    let first = check(repo);
    let second = check(repo);

    assert!(first.status.success());
    assert_eq!(first.stdout, second.stdout);
    let report: Value = serde_json::from_slice(&first.stdout).unwrap();
    assert_eq!(statements(&report)["status"], "passed");
    assert_eq!(diagnostics(&report), json!([]));
}

#[test]
#[verifies("rule_ste_manual_changed_statement_report", examples)]
fn repository_without_git_head_reports_no_statement_diagnostics() {
    let directory = tempfile::tempdir().unwrap();
    let repo = directory.path();
    git(repo, &["init", "--initial-branch", "main"]);
    init(repo);
    create_requirement(repo, "req_unborn", "Clean statement");
    rewrite_statement(repo, REQUIREMENTS_SHARD, "req_unborn", "Changed; statement");

    let output = check(repo);

    assert!(output.status.success());
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(statements(&report)["status"], "passed");
    assert_eq!(diagnostics(&report), json!([]));
}

#[test]
#[verifies("rule_ste_manual_changed_statement_report", examples)]
fn check_reports_requirement_and_rule_description_findings_against_git_head() {
    let directory = tempfile::tempdir().unwrap();
    let repo = directory.path();
    git(repo, &["init", "--initial-branch", "main"]);
    git(repo, &["config", "user.email", "test@example.test"]);
    git(repo, &["config", "user.name", "Test"]);
    init(repo);
    create_requirement(repo, "req_desc", "Clean statement.");
    create_rule(repo, "rule_desc", "Clean rule.");
    commit(repo, "base");

    rewrite_field(
        repo,
        REQUIREMENTS_SHARD,
        "req_desc",
        "description",
        "Café; description.",
    );
    rewrite_field(
        repo,
        RULES_SHARD,
        "rule_desc",
        "description",
        "Rule; description.",
    );

    let output = check(repo);
    assert!(output.status.success(), "manual findings are informational");
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(statements(&report)["status"], "findings");
    assert_eq!(
        diagnostics(&report),
        json!([
            diagnostic_for_field("requirement", "req_desc", "description", 5),
            diagnostic_for_field("rule", "rule_desc", "description", 4),
        ])
    );

    rewrite_field(
        repo,
        REQUIREMENTS_SHARD,
        "req_desc",
        "description",
        "The description is clean.",
    );
    rewrite_field(
        repo,
        RULES_SHARD,
        "rule_desc",
        "description",
        "The rule description is clean.",
    );

    let clean = check(repo);
    assert!(clean.status.success());
    let clean_report: Value = serde_json::from_slice(&clean.stdout).unwrap();
    assert_eq!(statements(&clean_report)["status"], "passed");
    assert_eq!(diagnostics(&clean_report), json!([]));
}
