// Implementation aids for the experiment. These examples check the interpreter
// against the graph-only derivation before the adapter runs the release CLI.
use binding_coverage_experiment::lifecycle::{cases, model, Action, Case};
use binding_coverage_experiment::model::Model;

#[test]
fn a_diamond_archives_both_arms_and_retains_all_parent_links() {
    let input = Case::new(&[0, 1, 2, 2, 12], Action::Accept).input();
    let model = model().unwrap();
    let mut output = model.complete(input).unwrap();
    assert!(model.evaluate(&output).unwrap().violations.is_empty());
    output.set("archivedAfter", ["r1", "r2", "r3"]);
    assert!(model
        .evaluate(&output)
        .unwrap()
        .violations
        .contains(&"archive".into()));
    output.set("archivedAfter", ["r1", "r2", "r3", "r4"]);
    output.edges(
        "parentsAfter",
        [
            ("r1", "r0"),
            ("r2", "r1"),
            ("r3", "r1"),
            ("r4", "r2"),
            ("r4", "r3"),
        ],
    );
    assert!(model.evaluate(&output).unwrap().violations.is_empty());
}

#[test]
fn a_surviving_parent_protects_the_entire_branch() {
    let case = Case::new(&[0, 1, 3, 4], Action::Accept);
    let model = model().unwrap();
    let mut output = model.complete(case.input()).unwrap();
    output.set("archivedAfter", ["r1"]);
    output.edges("parentsAfter", [("r1", "r0"), ("r2", "r0"), ("r3", "r2")]);
    assert!(model.evaluate(&output).unwrap().violations.is_empty());
    output.edges(
        "parentsAfter",
        [("r1", "r0"), ("r2", "r1"), ("r2", "r0"), ("r3", "r2")],
    );
    assert_eq!(model.evaluate(&output).unwrap().violations, ["placement"]);
}

#[test]
fn request_and_rejection_cannot_publish_the_archive() {
    let model = model().unwrap();
    for action in [Action::Request, Action::Reject] {
        let mut output = model
            .complete(Case::new(&[0, 1, 2], action).input())
            .unwrap();
        output.set("archivedAfter", ["r1", "r2"]);
        assert!(model
            .evaluate(&output)
            .unwrap()
            .violations
            .contains(&"archive".into()));
    }
}

#[test]
fn replacing_one_parent_leaves_other_parents_and_siblings_alone() {
    let model = model().unwrap();
    let mut output = model
        .complete(Case::new(&[0, 1, 1, 3, 2], Action::Replace).input())
        .unwrap();
    output.edges(
        "parentsAfter",
        [
            ("r1", "r0"),
            ("r2", "r0"),
            ("r3", "r0"),
            ("r3", "r2"),
            ("r4", "r1"),
        ],
    );
    assert!(model.evaluate(&output).unwrap().violations.is_empty());
    output.edges(
        "parentsAfter",
        [
            ("r1", "r0"),
            ("r2", "r0"),
            ("r3", "r0"),
            ("r3", "r2"),
            ("r4", "r2"),
        ],
    );
    assert_eq!(model.evaluate(&output).unwrap().violations, ["placement"]);
}

#[test]
fn generated_cases_include_an_independent_diamond_and_a_shared_branch() {
    let suite = cases(
        "conjectures Lifecycle {
        let direct = sources accept
        let links = parents / direct
        let children = sources links
        let indirect = cascade - children
        let arms = indirect / parents
        let below = parents / survivors
        conjecture diamond : atMostOne arms
        conjecture branch : empty below
    }",
    )
    .unwrap();
    assert!(suite
        .iter()
        .any(|case| case.action == Action::Accept && case.parents == [0, 1, 2, 2, 12]));
    assert!(suite
        .iter()
        .any(|case| case.action == Action::Accept && case.parents == [0, 1, 3, 4]));
}

#[test]
fn the_interpreter_rejects_incompatible_set_operations() {
    let bad = "domain D {\nentity A\nentity B\nset a : A\nset b : B\nlet c = a - b\n}";
    assert!(Model::parse(bad).is_err());
}

#[test]
fn missing_observations_cannot_be_filled_from_the_laws() {
    let case = Case::new(&[0, 1, 2], Action::Accept);
    assert!(model().unwrap().evaluate(&case.input()).is_err());
}

#[test]
fn an_unreachable_goal_fails_generation() {
    let result = cases(
        "conjectures Lifecycle {
        conjecture possible : empty accept
        conjecture impossible : empty contentChanged
    }",
    );
    assert!(result.unwrap_err().to_string().contains("impossible"));
}

#[test]
fn coverage_uses_only_feasible_tuples_and_respects_the_budget() {
    use binding_coverage_experiment::cover::select;
    use std::collections::BTreeSet;
    // A and B cannot both be true. C and D are independent.
    let rows: Vec<_> = (0..12)
        .map(|n| [n / 8, (n / 4) % 2, (n / 2) % 2, n % 2])
        .collect();
    let pairs = select(&rows, 2, &[], 12).unwrap();
    let mixed = select(&rows, 2, &[&[0, 2, 3]], 12).unwrap();
    let triples = select(&rows, 3, &[], 12).unwrap();
    assert_eq!(pairs.required, 23);
    assert_eq!(mixed.required, 31);
    assert_eq!(triples.required, 28);
    assert!(pairs.indices.len() < rows.len());
    for (plan, strength, extra) in [(&pairs, 2, false), (&mixed, 2, true), (&triples, 3, false)] {
        for mask in 1u32..16 {
            if mask.count_ones() != strength && !(extra && mask == 13) {
                continue;
            }
            let projection = |row: &[u8; 4]| {
                (0..4)
                    .filter(|i| mask & (1 << i) != 0)
                    .map(|i| row[i])
                    .collect::<Vec<_>>()
            };
            let expected: BTreeSet<_> = rows.iter().map(projection).collect();
            let observed: BTreeSet<_> =
                plan.indices.iter().map(|i| projection(&rows[*i])).collect();
            assert_eq!(expected, observed);
        }
    }
    assert!(select(&rows, 2, &[], 1).is_err());
    assert!(select(&rows, 2, &[&[1, 1, 3]], 12).is_err());
}

#[test]
fn a_previous_archive_does_not_support_a_shared_child() {
    let mut case = Case::new(&[0, 1, 1, 6], Action::Accept);
    case.prior = true;
    case.leaf_first = true;
    let model = model().unwrap();
    let mut output = model.complete(case.input()).unwrap();
    output.set("archivedAfter", ["r1", "r2", "r00"]);
    assert!(model.evaluate(&output).unwrap().violations.is_empty());
    output.set("archivedAfter", ["r1", "r2"]);
    assert!(model
        .evaluate(&output)
        .unwrap()
        .violations
        .contains(&"archive".into()));
}

#[test]
fn mixed_coverage_exercises_both_merged_outcomes_and_orderings() {
    let plan = binding_coverage_experiment::lifecycle::interactions().unwrap();
    for survivors in [0, 1] {
        assert!(plan.iter().any(|row| row.suites.contains(&"mixed")
            && row.case.prior
            && row.case.action == Action::Accept
            && row.factors[1] == survivors));
    }
    for early in [false, true] {
        assert!(plan.iter().any(|row| row.suites.contains(&"mixed")
            && row.case.leaf_first == early
            && row.case.action == Action::Accept
            && row.factors[2] == 2));
    }
}

// Check the plan against independent goals. A goal can have many witnesses.
#[test]
fn archive_audit_distinguishes_missing_goals_from_missing_exact_fixtures() {
    use binding_coverage_experiment::lifecycle::Interaction;
    let goals = "conjectures Lifecycle {
        let childLinks = parents / accept
        let children = sources childLinks
        let indirect = cascade - children
        conjecture anyChild : empty children
        conjecture grandchild : empty indirect
        conjecture declaration : empty declare
    }";
    let suite = [
        Interaction {
            case: Case::new(&[0, 1, 2, 4], Action::Accept),
            factors: [1, 0, 2, 0, 0, 0],
            suites: vec!["long"],
        },
        Interaction {
            case: Case::new(&[0, 1, 2], Action::Accept),
            factors: [1, 0, 1, 0, 0, 0],
            suites: vec!["short"],
        },
        Interaction {
            case: Case {
                prior: true,
                ..Case::new(&[0, 1, 1, 2, 12], Action::Accept)
            },
            factors: [2, 0, 2, 1, 0, 0],
            suites: vec!["short"],
        },
    ];
    let gaps = super::archive_gaps(goals, &suite).unwrap();
    assert!(gaps["long"].is_empty());
    assert_eq!(gaps["short"], ["grandchild"]);
}
