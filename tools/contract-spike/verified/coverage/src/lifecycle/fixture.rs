use super::{Case, IDS};
use crate::{connect, Provenance};
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use std::process::Command;

pub(super) struct Fixture {
    pub cli: Provenance,
    pub stamp: Value,
    dir: tempfile::TempDir,
}

impl Fixture {
    pub fn new(case: &Case) -> Result<Self> {
        let dir = tempfile::tempdir()?;
        let git = |args: &[&str]| -> Result<String> {
            let output = Command::new("git")
                .current_dir(dir.path())
                .args(args)
                .output()?;
            ensure!(
                output.status.success(),
                "git: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            Ok(String::from_utf8(output.stdout)?.trim().into())
        };
        git(&["init", "-q", "--initial-branch=main"])?;
        git(&[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "-c",
            "commit.gpgSign=false",
            "commit",
            "--allow-empty",
            "-qm",
            "Create a test repository",
        ])?;
        let commit = git(&["rev-parse", "HEAD"])?;
        let cli = connect()?.in_repo(dir.path());
        let mut init = vec![
            "init",
            "--path",
            ".",
            "--scope",
            "default",
            "--disposition-actor-id",
            "fixture",
            "--quiet",
        ];
        let pdf = std::env::var("STE_PDF").ok();
        if let Some(path) = &pdf {
            init.extend(["--ste-pdf", path]);
        }
        cli.run(&init)?;
        let fixture = Self {
            cli,
            stamp: json!({"commit":commit,"at":"2026-10-01T12:00:00Z"}),
            dir,
        };
        for (i, id) in IDS[..case.parents.len()].iter().enumerate() {
            let id = format!("req_{id}");
            let statement = format!("The display shows the pressure in tank {}.", i + 1);
            let report = fixture.json(&["check", "--statement", &statement])?;
            ensure!(
                report["categories"][0]["status"] == "passed",
                "fixture statement: {report}"
            );
            let parents: Vec<_> = case.links(i).map(|p| format!("req_{}", IDS[p])).collect();
            let created = fixture.json(&[
                &id,
                "create",
                "--type",
                "requirement",
                "--statement",
                &statement,
                "--refines-json",
                &serde_json::to_string(&parents)?,
            ])?;
            fixture.decide(&id, &created["data"], true)?;
        }
        Ok(fixture)
    }

    fn json(&self, args: &[&str]) -> Result<Value> {
        let mut args = args.to_vec();
        args.extend(["--format", "json", "--quiet"]);
        Ok(serde_json::from_slice(&self.cli.run(&args)?)?)
    }

    pub fn get(&self, id: &str) -> Result<Value> {
        Ok(self.json(&["api", &format!("requirements/{id}")])?["data"].take())
    }

    pub fn update(&self, id: &str, fields: &[&str]) -> Result<Value> {
        let record = self.get(id)?;
        let etag = record["edit"]["etag"]
            .as_str()
            .context("missing edit guard")?;
        let mut args = vec![id, "update", "--if-match", etag];
        args.extend_from_slice(fields);
        Ok(self.json(&args)?["data"].take())
    }

    pub fn decide(&self, id: &str, record: &Value, accept: bool) -> Result<()> {
        let proposal = record["decision"]["pending"]["proposal_id"]
            .as_str()
            .context("missing proposal")?;
        let path = format!("requirements/{id}/submissions/{proposal}/decide");
        let mut body = json!({"actor":{"identity_type":"human","id":"fixture"},
            "decision":if accept {"accepted"} else {"rejected"}});
        if accept {
            body["canonical_artifact"] = json!({"artifact_type":"requirement","artifact_id":id});
        } else {
            body["rationale"] = json!("The display is necessary.");
        }
        let file = self.dir.path().join("decision.json");
        std::fs::write(&file, body.to_string())?;
        let response =
            self.json(&["api", &path, "--method", "post", "--input", "decision.json"])?;
        ensure!(
            response["data"]["fact"] == "decided",
            "missing decision: {response}"
        );
        Ok(())
    }
}
