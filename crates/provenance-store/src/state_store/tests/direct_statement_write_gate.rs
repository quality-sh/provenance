use super::{initialized_store, seeded_requirement_store};
use crate::state_store::{
    CreateRequirementInput, CreateRuleInput, RequirementClearField, RuleClearField,
    UpdateRequirementInput, UpdateRuleInput,
};
use crate::write_error::{WriteError, WriteFailure};
use provenance_core::{RequirementStatus, RuleSeverity, RuleStatus, ScopeId, StableId};
use provenance_macros::verifies;
use std::{collections::BTreeMap, path::Path};

#[test]
#[verifies("rule_ste_direct_statement_write_gate", examples)]
fn semicolon_free_requirement_and_rule_are_written() {
    let (_dir, store, scope) = initialized_store();

    let requirement = store
        .create_requirement(requirement_input(
            &scope,
            "req_clean",
            "A clean requirement",
        ))
        .unwrap();
    let rule = store
        .create_rule(rule_input(
            &scope,
            "rule_clean",
            "A clean rule",
            &requirement.id,
        ))
        .unwrap();

    assert_eq!(rule.requirement_ids, vec![requirement.id.clone()]);
    assert_eq!(store.list_requirements(&scope).unwrap(), vec![requirement]);
    assert_eq!(store.list_rules(&scope).unwrap(), vec![rule]);
}

#[test]
#[verifies("rule_ste_direct_statement_write_gate", examples)]
fn semicolon_requirement_returns_rule_8_1_details_without_changing_canonical_state() {
    let (_dir, store, scope) = initialized_store();
    let before = canonical_state(&store.layout.state_dir());

    let error = store
        .create_requirement(requirement_input(
            &scope,
            "req_rejected",
            "First clause; second clause",
        ))
        .unwrap_err();

    assert_rule_8_1_report(error, "statement", 12);
    assert_eq!(canonical_state(&store.layout.state_dir()), before);
}

#[test]
#[verifies("rule_ste_direct_statement_write_gate", examples)]
fn semicolon_rule_returns_rule_8_1_details_without_changing_canonical_state() {
    let (_dir, store, scope) = seeded_requirement_store();
    store
        .create_rule(rule_input(
            &scope,
            "rule_existing",
            "Existing relationship",
            &StableId::new("req_overtime").unwrap(),
        ))
        .unwrap();
    let before = canonical_state(&store.layout.state_dir());

    let error = store
        .create_rule(rule_input(
            &scope,
            "rule_rejected",
            "First clause; second clause",
            &StableId::new("req_overtime").unwrap(),
        ))
        .unwrap_err();

    assert_rule_8_1_report(error, "statement", 12);
    assert_eq!(canonical_state(&store.layout.state_dir()), before);
}

#[test]
#[verifies("rule_ste_direct_statement_write_gate", examples)]
fn invalid_description_rejects_requirement_and_rule_create_and_update_with_field_attribution() {
    let (_dir, store, scope) = initialized_store();
    let before = canonical_state(&store.layout.state_dir());

    let mut bad_req = requirement_input(&scope, "req_bad_desc", "A clean requirement.");
    bad_req.description = Some("First clause; second clause.".to_owned());
    let req_create_err = store.create_requirement(bad_req).unwrap_err();
    assert_rule_8_1_report(req_create_err, "description", 12);
    assert_eq!(canonical_state(&store.layout.state_dir()), before);

    let mut good_req = requirement_input(&scope, "req_clean_desc", "A clean requirement.");
    good_req.description = Some("The system writes valid records.".to_owned());
    let requirement = store.create_requirement(good_req).unwrap();

    let before_rule = canonical_state(&store.layout.state_dir());
    let mut bad_rule = rule_input(&scope, "rule_bad_desc", "A clean rule.", &requirement.id);
    bad_rule.description = Some("First clause; second clause.".to_owned());
    let rule_create_err = store.create_rule(bad_rule).unwrap_err();
    assert_rule_8_1_report(rule_create_err, "description", 12);
    assert_eq!(canonical_state(&store.layout.state_dir()), before_rule);

    let mut good_rule = rule_input(&scope, "rule_clean_desc", "A clean rule.", &requirement.id);
    good_rule.description = Some("The check runs before write.".to_owned());
    let rule = store.create_rule(good_rule).unwrap();

    let before_updates = canonical_state(&store.layout.state_dir());
    let req_update_err = store
        .update_requirement(UpdateRequirementInput {
            archived_in_commit: None,
            scope_id: scope.clone(),
            id: requirement.id.clone(),
            expected_etag: None,
            declared_by: None,
            statement: None,
            description: Some("Updated; invalid.".to_owned()),
            status: None,
            clear_fields: Vec::new(),
        })
        .unwrap_err();
    assert_rule_8_1_report(req_update_err, "description", 7);
    assert_eq!(canonical_state(&store.layout.state_dir()), before_updates);

    let rule_update_err = store
        .update_rule(UpdateRuleInput {
            scope_id: scope.clone(),
            id: rule.id.clone(),
            expected_etag: None,
            declared_by: None,
            name: None,
            description: Some("Updated; invalid.".to_owned()),
            statement: None,
            status: None,
            severity: None,
            source_document: None,
            source_section: None,
            archived_in_commit: None,
            requirement_ids: None,
            resolution_ids: None,
            clear_fields: Vec::new(),
        })
        .unwrap_err();
    assert_rule_8_1_report(rule_update_err, "description", 7);
    assert_eq!(canonical_state(&store.layout.state_dir()), before_updates);

    let updated_req = store
        .update_requirement(UpdateRequirementInput {
            archived_in_commit: None,
            scope_id: scope.clone(),
            id: requirement.id.clone(),
            expected_etag: None,
            declared_by: None,
            statement: None,
            description: Some("The updated description is valid.".to_owned()),
            status: None,
            clear_fields: Vec::new(),
        })
        .unwrap();
    assert_eq!(
        updated_req.description.as_deref(),
        Some("The updated description is valid.")
    );

    let cleared_req = store
        .update_requirement(UpdateRequirementInput {
            archived_in_commit: None,
            scope_id: scope.clone(),
            id: requirement.id,
            expected_etag: None,
            declared_by: None,
            statement: None,
            description: None,
            status: None,
            clear_fields: vec![RequirementClearField::Description],
        })
        .unwrap();
    assert_eq!(cleared_req.description, None);

    let cleared_rule = store
        .update_rule(UpdateRuleInput {
            scope_id: scope,
            id: rule.id,
            expected_etag: None,
            declared_by: None,
            name: None,
            description: None,
            statement: None,
            status: None,
            severity: None,
            source_document: None,
            source_section: None,
            archived_in_commit: None,
            requirement_ids: None,
            resolution_ids: None,
            clear_fields: vec![RuleClearField::Description],
        })
        .unwrap();
    assert_eq!(cleared_rule.description, None);
}

fn requirement_input(scope: &ScopeId, id: &str, statement: &str) -> CreateRequirementInput {
    CreateRequirementInput {
        scope_id: scope.clone(),
        id: StableId::new(id).unwrap(),
        statement: statement.into(),
        description: None,
        status: RequirementStatus::Active,
        refines: Vec::new(),
        depends_on: Vec::new(),
        supersedes: Vec::new(),
        spawned_by: None,
        origin_thread: None,
        origin_message: None,
    }
}

fn rule_input(
    scope: &ScopeId,
    id: &str,
    statement: &str,
    requirement_id: &StableId,
) -> CreateRuleInput {
    CreateRuleInput {
        archived_in_commit: None,
        scope_id: scope.clone(),
        id: StableId::new(id).unwrap(),
        name: None,
        description: None,
        requirement_ids: vec![requirement_id.clone()],
        resolution_ids: Vec::new(),
        statement: statement.into(),
        status: RuleStatus::Active,
        severity: RuleSeverity::High,
        source_document: None,
        source_section: None,
        origin_thread: None,
        origin_message: None,
    }
}

fn assert_rule_8_1_report(error: anyhow::Error, expected_field: &str, start: usize) {
    let typed = error
        .downcast_ref::<crate::state_store::statement_policy::StatementWriteError>()
        .expect("the store keeps the typed statement-write failure");
    assert_eq!(typed.field, expected_field);
    assert_eq!(typed.report.findings[0].span.start, start);

    let report: serde_json::Value = serde_json::from_str(&error.to_string()).unwrap();
    assert_eq!(report["field"], expected_field);
    assert_eq!(report["standard"], "ASD-STE100");
    assert_eq!(report["issue"], 9);
    assert_eq!(report["findings"][0]["rule"], "8.1");
    assert_eq!(report["findings"][0]["kind"], "violation");
    assert_eq!(report["findings"][0]["span"]["start"], start);
    assert_eq!(report["findings"][0]["span"]["end"], start + 1);
    assert_eq!(
        report["findings"][0]["message"],
        "Do not use semicolons in descriptive text."
    );

    match WriteError(error).safe() {
        WriteFailure::StatementInvalid { field, report } => {
            assert_eq!(field, expected_field);
            assert_eq!(report.findings[0].span.start, start);
        }
        other => panic!("expected statement_invalid write failure, got {other:?}"),
    }
}

fn canonical_state(root: &camino::Utf8Path) -> BTreeMap<String, Vec<u8>> {
    let mut state = BTreeMap::new();
    collect_files(root.as_std_path(), root.as_std_path(), &mut state);
    state
}

fn collect_files(root: &Path, current: &Path, state: &mut BTreeMap<String, Vec<u8>>) {
    let mut entries = std::fs::read_dir(current)
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        let path = entry.path();
        if entry.file_type().unwrap().is_dir() {
            collect_files(root, &path, state);
        } else {
            state.insert(
                path.strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned(),
                std::fs::read(path).unwrap(),
            );
        }
    }
}
