mod fixture;
mod interactions;
mod plan;

use anyhow::{ensure, Context, Result};
use fixture::Fixture;
use plan::IDS;
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub use interactions::{interactions, Interaction};
pub use plan::{cases, model, Action, Case};

#[derive(Deserialize, Debug)]
struct Record {
    id: String,
    statement: String,
    description: Option<String>,
    status: String,
    #[serde(default)]
    refines: BTreeSet<String>,
    #[serde(default)]
    supersedes: BTreeSet<String>,
    archived_in_commit: Option<Value>,
}

type Records = BTreeMap<String, Record>;

fn read(fixture: &Fixture) -> Result<Records> {
    let mut records = Records::new();
    for row in fixture.cli.records::<Record>("requirement")? {
        for id in std::iter::once(&row.id)
            .chain(&row.refines)
            .chain(&row.supersedes)
        {
            ensure!(id.starts_with("req_"), "unexpected identity: {id}");
        }
        ensure!(
            records.insert(row.id[4..].to_owned(), row).is_none(),
            "duplicate Requirement"
        );
    }
    Ok(records)
}

fn observe(fixture: &Fixture, case: &Case, before: &Records) -> Result<()> {
    let after = read(fixture)?;
    let mut graph = case.input();
    let ids: BTreeSet<_> = before
        .keys()
        .chain(after.keys())
        .map(String::as_str)
        .collect();
    graph.entities("Requirement", ids);
    graph.set("after", after.keys().map(String::as_str));
    graph.edges(
        "parentsAfter",
        after
            .iter()
            .flat_map(|(id, row)| row.refines.iter().map(move |p| (id.as_str(), &p[4..]))),
    );
    graph.edges(
        "supersedesAfter",
        after
            .iter()
            .flat_map(|(id, row)| row.supersedes.iter().map(move |p| (id.as_str(), &p[4..]))),
    );
    let mut pending = vec![];
    for id in after.keys() {
        let data = fixture.get(&after[id].id)?;
        let decision = &data["decision"];
        let proposal = decision.get("pending").context("missing review state")?;
        if !proposal["status_request"].is_null() {
            ensure!(
                proposal["status_request"]["status"] == "archived"
                    && proposal["revision"].is_string()
                    && proposal["revision"] == decision["current_revision"],
                "unexpected status request: {proposal}"
            );
            pending.push(id.as_str());
        }
    }
    graph.set("pending", pending);
    graph.set(
        "archivedAfter",
        after
            .iter()
            .filter(|(_, r)| r.status == "archived")
            .map(|(id, _)| id.as_str()),
    );
    graph.set(
        "stamped",
        after
            .iter()
            .filter(|(_, r)| r.archived_in_commit.as_ref() == Some(&fixture.stamp))
            .map(|(id, _)| id.as_str()),
    );
    let mut changes = |name: &str, differs: fn(&Record, &Record) -> bool| {
        graph.set(
            name,
            after
                .iter()
                .filter_map(|(id, r)| differs(before.get(id)?, r).then_some(id.as_str())),
        );
    };
    changes("contentChanged", |a, b| {
        a.statement != b.statement || a.description != b.description
    });
    changes("statusChanged", |a, b| a.status != b.status);
    changes("evidenceChanged", |a, b| {
        a.archived_in_commit != b.archived_in_commit
    });
    let failures = model()?.evaluate(&graph)?.violations;
    ensure!(
        failures.is_empty(),
        "{case:?}: failed {failures:?}\n{}",
        graph.describe()
    );
    Ok(())
}

fn baseline(fixture: &Fixture, case: &Case) -> Result<Records> {
    let rows = read(fixture)?;
    ensure!(rows.len() == case.parents.len(), "wrong initial population");
    for (i, id) in case.ids().iter().enumerate() {
        let row = rows.get(*id).context("missing initial record")?;
        let parents = case.links(i).map(|p| format!("req_{}", IDS[p])).collect();
        let archived = case.prior && i == 2;
        let status = if archived { "archived" } else { "active" };
        ensure!(
            row.status == status
                && row.refines == parents
                && row.supersedes.is_empty()
                && row.archived_in_commit.is_some() == archived,
            "unexpected initial state: {row:?}"
        );
    }
    Ok(rows)
}

/// Execute a generated case in a fresh repository. Only the domain decides
/// whether the observations satisfy the laws.
pub fn check(parents: &[u8], action: Action) -> Result<()> {
    check_case(Case::new(parents, action))
}

pub fn check_case(case: Case) -> Result<()> {
    let action = case.action;
    let parents = &case.parents;
    let fixture = Fixture::new(&case)?;
    let before = baseline(&fixture, &case)?;
    match action {
        Action::Accept | Action::Reject | Action::Withdraw => {
            let request = fixture.update(
                "req_r1",
                &[
                    "--status",
                    "archived",
                    "--archived-in-commit-json",
                    &fixture.stamp.to_string(),
                ],
            )?;
            observe(
                &fixture,
                &Case {
                    action: Action::Request,
                    ..case.clone()
                },
                &before,
            )?;
            fixture.finish("req_r1", &request, action)?;
        }
        Action::Declare | Action::Replace => {
            fixture.update(
                "req_r2",
                &[
                    "--relationships-json",
                    r#"{"supersedes":{"add":["req_r1"]}}"#,
                ],
            )?;
            observe(&fixture, &Case::new(parents, Action::Declare), &before)?;
            if action == Action::Declare {
                return Ok(());
            }
            let declared = read(&fixture)?;
            fixture.update(
                "req_r3",
                &["--replace-parent", "req_r1", "--with-parent", "req_r2"],
            )?;
            return observe(&fixture, &case, &declared);
        }
        Action::Request => anyhow::bail!("requests are checked before each decision"),
    }
    observe(&fixture, &case, &before)
}
