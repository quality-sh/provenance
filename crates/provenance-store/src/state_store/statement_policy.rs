use provenance_macros::rule;
use provenance_ste100::Report;
use serde::Serialize;
use std::fmt;

#[derive(Debug)]
pub struct StatementWriteError {
    pub(crate) field: &'static str,
    pub(crate) report: Report,
}

#[derive(Serialize)]
struct StatementWriteDiagnostic<'a> {
    field: &'static str,
    #[serde(flatten)]
    report: &'a Report,
}

impl fmt::Display for StatementWriteError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let diagnostic = StatementWriteDiagnostic {
            field: self.field,
            report: &self.report,
        };
        let json = serde_json::to_string(&diagnostic).map_err(|_| fmt::Error)?;
        formatter.write_str(&json)
    }
}

impl std::error::Error for StatementWriteError {}

/// Prevents direct statement writes that have deterministic ASD-STE100 violations.
#[rule("rule_ste_direct_statement_write_gate")]
pub(super) fn ensure_statement_is_writable(
    store: &super::StateStore,
    statement: &str,
) -> Result<(), StatementWriteError> {
    ensure_field_is_writable(store, "statement", statement)
}

/// Prevents direct description writes that have deterministic ASD-STE100 violations.
pub(super) fn ensure_description_is_writable(
    store: &super::StateStore,
    description: Option<&str>,
) -> Result<(), StatementWriteError> {
    let Some(description) = description.filter(|text| !text.trim().is_empty()) else {
        return Ok(());
    };
    ensure_field_is_writable(store, "description", description)
}

fn ensure_field_is_writable(
    store: &super::StateStore,
    field: &'static str,
    text: &str,
) -> Result<(), StatementWriteError> {
    let report =
        crate::statement_analysis::check_statement(text, store.project_dictionary().as_deref());
    if report.findings.is_empty() {
        return Ok(());
    }

    Err(StatementWriteError { field, report })
}
