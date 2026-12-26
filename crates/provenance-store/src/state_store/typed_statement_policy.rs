use super::{
    ReconcileState, ReconciledResource, TypedResourceKind, TypedSpecDiagnostic, TypedSpecResult,
};
use provenance_core::{Requirement, Rule};
use provenance_macros::rule;
use serde::Serialize;
use std::fmt;

/// A typed-spec apply failure carrying the same diagnostics returned by plan.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TypedSpecWriteError {
    pub diagnostics: Vec<TypedSpecDiagnostic>,
}

#[derive(Serialize)]
struct TypedSpecWriteFailure<'a> {
    error: &'static str,
    diagnostics: &'a [TypedSpecDiagnostic],
}

impl fmt::Display for TypedSpecWriteError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let failure = TypedSpecWriteFailure {
            error: "asd_ste100_violations",
            diagnostics: &self.diagnostics,
        };
        formatter.write_str(&serde_json::to_string(&failure).map_err(|_| fmt::Error)?)
    }
}

impl std::error::Error for TypedSpecWriteError {}

/// Selects changed typed prose fields and attaches ASD-STE100 findings to their declarations.
#[rule("rule_ste_typed_analysis_selection")]
#[rule("rule_ste_typed_diagnostic_parity")]
pub(super) fn analyze_typed_statements(
    resources: &[ReconciledResource],
    requirements: &[Requirement],
    rules: &[Rule],
    dictionary: Option<&crate::dictionary_reference::ProjectDictionary>,
) -> Vec<TypedSpecDiagnostic> {
    let mut diagnostics = Vec::new();
    for resource in resources {
        if !matches!(
            resource.kind,
            TypedResourceKind::Requirement | TypedResourceKind::Rule
        ) {
            continue;
        }
        let (check_statement, check_description) = match resource.state {
            ReconcileState::Created => (true, true),
            ReconcileState::Updated | ReconcileState::Moved => (
                resource
                    .changes
                    .iter()
                    .any(|change| change.field == "statement"),
                resource
                    .changes
                    .iter()
                    .any(|change| change.field == "description"),
            ),
            _ => (false, false),
        };
        if !check_statement && !check_description {
            continue;
        }
        let (statement, description) = prose_for(resource, requirements, rules);
        if check_statement {
            push_typed_diagnostics(
                resource,
                "statement",
                statement,
                dictionary,
                &mut diagnostics,
            );
        }
        if check_description {
            if let Some(description) = description.filter(|text| !text.trim().is_empty()) {
                push_typed_diagnostics(
                    resource,
                    "description",
                    description,
                    dictionary,
                    &mut diagnostics,
                );
            }
        }
    }
    diagnostics
}

/// Rejects typed apply before publication when its shared analysis found violations.
#[rule("rule_ste_typed_apply_atomic_rejection")]
pub(super) fn ensure_typed_spec_is_writable(
    result: &TypedSpecResult,
) -> Result<(), TypedSpecWriteError> {
    if result.diagnostics.is_empty() {
        Ok(())
    } else {
        Err(TypedSpecWriteError {
            diagnostics: result.diagnostics.clone(),
        })
    }
}

fn push_typed_diagnostics(
    resource: &ReconciledResource,
    field: &str,
    text: &str,
    dictionary: Option<&crate::dictionary_reference::ProjectDictionary>,
    diagnostics: &mut Vec<TypedSpecDiagnostic>,
) {
    let report = crate::statement_analysis::check_statement(text, dictionary);
    diagnostics.extend(
        report
            .findings
            .into_iter()
            .map(move |finding| TypedSpecDiagnostic {
                address: resource.address.clone(),
                resource_kind: resource.kind,
                field: field.to_owned(),
                standard: report.standard,
                issue: report.issue,
                rule: finding.rule,
                disposition: finding.kind,
                span: finding.span,
                message: finding.message,
            }),
    );
}

fn prose_for<'a>(
    resource: &ReconciledResource,
    requirements: &'a [Requirement],
    rules: &'a [Rule],
) -> (&'a str, Option<&'a str>) {
    match resource.kind {
        TypedResourceKind::Requirement => requirements
            .iter()
            .find(|record| record.id == resource.id)
            .map(|record| (record.statement.as_str(), record.description.as_deref())),
        TypedResourceKind::Rule => rules
            .iter()
            .find(|record| record.id == resource.id)
            .map(|record| (record.statement.as_str(), record.description.as_deref())),
        TypedResourceKind::Source => None,
    }
    .expect("each reconciled statement resource has a candidate record")
}
