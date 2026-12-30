use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs;
use std::path::Path;

use anyhow::Result;
use binding_coverage_experiment::lifecycle::{cases, interactions, model, Action, Interaction};

#[cfg(test)]
mod tests;

// The original goals assume that all records start live. An earlier archive
// can otherwise count as a second arm of a diamond.
fn archive_gaps(goals: &str, rows: &[Interaction]) -> Result<BTreeMap<&'static str, Vec<String>>> {
    let original: Vec<_> = cases(goals)?
        .into_iter()
        .filter(|case| matches!(case.action, Action::Accept | Action::Reject))
        .flat_map(|case| case.goals)
        .collect();
    let domain = model()?.with_conjectures(goals)?;
    let mut gaps = BTreeMap::new();
    for row in rows {
        let answers = if row.case.prior {
            BTreeMap::new()
        } else {
            let witness = domain.complete(row.case.input())?;
            domain.evaluate(&witness)?.answers
        };
        for &suite in &row.suites {
            let missing = gaps.entry(suite).or_insert_with(|| original.clone());
            missing.retain(|goal| !answers.get(goal).is_some_and(|a| a.failures > 0));
        }
    }
    Ok(gaps)
}

fn main() -> Result<()> {
    let here = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let goals = fs::read_to_string(here.join("relations/Lifecycle.conjectures"))?;
    if std::env::var_os("ARCHIVE_INTERACTIONS").is_some() {
        let mut tests = String::from(
            "use binding_coverage_experiment::lifecycle::{check_case, Action, Case};\n",
        );
        let rows = interactions()?;
        for (name, gaps) in archive_gaps(&goals, &rows)? {
            println!("{name}: original archive goals without an all-live witness: {gaps:?}");
        }
        for (i, row) in rows.iter().enumerate() {
            let name = format!("row_{i}_{}", row.suites.join("_"));
            let case = &row.case;
            println!(
                "{name}: {:?} {:?} {:?}",
                row.factors, case.parents, case.action
            );
            writeln!(
                tests,
                "
#[test]
fn {name}() {{
    let mut case = Case::new(&{:?}, Action::{:?});
    case.prior = {};
    case.leaf_first = {};
    check_case(case).unwrap();
}}",
                case.parents, case.action, case.prior, case.leaf_first
            )?;
        }
        return write_suite(&here.join("build/interactions"), &tests, "interactions");
    }
    let mut tests = String::from("use binding_coverage_experiment::lifecycle::{check, Action};\n");
    for (index, case) in cases(&goals)?.iter().enumerate() {
        let name = case
            .goals
            .join("_")
            .chars()
            .fold(format!("case_{index}_"), |mut name, c| {
                if c.is_ascii_uppercase() {
                    name.push('_');
                }
                name.push(c.to_ascii_lowercase());
                name
            });
        println!(
            "{}: {:?} {:?}",
            case.goals.join(", "),
            case.action,
            case.parents
        );
        writeln!(
            tests,
            "
#[test]
fn {name}() {{
    check(&{:?}, Action::{:?}).unwrap();
}}",
            case.parents, case.action
        )?;
    }
    write_suite(&here.join("build/lifecycle"), &tests, "lifecycle")
}

fn write_suite(dir: &Path, tests: &str, name: &str) -> Result<()> {
    fs::create_dir_all(dir)?;
    fs::write(
        dir.join("Cargo.toml"),
        format!(
            r#"[package]
name = "generated-{name}"
edition = "2021"
publish = false

[workspace]

[dependencies]
binding-coverage-experiment = {{ path = "../../coverage" }}

[[test]]
name = "{name}"
path = "tests.rs"
"#
        ),
    )?;
    fs::write(dir.join("tests.rs"), tests)?;
    Ok(())
}
