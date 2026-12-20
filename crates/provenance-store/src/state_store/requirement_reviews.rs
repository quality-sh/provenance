use provenance_core::{RequirementReview, ScopeId, StableId, SUPPORTED_SCHEMA_VERSION};
use sha2::{Digest, Sha256};

use super::{ReconciledResource, StateStore, TypedResourceKind};
use crate::shards;

/// One restated Requirement obligation drawn from a reconciliation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequirementStatementChange {
    pub requirement_id: StableId,
    pub requirement_key: String,
    pub field: String,
    pub before: String,
    pub after: String,
}

/// Reads the Requirement restatements out of one reconciliation.
///
/// Only the statement counts. It carries the obligation, so changing it is
/// what asks the evidence to be looked at again.
pub fn requirement_statement_changes(
    resources: &[ReconciledResource],
) -> Vec<RequirementStatementChange> {
    resources
        .iter()
        .filter(|resource| resource.kind == TypedResourceKind::Requirement)
        .flat_map(|resource| {
            resource
                .changes
                .iter()
                .filter(|change| change.field == "statement")
                .filter_map(|change| {
                    Some(RequirementStatementChange {
                        requirement_id: resource.id.clone(),
                        requirement_key: resource.key.clone(),
                        field: change.field.clone(),
                        before: change.before.as_str()?.to_string(),
                        after: change.after.as_str()?.to_string(),
                    })
                })
        })
        .collect()
}

/// One Rule whose evidence a restated Requirement puts up for review.
pub struct RequirementReviewInput {
    pub rule_id: StableId,
    pub requirement_id: StableId,
    pub field: String,
    pub before: String,
    pub after: String,
    pub changed_at: i64,
}

impl StateStore {
    /// Records why each Rule's evidence needs review after a Requirement changed.
    ///
    /// Keeps one open review per identical pending transition, while raising a
    /// fresh review with a distinct id when a previously cleared transition
    /// occurs again after a revert.
    pub(crate) fn record_requirement_reviews(
        &self,
        scope: &ScopeId,
        reviews: Vec<RequirementReviewInput>,
    ) -> anyhow::Result<()> {
        if reviews.is_empty() {
            return Ok(());
        }
        let path = shards::requirement_reviews_path(&self.layout, scope);
        self.mutate_jsonl_records(&path, |records: &mut Vec<RequirementReview>| {
            for review in reviews {
                if let Some(existing) = records.iter_mut().find(|existing| {
                    existing.cleared_at.is_none()
                        && existing.rule_id == review.rule_id
                        && existing.requirement_id == review.requirement_id
                        && existing.field == review.field
                        && existing.before == review.before
                        && existing.after == review.after
                }) {
                    existing.changed_at = existing.changed_at.max(review.changed_at);
                    continue;
                }
                let base_id = review_id(&review)?;
                let id = next_review_id(records, base_id.as_str())?;
                records.push(review.into_record(scope, id));
            }
            records.sort_by(|left, right| left.id.as_str().cmp(right.id.as_str()));
            Ok(())
        })
    }

    /// Clears the reviews a Rule's own fresh passing verification run answers.
    ///
    /// The reason stays on the record. Only reviews raised before the run
    /// started clear, because an earlier run cannot vouch for a later change.
    pub(crate) fn clear_requirement_reviews(
        &self,
        scope: &ScopeId,
        rule_id: &StableId,
        run_id: &StableId,
        started_at: i64,
        cleared_at: i64,
    ) -> anyhow::Result<()> {
        let path = shards::requirement_reviews_path(&self.layout, scope);
        if !path.exists() {
            return Ok(());
        }
        self.mutate_jsonl_records(&path, |records: &mut Vec<RequirementReview>| {
            for record in records.iter_mut().filter(|record| {
                record.rule_id == *rule_id
                    && record.cleared_at.is_none()
                    && record.changed_at <= started_at
            }) {
                record.cleared_at = Some(cleared_at);
                record.cleared_by_run = Some(run_id.clone());
            }
            Ok(())
        })
    }

    /// Every review ever raised in this scope, cleared ones included.
    pub fn list_requirement_reviews(
        &self,
        scope: &ScopeId,
    ) -> anyhow::Result<Vec<RequirementReview>> {
        super::readers::read_jsonl(self, &shards::requirement_reviews_path(&self.layout, scope))
    }

    /// The Rules one Requirement currently produces.
    pub fn rule_ids_for_requirement(
        &self,
        scope: &ScopeId,
        requirement_id: &StableId,
    ) -> anyhow::Result<Vec<StableId>> {
        Ok(self
            .list_rules(scope)?
            .into_iter()
            .filter(|rule| rule.requirement_ids.contains(requirement_id))
            .map(|rule| rule.id)
            .collect())
    }

    /// The reviews still waiting on a verification run.
    pub fn open_requirement_reviews(
        &self,
        scope: &ScopeId,
    ) -> anyhow::Result<Vec<RequirementReview>> {
        Ok(self
            .list_requirement_reviews(scope)?
            .into_iter()
            .filter(|record| record.cleared_at.is_none())
            .collect())
    }
}

impl RequirementReviewInput {
    fn into_record(self, scope: &ScopeId, id: StableId) -> RequirementReview {
        RequirementReview {
            schema_version: SUPPORTED_SCHEMA_VERSION,
            scope_id: scope.clone(),
            id,
            rule_id: self.rule_id,
            requirement_id: self.requirement_id,
            field: self.field,
            before: self.before,
            after: self.after,
            changed_at: self.changed_at,
            cleared_at: None,
            cleared_by_run: None,
        }
    }
}

/// Milliseconds since the Unix epoch; negative before 1970-01-01T00:00:00Z.
pub fn now_millis() -> i64 {
    system_time_millis(std::time::SystemTime::now())
}

fn system_time_millis(time: std::time::SystemTime) -> i64 {
    match time.duration_since(std::time::UNIX_EPOCH) {
        Ok(duration) => i64::try_from(duration.as_millis()).unwrap_or(i64::MAX),
        Err(error) => i64::try_from(error.duration().as_millis())
            .ok()
            .and_then(i64::checked_neg)
            .unwrap_or(i64::MIN),
    }
}

/// Identifies one review by the Rule and the exact change that raised it.
fn review_id(input: &RequirementReviewInput) -> anyhow::Result<StableId> {
    let identity = format!(
        "{}\0{}\0{}\0{}\0{}",
        input.rule_id.as_str(),
        input.requirement_id.as_str(),
        input.field,
        input.before,
        input.after
    );
    let digest = format!("{:x}", Sha256::digest(identity.as_bytes()));
    StableId::new(format!("requirement_review_{}", &digest[..20]))
}

fn next_review_id(records: &[RequirementReview], base_id: &str) -> anyhow::Result<StableId> {
    let mut candidate = base_id.to_string();
    let mut suffix = 2_u64;
    while records
        .iter()
        .any(|record| record.id.as_str() == candidate)
    {
        candidate = format!("{base_id}_{suffix}");
        suffix = suffix
            .checked_add(1)
            .ok_or_else(|| anyhow::anyhow!("requirement review id suffix overflow"))?;
    }
    StableId::new(candidate)
}

#[cfg(test)]
mod tests {
    use super::system_time_millis;
    use std::time::{Duration, UNIX_EPOCH};

    #[test]
    fn system_time_millis_handles_epoch_and_pre_epoch_times() {
        assert_eq!(system_time_millis(UNIX_EPOCH), 0);
        assert_eq!(
            system_time_millis(UNIX_EPOCH + Duration::from_millis(12_345)),
            12_345
        );
        assert_eq!(
            system_time_millis(UNIX_EPOCH - Duration::from_millis(12_345)),
            -12_345
        );
    }
}
