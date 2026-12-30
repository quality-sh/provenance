// These tests exercise the experimental projection and generated checker.
// They do not approve product behaviour.
use super::*;

fn evidence() -> Observations {
    let ids = |names: &str| names.split_whitespace().map(String::from).collect();
    Observations {
        set_known: ids("none code test both draft old"),
        set_active: ids("none code test both"),
        set_inactive: ids("old"),
        set_implemented: ids("code both old"),
        set_verified: ids("test both draft external"),
        set_unimplemented: ids("none test"),
        set_unverified: ids("none code"),
        set_inactive_bindings: ids("old"),
        set_unknown_bindings: ids("external"),
    }
}

#[test]
fn independent_gaps_and_lifecycle() {
    assert_eq!(check(&evidence()), []);
}

#[test]
fn equal_counts_cannot_hide_the_wrong_rule() {
    let mut data = evidence();
    data.set_unverified.remove("code");
    data.set_unverified.insert("test".into());
    assert_eq!(
        check(&data),
        [
            ("verification", "missing", "code".into()),
            ("verification", "unexpected", "test".into()),
        ]
    );
}

#[test]
fn removing_the_last_binding_eliminates_the_inactive_finding() {
    let mut data = evidence();
    data.set_implemented.remove("old");
    assert_eq!(check(&data), [("lifecycle", "unexpected", "old".into())]);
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
    let rules = [
        ("first".into(), "active".into()),
        ("second".into(), "active".into()),
        ("past".into(), "archived".into()),
    ]
    .into();
    assert_eq!(
        check(&project(rules, report).unwrap()),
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
    let rules = [("typed".into(), "active".into())].into();
    assert_eq!(check(&project(rules, report).unwrap()), []);
}
