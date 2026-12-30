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
    Withdraw,
    Declare,
    Replace,
}

#[derive(Debug, Clone)]
pub struct Case {
    // Each bit names an earlier Requirement. The first record is the root.
    pub parents: Vec<u8>,
    pub action: Action,
    pub goals: Vec<String>,
    pub prior: bool,
    pub leaf_first: bool,
}

impl Case {
    pub fn new(parents: &[u8], action: Action) -> Self {
        Self {
            parents: parents.to_vec(),
            action,
            goals: vec![],
            prior: false,
            leaf_first: false,
        }
    }

    pub fn links(&self, child: usize) -> impl Iterator<Item = usize> + '_ {
        (0..child).filter(move |i| self.parents[child] & (1 << i) != 0)
    }

    pub fn ids(&self) -> Vec<&'static str> {
        let mut ids = IDS[..self.parents.len()].to_vec();
        if self.leaf_first {
            *ids.last_mut().unwrap() = "r00";
        }
        ids
    }

    pub fn input(&self) -> Snapshot {
        let mut graph = Snapshot::default();
        let ids = self.ids();
        graph.entities("Requirement", ids.iter().copied());
        graph.set("before", ids.iter().copied());
        graph.edges(
            "parents",
            ids.iter()
                .enumerate()
                .flat_map(|(i, id)| self.links(i).map(move |parent| (*id, IDS[parent]))),
        );
        graph.set("archived", self.prior.then_some("r2"));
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

fn populate(parents: &mut Vec<u8>, all: &mut Vec<Vec<u8>>) {
    all.push(parents.clone());
    if parents.len() < IDS.len() {
        for mask in 1..(1 << parents.len()) {
            parents.push(mask);
            populate(parents, all);
            parents.pop();
        }
    }
}

pub(super) fn populations() -> Vec<Vec<u8>> {
    let mut all = Vec::new();
    populate(&mut vec![0, 1], &mut all);
    all.sort_by_key(|p| (p.len(), p.iter().map(|m| m.count_ones()).sum::<u32>()));
    all
}

/// Keep the smallest counterexample for each coverage goal. An uncovered
/// goal is an error, even if the rest of the suite can run.
pub fn cases(goals: &str) -> Result<Vec<Case>> {
    let model = model()?.with_conjectures(goals)?;
    let mut covered = BTreeMap::new();
    let mut suite = vec![];
    for parents in populations() {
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
