use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{bail, ensure, Context, Result};
use serde::Deserialize;

#[path = "../../generated/BindingCoverage.rs"]
mod model;
use model::{check, Observations};

#[cfg(test)]
mod tests;

type Rules = BTreeMap<String, String>;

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

fn project(rules: Rules, report: Report) -> Result<Observations> {
    ensure!(
        !rules.is_empty() && report.files_scanned > 0,
        "Empty graph or scan"
    );
    let mut sets = Observations {
        set_known: rules.keys().cloned().collect(),
        set_active: Default::default(),
        set_inactive: Default::default(),
        set_implemented: Default::default(),
        set_verified: report
            .verification_bindings
            .into_iter()
            .map(|b| b.rule_id)
            .collect(),
        set_unimplemented: Default::default(),
        set_unverified: Default::default(),
        set_inactive_bindings: Default::default(),
        set_unknown_bindings: Default::default(),
    };
    for (id, status) in rules {
        match status.as_str() {
            "active" => sets.set_active.insert(id),
            "deprecated" | "archived" => sets.set_inactive.insert(id),
            "draft" | "review" => continue,
            _ => bail!("Unknown Rule status: {status}"),
        };
    }
    for site in report.bindings.into_iter().chain(report.annotations) {
        if site.verification.is_some() {
            sets.set_verified.insert(site.rule_id);
        } else {
            sets.set_implemented.insert(site.rule_id);
        }
    }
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
        set.insert(id);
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

    fn rules(&self) -> Result<Rules> {
        let mut rules = Rules::new();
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
                ensure!(
                    rules.insert(rule.id.clone(), rule.status).is_none(),
                    "Repeated Rule in search: {}",
                    rule.id
                );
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
        "{} Rules, {} active",
        sets.set_known.len(),
        sets.set_active.len()
    );
    println!("  unimplemented: {}", sets.set_unimplemented.len());
    println!("  unverified: {}", sets.set_unverified.len());
    println!("  inactiveBindings: {}", sets.set_inactive_bindings.len());
    println!("  unknownBindings: {}", sets.set_unknown_bindings.len());
    let differences = check(&sets);
    for (law, kind, id) in &differences {
        println!("  {law}: {kind} {id}");
    }
    ensure!(differences.is_empty(), "{} differences", differences.len());
    println!("All four sets of findings agree with the declaration.");
    Ok(())
}
