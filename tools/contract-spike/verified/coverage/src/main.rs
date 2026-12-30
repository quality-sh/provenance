use anyhow::{bail, ensure, Result};
use binding_coverage_experiment::{connect, Finding, Report, Role, Rule};

#[rustfmt::skip]
#[path = "../../generated/BindingCoverage.rs"]
mod model;
use model::{check, row_binding, row_rule, Observations};

#[cfg(test)]
mod tests;

fn project(rules: Vec<row_rule::Row>, report: Report) -> Result<Observations> {
    ensure!(
        !rules.is_empty() && report.files_scanned > 0,
        "Empty graph or scan"
    );
    let mut sets = Observations {
        rows_rule: rules,
        rows_binding: report
            .sites()
            .map(|(id, role)| row_binding::Row {
                rule: row_rule::Id(id.into()),
                role: match role {
                    Role::Implementation => row_binding::Role::Implementation,
                    Role::Verification => row_binding::Role::Verification,
                },
            })
            .collect(),
        set_unimplemented: Default::default(),
        set_unverified: Default::default(),
        set_inactive_bindings: Default::default(),
        set_unknown_bindings: Default::default(),
    };
    // Read the reported findings independently of the sites and Rule status.
    for Finding {
        rule_id: id,
        message,
    } in report.warnings
    {
        let set = if message == format!("active rule `{id}` has no implementation") {
            &mut sets.set_unimplemented
        } else if message == format!("active rule `{id}` has no verification") {
            &mut sets.set_unverified
        } else if message == format!("unknown rule id `{id}`") {
            &mut sets.set_unknown_bindings
        } else if message.contains(&format!(" cites rule `{id}` with status ")) {
            &mut sets.set_inactive_bindings
        } else {
            bail!("Unclassified finding: {message}");
        };
        set.insert(row_rule::Id(id));
    }
    Ok(sets)
}

fn main() -> Result<()> {
    let cli = connect()?;
    let mut rules = Vec::new();
    for rule in cli.records::<Rule>("rule")? {
        rules.push(row_rule::Row {
            id: row_rule::Id(rule.id),
            status: rule.status.parse().map_err(anyhow::Error::msg)?,
        });
    }
    let report = cli.scan()?;
    println!(
        "Scan at {}",
        report.commit.as_deref().unwrap_or("uncommitted state")
    );
    let sets = project(rules, report)?;
    println!(
        "{} Rules, {} bindings",
        sets.rows_rule.len(),
        sets.rows_binding.len()
    );
    println!("  unimplemented: {}", sets.set_unimplemented.len());
    println!("  unverified: {}", sets.set_unverified.len());
    println!("  inactiveBindings: {}", sets.set_inactive_bindings.len());
    println!("  unknownBindings: {}", sets.set_unknown_bindings.len());
    let differences = check(&sets).map_err(anyhow::Error::msg)?;
    for (law, kind, id) in &differences {
        println!("  {law}: {kind} {id}");
    }
    ensure!(differences.is_empty(), "{} differences", differences.len());
    println!("All four sets of findings agree with the declaration.");
    Ok(())
}
