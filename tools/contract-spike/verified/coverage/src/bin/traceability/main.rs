mod model;

use std::collections::BTreeSet;

use anyhow::{ensure, Result};
use binding_coverage_experiment::{connect, Report, Role, Rule};
use model::{Model, Snapshot};
use serde::Deserialize;

#[cfg(test)]
mod tests;

#[derive(Deserialize)]
struct Requirement {
    id: String,
    #[serde(default)]
    refines: Vec<String>,
}

#[derive(Deserialize)]
struct Resolution {
    id: String,
    #[serde(default)]
    requirement_ids: Vec<String>,
}

fn project(
    requirements: Vec<Requirement>,
    rules: Vec<Rule>,
    decisions: Vec<Resolution>,
    report: Report,
) -> Result<(Snapshot, usize)> {
    ensure!(
        report.files_scanned > 0 && !rules.is_empty(),
        "Empty graph or scan"
    );
    let mut graph = Snapshot::default();
    graph.entities("Rule", rules.iter().map(|r| r.id.as_str()));
    graph.entities("Requirement", requirements.iter().map(|r| r.id.as_str()));
    graph.entities("Resolution", decisions.iter().map(|r| r.id.as_str()));
    ensure!(
        graph.size() == rules.len() + requirements.len() + decisions.len(),
        "Repeated identity in search"
    );
    graph.edges(
        "parent",
        requirements
            .iter()
            .flat_map(|r| r.refines.iter().map(|id| (r.id.as_str(), id.as_str()))),
    );
    graph.edges(
        "refines",
        rules.iter().flat_map(|r| {
            r.requirement_ids
                .iter()
                .map(|id| (r.id.as_str(), id.as_str()))
        }),
    );
    graph.edges(
        "producedBy",
        rules.iter().flat_map(|r| {
            r.resolution_ids
                .iter()
                .map(|id| (r.id.as_str(), id.as_str()))
        }),
    );
    graph.edges(
        "addresses",
        decisions.iter().flat_map(|r| {
            r.requirement_ids
                .iter()
                .map(|id| (r.id.as_str(), id.as_str()))
        }),
    );

    // A binding here is one observation that resolves to a Rule in this scope.
    let known: BTreeSet<_> = rules.iter().map(|r| r.id.as_str()).collect();
    let mut unresolved = 0;
    let mut sites = Vec::new();
    for (index, (id, role)) in report.sites().enumerate() {
        if known.contains(id) {
            sites.push((id, role, format!("site{index}")));
        } else {
            unresolved += 1;
        }
    }
    graph.entities("Binding", sites.iter().map(|(_, _, key)| key.as_str()));
    let mut implementation = Vec::new();
    let mut verification = Vec::new();
    for (id, role, key) in &sites {
        match role {
            Role::Implementation => implementation.push((*id, key.as_str())),
            Role::Verification => verification.push((*id, key.as_str())),
        }
    }
    graph.edges("implementation", implementation);
    graph.edges("verification", verification);
    Ok((graph, unresolved))
}

fn compare(model: &Model) -> Result<()> {
    let cli = connect()?;
    let requirements = cli.records("requirement")?;
    let rules = cli.records("rule")?;
    let decisions = cli.records("resolution")?;
    let report = cli.scan()?;
    println!(
        "Scan at {}",
        report.commit.as_deref().unwrap_or("uncommitted state")
    );
    println!(
        "{} Requirements, {} Rules, {} Resolutions, {} sites",
        requirements.len(),
        rules.len(),
        decisions.len(),
        report.sites().count()
    );
    let (graph, unresolved) = project(requirements, rules, decisions, report)?;
    println!("{unresolved} unresolved sites excluded from Binding");
    let result = model.evaluate(&graph)?;
    ensure!(
        result.violations.is_empty(),
        "Failed laws: {}",
        result.violations.join(", ")
    );
    println!("All relationship laws hold in this snapshot.");
    for (question, answer) in result.answers {
        println!(
            "{question}: {} exceptions / {} checked ({} distinct sources)",
            answer.failures, answer.checked, answer.sources
        );
    }
    Ok(())
}

fn main() -> Result<()> {
    let model = Model::parse(include_str!("../../../../relations/Traceability.domain"))?;
    if std::env::var("TRACE_MODE").as_deref() == Ok("compare") {
        return compare(&model);
    }
    println!("Counterexamples with at most five identities, at most two per kind:");
    for (question, witness) in model.explore(5)? {
        match witness {
            Some(graph) => println!(
                "{question} ({} identities): {}",
                graph.size(),
                graph.describe()
            ),
            None => println!("{question}: none within the bounds"),
        }
    }
    Ok(())
}
