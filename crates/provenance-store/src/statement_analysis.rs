//! Shared ASD-STE100 analysis for statements changed from a comparison base.

use crate::dictionary_reference::ProjectDictionary;
use provenance_core::{Requirement, Rule, ScopeId};
use provenance_macros::rule;
use provenance_ste100::{
    check_descriptive, check_descriptive_with_dictionary, FindingKind, RuleNumber, Span, Standard,
    StandardIssue,
};
use serde::Serialize;
use std::collections::BTreeMap;

/// Checks a statement with an optional project dictionary.
#[must_use]
pub fn check_statement(
    statement: &str,
    dictionary: Option<&ProjectDictionary>,
) -> provenance_ste100::Report {
    dictionary.map_or_else(
        || check_descriptive(statement),
        |dictionary| {
            check_descriptive_with_dictionary(
                statement,
                &dictionary.import,
                &dictionary.technical_names,
            )
        },
    )
}

/// Applies the same statement rules and dictionary selection as direct writes.
#[must_use]
#[cfg(feature = "host")]
pub fn check_project_statement(
    layout: &crate::layout::ProvenanceLayout,
    statement: &str,
) -> provenance_ste100::Report {
    let dictionary = crate::dictionary_reference::load_project_dictionary(layout);
    check_statement(statement, dictionary.as_ref())
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StatementRecordKind {
    Requirement,
    Rule,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct StatementDiagnostic {
    pub resource_kind: StatementRecordKind,
    pub scope_id: ScopeId,
    pub id: String,
    pub field: &'static str,
    pub standard: Standard,
    pub issue: StandardIssue,
    pub analyzer_version: String,
    pub rule: RuleNumber,
    pub disposition: FindingKind,
    pub span: Span,
    pub message: String,
}

#[derive(Serialize)]
struct StatementViolationReport<'a> {
    error: &'static str,
    diagnostics: &'a [StatementDiagnostic],
}

/// Changed statements that the analyzer refuses. The text is the JSON of the
/// statement report, so a text caller reads each diagnostic.
#[derive(Debug)]
pub struct StatementViolations {
    pub diagnostics: Vec<StatementDiagnostic>,
}

impl std::fmt::Display for StatementViolations {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let report = StatementViolationReport {
            error: "asd_ste100_violations",
            diagnostics: &self.diagnostics,
        };
        formatter.write_str(&serde_json::to_string(&report).map_err(|_| std::fmt::Error)?)
    }
}

impl std::error::Error for StatementViolations {}

pub fn violation_error(diagnostics: &[StatementDiagnostic]) -> anyhow::Error {
    StatementViolations {
        diagnostics: diagnostics.to_vec(),
    }
    .into()
}

/// Checks only added records and records whose statement or description bytes changed.
#[must_use]
#[rule("rule_ste_changed_statement_selection")]
pub fn analyze_changed_statements(
    base_requirements: &[Requirement],
    base_rules: &[Rule],
    candidate_requirements: &[Requirement],
    candidate_rules: &[Rule],
    dictionary: Option<&ProjectDictionary>,
) -> Vec<StatementDiagnostic> {
    let requirement_base = prose_by_id(base_requirements, |record| {
        (
            record.scope_id.as_str(),
            record.id.as_str(),
            ProseFields {
                statement: record.statement.as_str(),
                description: record.description.as_deref(),
            },
        )
    });
    let rule_base = prose_by_id(base_rules, |record| {
        (
            record.scope_id.as_str(),
            record.id.as_str(),
            ProseFields {
                statement: record.statement.as_str(),
                description: record.description.as_deref(),
            },
        )
    });

    let mut diagnostics = Vec::new();
    analyze_records(
        StatementRecordKind::Requirement,
        &requirement_base,
        candidate_requirements.iter().map(|record| {
            (
                &record.scope_id,
                record.id.as_str(),
                ProseFields {
                    statement: record.statement.as_str(),
                    description: record.description.as_deref(),
                },
            )
        }),
        dictionary,
        &mut diagnostics,
    );
    analyze_records(
        StatementRecordKind::Rule,
        &rule_base,
        candidate_rules.iter().map(|record| {
            (
                &record.scope_id,
                record.id.as_str(),
                ProseFields {
                    statement: record.statement.as_str(),
                    description: record.description.as_deref(),
                },
            )
        }),
        dictionary,
        &mut diagnostics,
    );
    diagnostics.sort_by(|left, right| {
        (
            left.resource_kind,
            left.scope_id.as_str(),
            left.id.as_str(),
            field_sort_order(left.field),
            left.span.start,
            left.span.end,
        )
            .cmp(&(
                right.resource_kind,
                right.scope_id.as_str(),
                right.id.as_str(),
                field_sort_order(right.field),
                right.span.start,
                right.span.end,
            ))
    });
    diagnostics
}

#[derive(Clone, Copy)]
struct ProseFields<'a> {
    statement: &'a str,
    description: Option<&'a str>,
}

fn field_sort_order(field: &str) -> u8 {
    match field {
        "statement" => 0,
        "description" => 1,
        _ => 2,
    }
}

fn prose_by_id<'a, T>(
    records: &'a [T],
    fields: impl Fn(&'a T) -> (&'a str, &'a str, ProseFields<'a>),
) -> BTreeMap<(&'a str, &'a str), ProseFields<'a>> {
    records
        .iter()
        .map(fields)
        .map(|(scope, id, prose)| ((scope, id), prose))
        .collect()
}

fn analyze_records<'a>(
    kind: StatementRecordKind,
    base: &BTreeMap<(&str, &str), ProseFields<'_>>,
    candidates: impl Iterator<Item = (&'a ScopeId, &'a str, ProseFields<'a>)>,
    dictionary: Option<&ProjectDictionary>,
    diagnostics: &mut Vec<StatementDiagnostic>,
) {
    for (scope_id, id, candidate) in candidates {
        let base_fields = base.get(&(scope_id.as_str(), id));
        if base_fields
            .is_none_or(|base| base.statement.as_bytes() != candidate.statement.as_bytes())
        {
            push_field_diagnostics(
                kind,
                scope_id,
                id,
                "statement",
                candidate.statement,
                dictionary,
                diagnostics,
            );
        }
        if let Some(description) = candidate
            .description
            .filter(|text| !text.trim().is_empty())
        {
            if base_fields.is_none_or(|base| {
                base.description.map(str::as_bytes) != Some(description.as_bytes())
            }) {
                push_field_diagnostics(
                    kind,
                    scope_id,
                    id,
                    "description",
                    description,
                    dictionary,
                    diagnostics,
                );
            }
        }
    }
}

fn push_field_diagnostics(
    kind: StatementRecordKind,
    scope_id: &ScopeId,
    id: &str,
    field: &'static str,
    text: &str,
    dictionary: Option<&ProjectDictionary>,
    diagnostics: &mut Vec<StatementDiagnostic>,
) {
    let report = check_statement(text, dictionary);
    diagnostics.extend(
        report
            .findings
            .into_iter()
            .map(|finding| StatementDiagnostic {
                resource_kind: kind,
                scope_id: scope_id.clone(),
                id: id.to_owned(),
                field,
                standard: report.standard,
                issue: report.issue,
                analyzer_version: report.analyzer_version.clone(),
                rule: finding.rule,
                disposition: finding.kind,
                span: finding.span,
                message: finding.message,
            }),
    );
}
