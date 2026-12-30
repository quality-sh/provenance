use anyhow::{ensure, Result};
use std::collections::BTreeSet;

pub struct Plan {
    pub indices: Vec<usize>,
    pub required: usize,
}

/// Each row is feasible by construction. Cover every pair or triple of
/// values that occurs in these rows. Extra groups raise local strength.
pub fn select<const N: usize>(
    rows: &[[u8; N]],
    strength: usize,
    extra: &[&[usize]],
    budget: usize,
) -> Result<Plan> {
    ensure!(
        !rows.is_empty() && matches!(strength, 2 | 3) && strength <= N,
        "invalid interaction space"
    );
    let mut groups = BTreeSet::new();
    for a in 0..N {
        for b in a + 1..N {
            if strength == 2 {
                groups.insert(vec![a, b]);
            } else {
                for c in b + 1..N {
                    groups.insert(vec![a, b, c]);
                }
            }
        }
    }
    for group in extra {
        let mut columns = group.to_vec();
        columns.sort_unstable();
        columns.dedup();
        ensure!(
            columns.len() == group.len()
                && columns.len() > strength
                && columns.iter().all(|i| *i < N),
            "invalid interaction group"
        );
        groups.insert(columns);
    }
    let tuples: Vec<Vec<_>> = rows
        .iter()
        .map(|row| {
            groups
                .iter()
                .enumerate()
                .map(|(index, columns)| {
                    (index, columns.iter().map(|i| row[*i]).collect::<Vec<_>>())
                })
                .collect()
        })
        .collect();
    let mut left: BTreeSet<_> = tuples.iter().flatten().collect();
    let required = left.len();
    let mut indices = vec![];
    while !left.is_empty() {
        ensure!(
            indices.len() < budget,
            "budget of {budget} cases leaves {} of {required} interactions uncovered",
            left.len()
        );
        let best = tuples
            .iter()
            .enumerate()
            .rev()
            .max_by_key(|(_, row)| row.iter().filter(|t| left.contains(*t)).count())
            .unwrap()
            .0;
        indices.push(best);
        for tuple in &tuples[best] {
            left.remove(tuple);
        }
    }
    Ok(Plan { indices, required })
}
