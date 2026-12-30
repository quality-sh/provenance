use std::collections::{BTreeMap, BTreeSet};

use anyhow::{ensure, Context, Result};
use binding_coverage_experiment::{connect, lifecycle, Role, Rule};

fn main() -> Result<()> {
    let cli = connect()?;
    let rules: BTreeMap<_, _> = cli
        .records::<Rule>("rule")?
        .into_iter()
        .map(|rule| (rule.id.clone(), rule))
        .collect();
    let scan = cli.scan()?;
    let model = lifecycle::model()?;
    let mut seen = BTreeSet::new();
    let mut both = 0;
    println!(
        "Scan: {}",
        scan.commit.as_deref().unwrap_or("uncommitted state")
    );
    println!("Implementation / verification sites, Rule status, Rule, related laws");
    for line in include_str!("../../../relations/Lifecycle.links").lines() {
        let mut fields = line.split_whitespace();
        let Some(id) = fields.next() else { continue };
        ensure!(seen.insert(id), "duplicate mapping: {id}");
        let rule = rules
            .get(id)
            .with_context(|| format!("unknown Rule: {id}"))?;
        let laws: Vec<_> = fields.collect();
        ensure!(!laws.is_empty(), "no laws: {id}");
        for name in &laws {
            ensure!(
                model.law_names().any(|law| law == *name),
                "unknown law: {name}"
            );
        }
        let (mut implementation, mut verification) = (0, 0);
        for (_, role) in scan.sites().filter(|(site, _)| *site == id) {
            match role {
                Role::Implementation => implementation += 1,
                Role::Verification => verification += 1,
            }
        }
        if implementation > 0 && verification > 0 {
            both += 1;
        }
        println!(
            "{implementation} / {verification}  {}  {id}  {}",
            rule.status,
            laws.join(", ")
        );
    }
    ensure!(
        !seen.is_empty() && scan.files_scanned > 0,
        "empty comparison"
    );
    println!(
        "{both} of {} mapped Rules have both kinds of binding.",
        seen.len()
    );
    Ok(())
}
