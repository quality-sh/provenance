use std::collections::BTreeMap;

use crate::model::{Model, Snapshot};
use anyhow::{ensure, Result};

pub const IDS: [&str; 5] = ["r0", "r1", "r2", "r3", "r4"];
pub const DOMAIN: &str = include_str!("../../../relations/Lifecycle.domain");

pub fn model() -> Result<Model> {
    Model::parse(DOMAIN)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Action {
    Request,
    Accept,
    Reject,
    Declare,
    Replace,
}

#[derive(Debug, Clone)]
pub struct Case {
    // Each bit names an earlier Requirement. The first record is the root.
    pub parents: Vec<u8>,
    pub action: Action,
    pub goals: Vec<String>,
}

impl Case {
    pub fn new(parents: &[u8], action: Action) -> Self {
        Self {
            parents: parents.to_vec(),
            action,
            goals: vec![],
        }
    }

    pub fn links(&self, child: usize) -> impl Iterator<Item = usize> + '_ {
        (0..child).filter(move |i| self.parents[child] & (1 << i) != 0)
    }

    pub fn input(&self) -> Snapshot {
        let mut graph = Snapshot::default();
        let ids = &IDS[..self.parents.len()];
        graph.entities("Requirement", ids.iter().copied());
        graph.set("before", ids.iter().copied());
        graph.edges(
            "parents",
            ids.iter()
                .enumerate()
                .flat_map(|(i, id)| self.links(i).map(move |parent| (*id, IDS[parent]))),
        );
        graph.set("archived", []);
        for (name, action) in [
            ("accept", Action::Accept),
            ("reject", Action::Reject),
            ("request", Action::Request),
        ] {
            graph.set(name, (self.action == action).then_some("r1"));
        }
        let swap = self.action == Action::Replace;
        graph.edges("supersedes", swap.then_some(("r2", "r1")));
        graph.edges(
            "declare",
            (self.action == Action::Declare).then_some(("r2", "r1")),
        );
        graph.edges("selected", swap.then_some(("r3", "r1")));
        graph.edges("replacement", swap.then_some(("r1", "r2")));
        graph
    }
}

fn populations(parents: &mut Vec<u8>, all: &mut Vec<Vec<u8>>) {
    all.push(parents.clone());
    if parents.len() < IDS.len() {
        for mask in 1..(1 << parents.len()) {
            parents.push(mask);
            populations(parents, all);
            parents.pop();
        }
    }
}

/// Keep the smallest counterexample for each coverage goal. An uncovered
/// goal is an error, even if the rest of the suite can run.
pub fn cases(goals: &str) -> Result<Vec<Case>> {
    let model = model()?.with_conjectures(goals)?;
    let mut all = Vec::new();
    populations(&mut vec![0, 1], &mut all);
    all.sort_by_key(|p| (p.len(), p.iter().map(|m| m.count_ones()).sum::<u32>()));
    let mut covered = BTreeMap::new();
    let mut suite = vec![];
    for parents in all {
        let mut actions = vec![Action::Accept, Action::Reject];
        if parents.get(2) == Some(&1) {
            actions.push(Action::Declare);
            if parents.get(3).is_some_and(|m| m & 2 != 0) {
                actions.push(Action::Replace);
            }
        }
        for action in actions {
            let mut case = Case::new(&parents, action);
            let witness = model.complete(case.input())?;
            for (goal, answer) in model.evaluate(&witness)?.answers {
                let found = covered.entry(goal.clone()).or_insert(false);
                if !*found && answer.failures > 0 {
                    *found = true;
                    case.goals.push(goal);
                }
            }
            if !case.goals.is_empty() {
                suite.push(case);
            }
            if !covered.is_empty() && covered.values().all(|found| *found) {
                return Ok(suite);
            }
        }
    }
    covered.retain(|_, found| !*found);
    ensure!(!suite.is_empty(), "no cases generated");
    anyhow::bail!("unreachable goals within bounds: {:?}", covered.keys())
}
