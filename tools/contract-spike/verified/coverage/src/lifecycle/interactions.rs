use super::{model, plan::populations, Action, Case, IDS};
use crate::cover;
use anyhow::Result;
use std::collections::BTreeMap;

// Parent count, surviving count, route, previous archive, leaf order, decision.
type Factors = [u8; 6];
const SURVIVORS: usize = 1;
const ROUTE: usize = 2;
const HISTORY: usize = 3;
const ORDER: usize = 4;
const DECISION: usize = 5;

pub struct Interaction {
    pub case: Case,
    pub factors: Factors,
    pub suites: Vec<&'static str>,
}

/// Classify a graph by the last child's parents if the reviewer accepts.
/// Use the same classification for rejection and withdrawal of that request.
fn candidates() -> Result<BTreeMap<Factors, Case>> {
    let domain = model()?;
    let mut rows = BTreeMap::new();
    for parents in populations() {
        let leaf = parents.len() - 1;
        if leaf < 2 {
            continue;
        }
        for prior in [false, true] {
            // The other branch archives a sibling of the selected record
            // before the leaf exists. The leaf needs another live parent.
            if prior
                && (leaf < 3
                    || parents[2] != 1
                    || parents[leaf] & 4 == 0
                    || parents[leaf] == 4
                    || parents[3..leaf].iter().any(|p| p & 4 != 0))
            {
                continue;
            }
            let mut case = Case::new(&parents, Action::Accept);
            case.prior = prior;
            let accepted = domain.complete(case.input())?;
            let mut route = 0;
            let mut survivors = 0;
            for p in case.links(leaf) {
                if !accepted.contains("archivedAfter", IDS[p])? {
                    survivors += 1;
                } else if !(prior && p == 2) {
                    route |= if p == 1 { 1 } else { 2 };
                }
            }
            if route == 0 {
                continue;
            }
            let count = parents[leaf].count_ones().min(3) as u8;
            for leaf_first in [false, true] {
                for (decision, action) in [Action::Accept, Action::Reject, Action::Withdraw]
                    .into_iter()
                    .enumerate()
                {
                    let factors = [
                        count,
                        survivors.min(2),
                        route,
                        prior as u8,
                        leaf_first as u8,
                        decision as u8,
                    ];
                    rows.entry(factors).or_insert_with(|| Case {
                        leaf_first,
                        action,
                        ..case.clone()
                    });
                }
            }
        }
    }
    Ok(rows)
}

pub fn interactions() -> Result<Vec<Interaction>> {
    let domain = model()?;
    let (rows, cases): (Vec<_>, Vec<_>) = candidates()?.into_iter().unzip();
    for case in &cases {
        domain.complete(case.input())?;
    }
    println!("{} feasible factor rows", rows.len());
    let mixed: &[&[usize]] = &[&[HISTORY, SURVIVORS, DECISION], &[ROUTE, ORDER, DECISION]];
    let mut selected = BTreeMap::new();
    for (name, strength, extra) in [
        ("pairs", 2, &[][..]),
        ("mixed", 2, mixed),
        ("triples", 3, &[][..]),
    ] {
        let plan = cover::select(&rows, strength, extra, 64)?;
        println!(
            "{name}: {} cases cover {} feasible interactions",
            plan.indices.len(),
            plan.required
        );
        for i in plan.indices {
            selected
                .entry(i)
                .or_insert_with(|| Interaction {
                    case: cases[i].clone(),
                    factors: rows[i],
                    suites: Vec::new(),
                })
                .suites
                .push(name);
        }
    }
    Ok(selected.into_values().collect())
}
