// These tests exercise the experimental projection and generated checker.
// They do not approve product behaviour.
use super::*;

fn rule(id: &str, status: &str) -> row_rule::Row {
    row_rule::Row {
        id: row_rule::Id(id.into()),
        status: status.parse().unwrap(),
    }
}

fn evidence() -> Observations {
    let ids = |names: &str| {
        names
            .split_whitespace()
            .map(|s| row_rule::Id(s.into()))
            .collect()
    };
    let binding = |id: &str, role| row_binding::Row {
        rule: row_rule::Id(id.into()),
        role,
    };
    use row_binding::Role::{Implementation, Verification};
    Observations {
        rows_rule: vec![
            rule("none", "active"),
            rule("code", "active"),
            rule("test", "active"),
            rule("both", "active"),
            rule("draft", "draft"),
            rule("old", "deprecated"),
            rule("pending", "review"),
        ],
        rows_binding: vec![
            binding("code", Implementation),
            binding("both", Implementation),
            binding("old", Implementation),
            binding("draft", Verification),
            binding("test", Verification),
            binding("both", Verification),
            binding("external", Verification),
        ],
        set_unimplemented: ids("none test"),
        set_unverified: ids("none code"),
        set_inactive_bindings: ids("old"),
        set_unknown_bindings: ids("external"),
    }
}

#[test]
fn independent_gaps_and_lifecycle() {
    assert_eq!(check(&evidence()).unwrap(), []);
}

#[test]
fn activation_exposes_two_gaps_without_changing_the_bindings() {
    let mut data = evidence();
    *data.rows_rule.last_mut().unwrap() = rule("pending", "active");
    assert_eq!(
        check(&data).unwrap(),
        [
            ("implementation", "missing", "pending".into()),
            ("verification", "missing", "pending".into()),
        ]
    );
}

#[test]
fn two_states_for_the_same_rule_are_ambiguous() {
    let mut data = evidence();
    data.rows_rule.push(rule("old", "active"));
    assert_eq!(check(&data).unwrap_err(), "duplicate Rule.id: old");
}

#[test]
fn an_unknown_status_cannot_silently_hide_a_gap() {
    assert!("actve".parse::<row_rule::Status>().is_err());
}

#[test]
fn equal_counts_cannot_hide_the_wrong_rule() {
    let mut data = evidence();
    data.set_unverified.remove(&row_rule::Id("code".into()));
    data.set_unverified.insert(row_rule::Id("test".into()));
    assert_eq!(
        check(&data).unwrap(),
        [
            ("verification", "missing", "code".into()),
            ("verification", "unexpected", "test".into()),
        ]
    );
}

#[test]
fn removing_the_last_binding_eliminates_the_inactive_finding() {
    let mut data = evidence();
    data.rows_binding.retain(|b| b.rule.0 != "old");
    assert_eq!(
        check(&data).unwrap(),
        [("lifecycle", "unexpected", "old".into())]
    );
}

#[test]
fn projection_keeps_findings_separate_from_the_sites() {
    let report = serde_json::from_str(
        r#"{
        "commit":"example", "files_scanned":2,
        "bindings":[
            {"rule_id":"first","verification":null},
            {"rule_id":"past","verification":"examples"}
        ],
        "annotations":[
            {"rule_id":"second","verification":"proof"},
            {"rule_id":"second","verification":"examples"}
        ],
        "warnings":[
            {"rule_id":"first","message":"active rule `first` has no implementation"},
            {"rule_id":"first","message":"active rule `first` has no verification"},
            {"rule_id":"past","message":"marker cites rule `past` with status `archived`"}
        ]
    }"#,
    )
    .unwrap();
    let rules = vec![
        rule("first", "active"),
        rule("second", "active"),
        rule("past", "archived"),
    ];
    assert_eq!(
        check(&project(rules, report).unwrap()).unwrap(),
        [
            ("implementation", "missing", "second".into()),
            ("implementation", "unexpected", "first".into()),
        ]
    );
}

#[test]
fn incomplete_binding_evidence_is_not_an_empty_set() {
    let input = r#"{"commit":"example","files_scanned":2,"annotations":[],"warnings":[]}"#;
    let error = serde_json::from_str::<Report>(input).err().unwrap();
    assert!(error.to_string().contains("missing field `bindings`"));
}

#[test]
fn a_typed_verification_does_not_supply_an_implementation() {
    let report = serde_json::from_str(
        r#"{
        "commit":"example", "files_scanned":1, "bindings":[], "annotations":[],
        "verification_bindings":[{"rule_id":"typed"}],
        "warnings":[{"rule_id":"typed","message":"active rule `typed` has no implementation"}]
    }"#,
    )
    .unwrap();
    let rules = vec![rule("typed", "active")];
    assert_eq!(check(&project(rules, report).unwrap()).unwrap(), []);
}
