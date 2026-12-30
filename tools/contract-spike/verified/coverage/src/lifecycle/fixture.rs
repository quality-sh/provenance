use super::{Action, Case, IDS};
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
    fn git(&self, args: &[&str]) -> Result<String> {
        let output = Command::new("git")
            .current_dir(self.dir.path())
            .env("FIXTURE_CLI", &self.cli.binary)
            .args([
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=fixture@example.invalid",
                "-c",
                "commit.gpgSign=false",
            ])
            .args(args)
            .output()?;
        ensure!(
            output.status.success(),
            "git {args:?}: {} {}",
            String::from_utf8_lossy(&output.stderr),
            String::from_utf8_lossy(&output.stdout)
        );
        Ok(String::from_utf8(output.stdout)?.trim().into())
    }

    fn commit(&self, message: &str) -> Result<()> {
        self.git(&["add", ".provenance", ".gitattributes"])?;
        self.git(&["commit", "-qm", message])?;
        Ok(())
    }

    fn archive_branch(&self) -> Result<()> {
        self.commit("Create the shared parents")?;
        self.git(&["switch", "-qc", "earlier"])?;
        let stamp = json!({"commit":self.git(&["rev-parse","HEAD"])?,"at":"2026-09-30T12:00:00Z"});
        let request = self.update(
            "req_r2",
            &[
                "--status",
                "archived",
                "--archived-in-commit-json",
                &stamp.to_string(),
            ],
        )?;
        self.finish("req_r2", &request, Action::Accept)?;
        self.commit("Archive one parent")?;
        self.git(&["switch", "-q", "main"])?;
        Ok(())
    }

    pub fn new(case: &Case) -> Result<Self> {
        let dir = tempfile::tempdir()?;
        let cli = connect()?.in_repo(dir.path());
        let mut fixture = Self {
            cli,
            stamp: Value::Null,
            dir,
        };
        fixture.git(&["init", "-q", "--initial-branch=main"])?;
        fixture.git(&["commit", "--allow-empty", "-qm", "Create a test repository"])?;
        let commit = fixture.git(&["rev-parse", "HEAD"])?;
        fixture.stamp = json!({"commit":commit,"at":"2026-10-01T12:00:00Z"});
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
        fixture.cli.run(&init)?;
        for (i, id) in case.ids().iter().enumerate() {
            if case.prior && i == case.parents.len() - 1 {
                fixture.archive_branch()?;
            }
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
            fixture.finish(&id, &created["data"], Action::Accept)?;
        }
        if case.prior {
            fixture.commit("Add the shared child")?;
            let driver = r#"merge.provenance-jsonl.driver="$FIXTURE_CLI" merge-jsonl %O %A %B --output %A --path %P"#;
            fixture.git(&["-c", driver, "merge", "--no-edit", "earlier"])?;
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

    pub fn finish(&self, id: &str, record: &Value, action: Action) -> Result<()> {
        let proposal = record["decision"]["pending"]["proposal_id"]
            .as_str()
            .context("missing proposal")?;
        let withdraw = action == Action::Withdraw;
        let operation = if withdraw { "withdraw" } else { "decide" };
        let path = format!("requirements/{id}/submissions/{proposal}/{operation}");
        let mut body = json!({"actor":{"identity_type":"human","id":"fixture"}});
        if action == Action::Accept {
            body["decision"] = json!("accepted");
            body["canonical_artifact"] = json!({"artifact_type":"requirement","artifact_id":id});
        } else if !withdraw {
            body["decision"] = json!("rejected");
            body["rationale"] = json!("The display is necessary.");
        }
        let file = self.dir.path().join("decision.json");
        std::fs::write(&file, body.to_string())?;
        let response =
            self.json(&["api", &path, "--method", "post", "--input", "decision.json"])?;
        ensure!(
            response["data"]["fact"] == if withdraw { "withdrawn" } else { "decided" },
            "missing decision: {response}"
        );
        Ok(())
    }
}
