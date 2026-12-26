//! Direct Requirement and Rule writes apply the deterministic writing gate.

use assert_cmd::Command;
use predicates::prelude::PredicateBooleanExt;
use predicates::str::contains;
use provenance_macros::verifies;

fn provenance() -> Command {
    Command::new(assert_cmd::cargo::cargo_bin!("provenance"))
}

fn initialized_repo() -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    provenance()
        .args([
            "init",
            "--path",
            repo.path().to_str().unwrap(),
            "--scope",
            "default",
            "--path-prefix",
            ".",
        ])
        .assert()
        .success();
    repo
}

fn export(repo: &tempfile::TempDir) -> String {
    let output = provenance()
        .args([
            "export",
            "--repo",
            repo.path().to_str().unwrap(),
            "--scope",
            "default",
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap()
}

#[test]
#[verifies("rule_ste_direct_statement_write_gate", examples)]
fn requirement_creation_rejects_a_deterministic_violation_without_writing_the_record() {
    let repo = initialized_repo();

    provenance()
        .args([
            "req_rejected",
            "create",
            "--type",
            "requirement",
            "--repo",
            repo.path().to_str().unwrap(),
            "--scope",
            "default",
            "--statement",
            "Stop; then continue",
        ])
        .assert()
        .failure()
        .stderr(
            contains(r#""kind":"statement_invalid""#)
                .and(contains(r#""standard":"ASD-STE100""#))
                .and(contains(r#""issue":9"#))
                .and(contains(r#""rule":"8.1""#))
                .and(contains(r#""end":5,"start":4"#)),
        );

    assert!(!export(&repo).contains("req_rejected"));
}

#[test]
#[verifies("rule_ste_direct_statement_write_gate", examples)]
fn rule_creation_rejects_a_deterministic_violation_without_writing_the_record() {
    let repo = initialized_repo();
    provenance()
        .args([
            "req_anchor",
            "create",
            "--type",
            "requirement",
            "--repo",
            repo.path().to_str().unwrap(),
            "--scope",
            "default",
            "--statement",
            "The anchor requirement holds",
        ])
        .assert()
        .success();

    provenance()
        .args([
            "rule_rejected",
            "create",
            "--type",
            "rule",
            "--repo",
            repo.path().to_str().unwrap(),
            "--scope",
            "default",
            "--requirement-id",
            "req_anchor",
            "--statement",
            "Use one sentence; do not join two",
            "--status",
            "active",
        ])
        .assert()
        .failure()
        .stderr(
            contains(r#""kind":"statement_invalid""#)
                .and(contains(r#""standard":"ASD-STE100""#))
                .and(contains(r#""issue":9"#))
                .and(contains(r#""rule":"8.1""#))
                .and(contains(r#""end":17,"start":16"#)),
        );

    Command::cargo_bin("provenance")
        .unwrap()
        .args([
            "api",
            "rules",
            "--repo",
            repo.path().to_str().unwrap(),
            "--scope",
            "default",
            "--format",
            "json",
        ])
        .assert()
        .success()
        .stdout(predicates::str::contains("rule_rejected").not());
}

#[test]
#[verifies("rule_ste_direct_statement_write_gate", examples)]
fn requirement_create_and_update_reject_invalid_descriptions_with_description_field() {
    let repo = initialized_repo();
    let root = repo.path().to_str().unwrap();

    provenance()
        .args([
            "req_desc_bad",
            "create",
            "--type",
            "requirement",
            "--repo",
            root,
            "--scope",
            "default",
            "--statement",
            "The system keeps the data.",
            "--description",
            "Stop; then continue.",
        ])
        .assert()
        .failure()
        .stderr(
            contains(r#""kind":"statement_invalid""#)
                .and(contains(r#""field":"description""#))
                .and(contains(r#""rule":"8.1""#)),
        );
    assert!(!export(&repo).contains("req_desc_bad"));

    provenance()
        .args([
            "req_valid",
            "create",
            "--type",
            "requirement",
            "--repo",
            root,
            "--scope",
            "default",
            "--statement",
            "The system keeps the data.",
            "--description",
            "The system writes valid records.",
        ])
        .assert()
        .success();

    let get_output = provenance()
        .args([
            "req_valid",
            "get",
            "--repo",
            root,
            "--scope",
            "default",
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    assert!(get_output.status.success());
    let req_json: serde_json::Value = serde_json::from_slice(&get_output.stdout).unwrap();
    let etag = req_json["record"]["value"]["edit"]["etag"]
        .as_str()
        .or_else(|| req_json["edit"]["etag"].as_str())
        .unwrap_or_else(|| panic!("expected edit.etag in get response: {req_json}"))
        .to_owned();

    let long_sentence =
        "The system stores one record for each event and then writes the full copy to the local archive folder before it sends the final status response back.";
    provenance()
        .args([
            "req_valid",
            "update",
            "--repo",
            root,
            "--scope",
            "default",
            "--if-match",
            &etag,
            "--description",
            long_sentence,
        ])
        .assert()
        .failure()
        .stderr(
            contains(r#""kind":"statement_invalid""#)
                .and(contains(r#""field":"description""#))
                .and(contains(r#""rule":"6.3""#)),
        );

    provenance()
        .args([
            "req_valid",
            "update",
            "--repo",
            root,
            "--scope",
            "default",
            "--if-match",
            &etag,
            "--description",
            "The system keeps the updated records.",
        ])
        .assert()
        .success();
}

#[test]
#[verifies("rule_ste_direct_statement_write_gate", examples)]
fn rule_create_and_update_reject_invalid_descriptions_with_description_field() {
    let repo = initialized_repo();
    let root = repo.path().to_str().unwrap();

    provenance()
        .args([
            "req_valid",
            "create",
            "--type",
            "requirement",
            "--repo",
            root,
            "--scope",
            "default",
            "--statement",
            "The system keeps the data.",
        ])
        .assert()
        .success();

    provenance()
        .args([
            "rule_desc_bad",
            "create",
            "--type",
            "rule",
            "--repo",
            root,
            "--scope",
            "default",
            "--requirement-id",
            "req_valid",
            "--statement",
            "The check runs before write.",
            "--description",
            "One. Two. Three. Four. Five. Six. Seven.",
        ])
        .assert()
        .failure()
        .stderr(
            contains(r#""kind":"statement_invalid""#)
                .and(contains(r#""field":"description""#))
                .and(contains(r#""rule":"6.6""#)),
        );

    provenance()
        .args([
            "rule_valid",
            "create",
            "--type",
            "rule",
            "--repo",
            root,
            "--scope",
            "default",
            "--requirement-id",
            "req_valid",
            "--statement",
            "The check runs before write.",
            "--description",
            "The check stops invalid text.",
        ])
        .assert()
        .success();

    provenance()
        .args([
            "rule_valid",
            "update",
            "--repo",
            root,
            "--scope",
            "default",
            "--description",
            "Stop; do not write.",
        ])
        .assert()
        .failure()
        .stderr(
            contains(r#""kind":"statement_invalid""#)
                .and(contains(r#""field":"description""#))
                .and(contains(r#""rule":"8.1""#)),
        );

    provenance()
        .args([
            "rule_valid",
            "update",
            "--repo",
            root,
            "--scope",
            "default",
            "--description",
            "The updated check stops invalid text.",
        ])
        .assert()
        .success();
}
