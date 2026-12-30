use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{bail, ensure, Context, Result};
use serde::Deserialize;

#[path = "../../generated/BindingCoverage.rs"]
mod model;
use model::{check, row_binding, row_rule, Observations};

#[cfg(test)]
mod tests;

#[derive(Deserialize)]
struct Page {
    nodes: Vec<Rule>,
    has_more: bool,
    next_cursor: Option<String>,
}

#[derive(Deserialize)]
struct Rule {
    id: String,
    status: String,
}

#[derive(Deserialize)]
struct Report {
    commit: Option<String>,
    files_scanned: usize,
    annotations: Vec<Site>,
    bindings: Vec<Site>,
    #[serde(default)]
    verification_bindings: Vec<TypedVerification>,
    warnings: Vec<Finding>,
}

#[derive(Deserialize)]
struct Site {
    rule_id: String,
    verification: Option<String>,
}

#[derive(Deserialize)]
struct TypedVerification {
    rule_id: String,
}

#[derive(Deserialize)]
struct Finding {
    rule_id: String,
    message: String,
}

fn project(rules: Vec<row_rule::Row>, report: Report) -> Result<Observations> {
    ensure!(
        !rules.is_empty() && report.files_scanned > 0,
        "Empty graph or scan"
    );
    use row_binding::Role::{Implementation, Verification};
    let sites = report
        .bindings
        .into_iter()
        .chain(report.annotations)
        .map(|site| row_binding::Row {
            rule: row_rule::Id(site.rule_id),
            role: if site.verification.is_some() {
                Verification
            } else {
                Implementation
            },
        });
    let typed = report
        .verification_bindings
        .into_iter()
        .map(|b| row_binding::Row {
            rule: row_rule::Id(b.rule_id),
            role: Verification,
        });
    let mut sets = Observations {
        rows_rule: rules,
        rows_binding: sites.chain(typed).collect(),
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

struct Provenance {
    binary: PathBuf,
    repo: PathBuf,
}

impl Provenance {
    fn run(&self, args: &[&str]) -> Result<Vec<u8>> {
        let output = Command::new(&self.binary)
            .current_dir(&self.repo)
            .args(args)
            .output()
            .with_context(|| format!("Cannot run {}", self.binary.display()))?;
        ensure!(
            output.status.success(),
            "{} failed ({}): {}",
            args[0],
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
        Ok(output.stdout)
    }

    fn rules(&self) -> Result<Vec<row_rule::Row>> {
        let mut rules = Vec::new();
        let mut cursor = None;
        loop {
            let mut args = vec![
                "search",
                "--scope",
                "default",
                "--kind",
                "rule",
                "--include-terminal",
                "--limit",
                "200",
                "--format",
                "json",
                "--quiet",
            ];
            if let Some(value) = cursor.as_deref() {
                args.extend(["--cursor", value]);
            }
            let page: Page = serde_json::from_slice(&self.run(&args)?)?;
            for rule in page.nodes {
                rules.push(row_rule::Row {
                    id: row_rule::Id(rule.id),
                    status: rule.status.parse().map_err(anyhow::Error::msg)?,
                });
            }
            if !page.has_more {
                return Ok(rules);
            }
            cursor = Some(page.next_cursor.context("Missing Rule search cursor")?);
        }
    }

    fn scan(&self) -> Result<Report> {
        let typed = self
            .repo
            .join(".provenance/state/scopes/default/implementations/binding.jsonl");
        ensure!(
            !typed.try_exists()?,
            "The scan report omits typed implementation bindings"
        );
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("scan");
        self.run(&[
            "check",
            "--bindings",
            "--scope",
            "default",
            "--quiet",
            "--output-format",
            "json",
            "--output",
            path.to_str().context("Invalid scan path")?,
        ])?;
        Ok(serde_json::from_slice(&fs::read(path)?)?)
    }
}

fn main() -> Result<()> {
    let here = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let local = here.join("build/provenance");
    let cli = Provenance {
        binary: env::var_os("PROVENANCE")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                if local.is_file() {
                    local
                } else {
                    "provenance".into()
                }
            }),
        repo: env::var_os("PROVENANCE_REPO")
            .map(PathBuf::from)
            .unwrap_or_else(|| here.join("../../..")),
    };
    print!("{}", String::from_utf8(cli.run(&["--version"])?)?);
    let rules = cli.rules()?;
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
