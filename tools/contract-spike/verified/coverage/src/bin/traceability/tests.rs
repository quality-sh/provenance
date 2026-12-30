// These examples check the experimental interpreter, not product conformance.
use super::model::{Model, Snapshot};

const DOMAIN: &str = include_str!("../../../../relations/Traceability.domain");
// An investigator can dismiss any of the live conjectures without removing
// these examples of joins, direction, and conditional coverage.
const CONJECTURES: &str = "
conjectures Traceability {
    let direct = refines / ~addresses
    let through = producedBy / addresses
    let indirect = refines / ancestors
    let anyParent = refines | indirect
    let contextPairs = anyParent / ~addresses
    conjecture sharesAnchor : producedBy subset direct
    conjecture inheritsAnchors : through subset refines
    conjecture reachesAnchor : producedBy requires through
    conjecture withinDecision : producedBy subset contextPairs
    conjecture requiresCode : verification requires implementation
    conjecture requiresEvidence : implementation requires verification
    conjecture needsBinding : total bound
}";

fn experiment() -> Model {
    Model::parse(DOMAIN)
        .unwrap()
        .with_conjectures(CONJECTURES)
        .unwrap()
}

#[test]
fn a_counterexample_only_rejects_the_graph_after_adoption() {
    let domain =
        "domain Example {\nentity Rule\nentity Binding\nrelation code : Rule -> Binding\n}";
    let conjecture = "conjectures Example {\nconjecture primary : atMostOne code\n}";
    let open = Model::parse(domain)
        .unwrap()
        .with_conjectures(conjecture)
        .unwrap();
    let search = open.explore(3).unwrap();
    let graph = search["primary"].witness.as_ref().unwrap();
    let observed = open.evaluate(graph).unwrap();
    assert!(observed.violations.is_empty());
    assert_eq!(observed.answers["primary"].failures, 1);
    let dismissed = Model::parse(domain).unwrap().evaluate(graph).unwrap();
    assert!(dismissed.violations.is_empty() && dismissed.answers.is_empty());
    let adopted = domain.replace('}', "law primary : atMostOne code\n}");
    assert_eq!(
        Model::parse(&adopted)
            .unwrap()
            .evaluate(graph)
            .unwrap()
            .violations,
        ["primary"]
    );
}

#[test]
fn conjectures_cannot_add_laws_or_change_their_meaning() {
    for line in [
        "law mandate : total producedBy",
        "let bound = verification | verification",
        "conjecture hierarchy : total producedBy",
        "entity Another",
    ] {
        let text = format!("conjectures Traceability {{\n{line}\n}}");
        assert!(Model::parse(DOMAIN)
            .unwrap()
            .with_conjectures(&text)
            .is_err());
    }
    assert!(Model::parse(DOMAIN)
        .unwrap()
        .with_conjectures("conjectures Other {\n}")
        .is_err());
    assert!(Model::parse(
        "domain Demo {\nentity A\nrelation a : A -> A\nconjecture claim : total a\n}"
    )
    .is_err());
}

#[test]
fn no_applicable_case_is_distinct_from_no_counterexample() {
    let model = experiment();
    let tiny = model.explore(2).unwrap();
    assert_eq!(tiny["reachesAnchor"].applicable, 0);
    let larger = model.explore(3).unwrap();
    assert!(larger["reachesAnchor"].applicable > 0);
    assert!(larger["reachesAnchor"].witness.is_none());
}

#[test]
fn retained_experiments_keep_their_own_inputs_and_observations() {
    let root = tempfile::tempdir().unwrap();
    let first = super::retain(root.path(), DOMAIN, CONJECTURES, "snapshot A").unwrap();
    let second = super::retain(
        root.path(),
        DOMAIN,
        "conjectures Traceability {\n}",
        "snapshot B",
    )
    .unwrap();
    assert_ne!(first, second);
    assert_eq!(
        std::fs::read_to_string(first.join("Traceability.domain")).unwrap(),
        DOMAIN
    );
    assert_eq!(
        std::fs::read_to_string(first.join("Traceability.conjectures")).unwrap(),
        CONJECTURES
    );
    assert_eq!(
        std::fs::read_to_string(first.join("evidence.txt")).unwrap(),
        "snapshot A"
    );
}

#[test]
fn two_different_requirements_are_enough_to_disprove_a_shared_anchor() {
    let model = experiment();
    let small = model.explore(3).unwrap();
    assert!(small["sharesAnchor"].witness.is_none());
    let larger = model.explore(4).unwrap();
    let witness = larger["sharesAnchor"].witness.as_ref().unwrap();
    assert_eq!(witness.size(), 4);
    let result = model.evaluate(witness).unwrap();
    assert!(result.violations.is_empty());
    assert_eq!(result.answers["sharesAnchor"].failures, 1);
    assert_eq!(result.answers["inheritsAnchors"].failures, 1);
    assert!(larger["reachesAnchor"].witness.is_none());
}

#[test]
fn a_decision_without_an_anchor_changes_what_follows() {
    let text = DOMAIN
        .lines()
        .filter(|l| !l.contains("law decisionAnchor"))
        .collect::<Vec<_>>()
        .join("\n");
    let answers = Model::parse(&text)
        .unwrap()
        .with_conjectures(CONJECTURES)
        .unwrap()
        .explore(3)
        .unwrap();
    assert!(answers["reachesAnchor"].witness.is_some());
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
    let model = experiment();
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
    let report = experiment().evaluate(&graph).unwrap();
    assert_eq!(report.violations, ["hierarchy"]);
}

#[test]
fn one_matching_producer_does_not_excuse_a_disjoint_one() {
    let report = experiment().evaluate(&example()).unwrap();
    assert!(report.violations.is_empty());
    let shared = &report.answers["sharesAnchor"];
    assert_eq!((shared.checked, shared.failures), (2, 1));
    assert_eq!(report.answers["requiresCode"].failures, 1);
    assert_eq!(report.answers["requiresEvidence"].checked, 0);
    assert_eq!(report.answers["needsBinding"].failures, 1);
}

#[test]
fn laws_and_conjectures_have_distinct_consequences() {
    let mut graph = example();
    graph.edges("implementation", [("r", "b")]);
    graph.edges("refines", [("r", "x")]);
    let report = experiment().evaluate(&graph).unwrap();
    assert_eq!(report.violations, ["ruleAnchor", "distinctRoles"]);
}

#[test]
fn missing_observations_and_bad_endpoints_are_not_counterexamples() {
    let model = experiment();
    assert!(model.evaluate(&Snapshot::default()).is_err());
    let mut graph = example();
    graph.edges("refines", [("r", "d")]);
    assert!(model.evaluate(&graph).is_err());
}

#[test]
fn paths_must_connect_and_pair_comparisons_need_the_same_endpoints() {
    for invalid in [
        CONJECTURES.replace("refines / ~addresses", "refines / addresses"),
        CONJECTURES.replace("subset refines", "subset producedBy"),
        CONJECTURES.replace("total bound", "total unknown"),
    ] {
        assert!(Model::parse(DOMAIN)
            .unwrap()
            .with_conjectures(&invalid)
            .is_err());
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
    let result = experiment().evaluate(&graph).unwrap();
    assert!(result.violations.is_empty());
    assert_eq!(result.answers["sharesAnchor"].failures, 1);
    assert_eq!(result.answers["needsBinding"].checked, 1);
    assert_eq!(result.answers["requiresCode"].failures, 1);
}
