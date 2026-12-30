use binding_coverage_experiment::model;

use std::collections::BTreeSet;
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};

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

fn compare(model: &Model, output: &mut String) -> Result<()> {
    let cli = connect()?;
    let requirements = cli.records("requirement")?;
    let rules = cli.records("rule")?;
    let decisions = cli.records("resolution")?;
    let report = cli.scan()?;
    writeln!(
        output,
        "Default scope, scan at {}",
        report.commit.as_deref().unwrap_or("uncommitted state")
    )?;
    writeln!(
        output,
        "{} Requirements, {} Rules, {} Resolutions, {} sites",
        requirements.len(),
        rules.len(),
        decisions.len(),
        report.sites().count()
    )?;
    let (graph, unresolved) = project(requirements, rules, decisions, report)?;
    writeln!(
        output,
        "{unresolved} unresolved sites excluded from Binding"
    )?;
    let result = model.evaluate(&graph)?;
    ensure!(
        result.violations.is_empty(),
        "Failed laws: {}",
        result.violations.join(", ")
    );
    writeln!(output, "All relationship laws hold in this snapshot.")?;
    for (name, answer) in result.answers {
        if answer.checked == 0 {
            writeln!(output, "{name}: no applicable observations")?;
            continue;
        }
        writeln!(
            output,
            "{name}: {} exceptions / {} checked ({} distinct sources)",
            answer.failures, answer.checked, answer.sources
        )?;
    }
    Ok(())
}

fn explore(model: &Model, output: &mut String) -> Result<()> {
    writeln!(
        output,
        "Model search: at most five identities, at most two per kind."
    )?;
    for (name, evidence) in model.explore(5)? {
        match evidence.witness {
            Some(graph) => writeln!(
                output,
                "{name}: counterexample ({} identities): {}",
                graph.size(),
                graph.describe()
            )?,
            None if evidence.applicable == 0 => {
                writeln!(output, "{name}: no applicable graph within bounds")?
            }
            None => writeln!(
                output,
                "{name}: no counterexample in {} applicable graphs within bounds",
                evidence.applicable
            )?,
        }
    }
    Ok(())
}

fn retain(root: &Path, domain: &str, conjectures: &str, output: &str) -> Result<PathBuf> {
    fs::create_dir_all(root)?;
    let run = tempfile::Builder::new()
        .prefix("traceability-")
        .tempdir_in(root)?;
    fs::write(run.path().join("Traceability.domain"), domain)?;
    fs::write(run.path().join("Traceability.conjectures"), conjectures)?;
    fs::write(run.path().join("evidence.txt"), output)?;
    Ok(run.keep())
}

fn main() -> Result<()> {
    let here = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let domain = fs::read_to_string(here.join("relations/Traceability.domain"))?;
    let model = Model::parse(&domain)?;
    let mode = std::env::var("TRACE_MODE").unwrap_or_else(|_| "explore".into());
    let mut output = String::new();
    if mode == "check-domain" {
        compare(&model, &mut output)?;
    } else {
        let conjectures = fs::read_to_string(here.join("relations/Traceability.conjectures"))?;
        let model = model.with_conjectures(&conjectures)?;
        match mode.as_str() {
            "explore" => explore(&model, &mut output)?,
            "compare" => compare(&model, &mut output)?,
            "experiment" => {
                explore(&model, &mut output)?;
                writeln!(output)?;
                compare(&model, &mut output)?;
                let path = retain(
                    &here.join("build/experiments"),
                    &domain,
                    &conjectures,
                    &output,
                )?;
                writeln!(output, "Saved evidence: {}", path.display())?;
            }
            _ => anyhow::bail!("Unknown experiment: {mode}"),
        }
    }
    print!("{output}");
    Ok(())
}
