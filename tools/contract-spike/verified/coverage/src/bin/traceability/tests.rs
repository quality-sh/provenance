// These examples check the experimental interpreter, not product conformance.
use super::model::{Model, Snapshot};

const TRACE: &str = include_str!("../../../../relations/Traceability.domain");

#[test]
fn two_different_requirements_are_enough_to_disprove_a_shared_anchor() {
    let model = Model::parse(TRACE).unwrap();
    let small = model.explore(3).unwrap();
    assert!(small["sharesAnchor"].is_none());
    let larger = model.explore(4).unwrap();
    let witness = larger["sharesAnchor"].as_ref().unwrap();
    assert_eq!(witness.size(), 4);
    let result = model.evaluate(witness).unwrap();
    assert!(result.violations.is_empty());
    assert_eq!(result.answers["sharesAnchor"].failures, 1);
    assert_eq!(result.answers["inheritsAnchors"].failures, 1);
    assert!(larger["reachesAnchor"].is_none());
}

#[test]
fn a_decision_without_an_anchor_changes_what_follows() {
    let text = TRACE.replace("law decisionAnchor", "ask decisionAnchor");
    let answers = Model::parse(&text).unwrap().explore(3).unwrap();
    assert!(answers["reachesAnchor"].is_some());
}

fn example() -> Snapshot {
    let mut graph = Snapshot::default();
    graph.entities("Rule", ["r", "s"]);
    graph.entities("Resolution", ["d", "e"]);
    graph.entities("Requirement", ["x", "y"]);
    graph.entities("Binding", ["b"]);
    graph.edges("parent", []);
    graph.edges("refines", [("r", "x"), ("s", "y")]);
    graph.edges("addresses", [("d", "x"), ("e", "y")]);
    graph.edges("producedBy", [("r", "d"), ("r", "e")]);
    graph.edges("implementation", []);
    graph.edges("verification", [("r", "b")]);
    graph
}

#[test]
fn an_indirect_parent_explains_a_decision_but_does_not_change_direct_links() {
    let mut graph = example();
    graph.entities("Requirement", ["x", "y", "middle", "sibling"]);
    graph.edges(
        "parent",
        [("x", "middle"), ("x", "sibling"), ("middle", "y")],
    );
    let model = Model::parse(TRACE).unwrap();
    let report = model.evaluate(&graph).unwrap();
    assert!(report.violations.is_empty());
    assert_eq!(report.answers["sharesAnchor"].failures, 1);
    assert_eq!(report.answers["withinDecision"].failures, 0);
    graph.edges("parent", [("y", "x")]);
    assert_eq!(
        model.evaluate(&graph).unwrap().answers["withinDecision"].failures,
        1
    );
}

#[test]
fn a_refinement_cycle_returns_to_its_start() {
    let mut graph = example();
    graph.edges("parent", [("x", "y"), ("y", "x")]);
    let report = Model::parse(TRACE).unwrap().evaluate(&graph).unwrap();
    assert_eq!(report.violations, ["hierarchy"]);
}

#[test]
fn one_matching_producer_does_not_excuse_a_disjoint_one() {
    let report = Model::parse(TRACE).unwrap().evaluate(&example()).unwrap();
    assert!(report.violations.is_empty());
    let shared = &report.answers["sharesAnchor"];
    assert_eq!((shared.checked, shared.failures), (2, 1));
    assert_eq!(report.answers["requiresCode"].failures, 1);
    assert_eq!(report.answers["requiresEvidence"].checked, 0);
    assert_eq!(report.answers["needsBinding"].failures, 1);
}

#[test]
fn laws_and_questions_have_distinct_consequences() {
    let mut graph = example();
    graph.edges("implementation", [("r", "b")]);
    graph.edges("refines", [("r", "x")]);
    let report = Model::parse(TRACE).unwrap().evaluate(&graph).unwrap();
    assert_eq!(report.violations, ["ruleAnchor", "distinctRoles"]);
}

#[test]
fn missing_observations_and_bad_endpoints_are_not_counterexamples() {
    let model = Model::parse(TRACE).unwrap();
    assert!(model.evaluate(&Snapshot::default()).is_err());
    let mut graph = example();
    graph.edges("refines", [("r", "d")]);
    assert!(model.evaluate(&graph).is_err());
}

#[test]
fn paths_must_connect_and_pair_comparisons_need_the_same_endpoints() {
    for invalid in [
        TRACE.replace("refines / ~addresses", "refines / addresses"),
        TRACE.replace("subset refines", "subset producedBy"),
        TRACE.replace("total producedBy", "total unknown"),
    ] {
        assert!(Model::parse(&invalid).is_err());
    }
}

#[test]
fn unresolved_sites_do_not_create_rules_or_hide_other_bindings() {
    let rules = serde_json::from_str(
        r#"[{"id":"r","status":"review","requirement_ids":["x"],"resolution_ids":["d"]}]"#,
    )
    .unwrap();
    let requirements = serde_json::from_str(r#"[{"id":"x"},{"id":"y"}]"#).unwrap();
    let decisions = serde_json::from_str(r#"[{"id":"d","requirement_ids":["y"]}]"#).unwrap();
    let scan = serde_json::from_str(
        r#"{
        "files_scanned":2, "bindings":[{"rule_id":"absent","verification":null}],
        "verification_bindings":[{"rule_id":"r"}], "annotations":[], "warnings":[]
    }"#,
    )
    .unwrap();
    let (graph, unresolved) = super::project(requirements, rules, decisions, scan).unwrap();
    assert_eq!(unresolved, 1);
    let result = Model::parse(TRACE).unwrap().evaluate(&graph).unwrap();
    assert!(result.violations.is_empty());
    assert_eq!(result.answers["sharesAnchor"].failures, 1);
    assert_eq!(result.answers["needsBinding"].checked, 1);
    assert_eq!(result.answers["requiresCode"].failures, 1);
}
