use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{ensure, Context, Result};
use serde::Deserialize;

pub mod cover;
pub mod lifecycle;
pub mod model;

#[derive(Deserialize)]
struct Page<T> {
    nodes: Vec<T>,
    has_more: bool,
    next_cursor: Option<String>,
}

#[derive(Deserialize)]
pub struct Rule {
    pub id: String,
    pub status: String,
    #[serde(default)]
    pub requirement_ids: Vec<String>,
    #[serde(default)]
    pub resolution_ids: Vec<String>,
}

#[derive(Deserialize)]
pub struct Report {
    pub commit: Option<String>,
    pub files_scanned: usize,
    annotations: Vec<Site>,
    bindings: Vec<Site>,
    #[serde(default)]
    verification_bindings: Vec<TypedVerification>,
    pub warnings: Vec<Finding>,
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
pub struct Finding {
    pub rule_id: String,
    pub message: String,
}

pub enum Role {
    Implementation,
    Verification,
}

impl Report {
    pub fn sites(&self) -> impl Iterator<Item = (&str, Role)> {
        let scanned = self.bindings.iter().chain(&self.annotations).map(|site| {
            let role = if site.verification.is_some() {
                Role::Verification
            } else {
                Role::Implementation
            };
            (site.rule_id.as_str(), role)
        });
        scanned.chain(
            self.verification_bindings
                .iter()
                .map(|b| (b.rule_id.as_str(), Role::Verification)),
        )
    }
}

pub struct Provenance {
    binary: PathBuf,
    repo: PathBuf,
}

impl Provenance {
    pub fn in_repo(&self, repo: &Path) -> Self {
        Self {
            binary: self.binary.clone(),
            repo: repo.to_owned(),
        }
    }

    pub fn run(&self, args: &[&str]) -> Result<Vec<u8>> {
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

    pub fn records<T: serde::de::DeserializeOwned>(&self, kind: &str) -> Result<Vec<T>> {
        let mut records = Vec::new();
        let mut cursor = None;
        loop {
            let mut args = vec![
                "search",
                "--scope",
                "default",
                "--kind",
                kind,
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
            let page: Page<T> = serde_json::from_slice(&self.run(&args)?)?;
            records.extend(page.nodes);
            if !page.has_more {
                return Ok(records);
            }
            cursor = Some(page.next_cursor.context("Missing search cursor")?);
        }
    }

    pub fn scan(&self) -> Result<Report> {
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

pub fn connect() -> Result<Provenance> {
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
    Ok(cli)
}
