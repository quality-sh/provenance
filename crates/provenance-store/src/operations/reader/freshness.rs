//! The freshness step a read runs before it answers.
//!
//! `catch_up` takes the publication guard, opens the pool inside it, runs
//! one catch-up pass, and drops the guard. When that step fails and the
//! database holds a revision, the read goes on at the stored serial with
//! the policy word `catch_up_failed` and the error text beside the answer.
//! `annotate_only` takes no guard and refuses an absent database.
//! `refuse_stale` hashes canonical units and refuses any digest change.

use super::{ReadRefusal, ReadSnapshot};
use crate::cache::{catch_up_with_guard, open_cache, open_existing_cache, open_immutable_cache};
use crate::layout::ProvenanceLayout;
use crate::migrations;
use crate::operations::read_policy::FreshnessPolicy;
use crate::publication::publication_guard;
use provenance_core::protocol::StampPolicy;
use provenance_macros::rule;
use sqlx::SqlitePool;

pub(super) struct Freshness {
    pub pool: SqlitePool,
    pub snapshot: Option<ReadSnapshot>,
    pub policy: StampPolicy,
    pub error: Option<String>,
}

pub(super) async fn run(
    layout: &ProvenanceLayout,
    scope: &provenance_core::ScopeId,
    policy: FreshnessPolicy,
) -> anyhow::Result<Freshness> {
    match policy {
        FreshnessPolicy::CatchUp => match catch_up(layout).await {
            Ok(pool) => Ok(Freshness {
                pool,
                snapshot: None,
                policy: StampPolicy::CatchUp,
                error: None,
            }),
            Err(error) => stored(layout, error).await,
        },
        FreshnessPolicy::AnnotateOnly => {
            let pool = open_stored(layout)
                .await
                .map_err(|error| no_projection(layout, &error))?;
            if let Err(error) = ensure_current_schema(&pool, layout).await {
                crate::cache::close_cache(&pool).await?;
                return Err(error);
            }
            Ok(Freshness {
                pool,
                snapshot: None,
                policy: StampPolicy::AnnotateOnly,
                error: None,
            })
        }
        FreshnessPolicy::RefuseStale => super::refuse_stale::run(layout, scope).await,
    }
}

/// The guard is held across the open, so two first reads on a fresh clone
/// cannot both create the file. On a file still in DELETE mode the open
/// waits for the switch to WAL, at most the retry's deadline plus one
/// busy timeout (`cache::WalSwitchRetry`); once the file is WAL the switch
/// costs nothing.
#[rule("rule_read_holds_guard_for_freshness_only")]
async fn catch_up(layout: &ProvenanceLayout) -> anyhow::Result<SqlitePool> {
    let guard = publication_guard(layout).await?;
    let pool = match catch_up_once(&guard, layout).await {
        Ok(pool) => pool,
        Err(error) if crate::cache::is_corrupt_database_error(&error) => {
            crate::cache::remove_corrupt_cache_files(layout)?;
            catch_up_once(&guard, layout).await?
        }
        Err(error) => return Err(error),
    };
    drop(guard);
    Ok(pool)
}

async fn catch_up_once(
    guard: &crate::publication::PublicationGuard,
    layout: &ProvenanceLayout,
) -> anyhow::Result<SqlitePool> {
    let pool = open_cache(layout).await?;
    if let Err(error) = catch_up_with_guard(guard, &pool, layout).await {
        let _ = crate::cache::close_cache(&pool).await;
        return Err(error);
    }
    Ok(pool)
}

/// The read at the stored serial after a failed freshness step. A cache
/// directory this process cannot write is the one case WAL changes: the
/// `-shm` file cannot be created, so the database opens as an immutable
/// image.
#[rule("rule_failed_freshness_answers_at_stored_serial")]
async fn stored(layout: &ProvenanceLayout, error: anyhow::Error) -> anyhow::Result<Freshness> {
    let text = format!("{error:#}");
    let pool = open_stored(layout)
        .await
        .map_err(|_| ReadRefusal::NoProjection {
            database: layout.cache_db_path(),
            because: format!(" (catch-up failed: {text})"),
        })?;
    let has_revision: Result<Option<i64>, sqlx::Error> =
        sqlx::query_scalar("SELECT 1 FROM projection_revision LIMIT 1")
            .fetch_optional(&pool)
            .await;
    match has_revision {
        Ok(Some(_)) => {}
        Ok(None) => {
            crate::cache::close_cache(&pool).await?;
            return Err(ReadRefusal::NoProjection {
                database: layout.cache_db_path(),
                because: format!(" (catch-up failed: {text})"),
            }
            .into());
        }
        Err(error) if is_missing_table(&error) => {
            crate::cache::close_cache(&pool).await?;
            return Err(ReadRefusal::NoProjection {
                database: layout.cache_db_path(),
                because: format!(" (catch-up failed: {text})"),
            }
            .into());
        }
        Err(error) => {
            let _ = crate::cache::close_cache(&pool).await;
            return Err(error.into());
        }
    }
    if let Err(error) = ensure_current_schema(&pool, layout).await {
        crate::cache::close_cache(&pool).await?;
        return Err(error);
    }
    Ok(Freshness {
        pool,
        snapshot: None,
        policy: StampPolicy::CatchUpFailed,
        error: Some(text),
    })
}

/// Under `annotate_only` a database behind on migrations or validation refuses: no
/// freshness step will bring it forward. A file with no migration table
/// at all is behind too. So is a half-migrated file: a migration commits
/// and forgets the family digests, and the rebuild that refills the
/// tables runs after it, so a revision beside no digests means the tables
/// are empty and no freshness step will run to fill them. Digest rows are
/// one per scope, so a manifest that names no scope has none to lose and
/// is not read as that window.
#[rule("rule_annotate_only_refuses_a_half_migrated_projection")]
pub(super) async fn ensure_current_schema(
    pool: &SqlitePool,
    layout: &ProvenanceLayout,
) -> anyhow::Result<()> {
    let behind = ReadRefusal::SchemaBehind {
        database: layout.cache_db_path(),
    };
    let applied = match migrations::applied_migrations(pool).await {
        Ok(applied) => applied,
        Err(error)
            if error
                .downcast_ref::<sqlx::Error>()
                .is_some_and(is_missing_table) =>
        {
            return Err(behind.into())
        }
        Err(error) => return Err(error),
    };
    if !applied
        .iter()
        .any(|id| id == migrations::LATEST_MIGRATION_ID)
    {
        return Err(behind.into());
    }
    let validation: Option<i64> =
        sqlx::query_scalar("SELECT version FROM projection_validation WHERE only_row = 1")
            .fetch_optional(pool)
            .await?;
    if validation.is_none_or(|version| version < i64::from(crate::VALIDATION_VERSION)) {
        return Err(behind.into());
    }
    let half_migrated: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM projection_revision) \
         AND NOT EXISTS (SELECT 1 FROM projection_family_digests)",
    )
    .fetch_one(pool)
    .await?;
    if half_migrated && !crate::cache::scope_ids(&layout.state_dir())?.is_empty() {
        return Err(ReadRefusal::HalfMigrated {
            database: layout.cache_db_path(),
        }
        .into());
    }
    Ok(())
}

/// Whether an error says a table this schema expects is not there.
pub fn is_missing_table(error: &sqlx::Error) -> bool {
    match error {
        sqlx::Error::Database(database) => database.message().contains("no such table"),
        _ => false,
    }
}

pub(super) fn no_projection(layout: &ProvenanceLayout, error: &anyhow::Error) -> anyhow::Error {
    ReadRefusal::NoProjection {
        database: layout.cache_db_path(),
        because: format!(" ({error:#})"),
    }
    .into()
}

/// A permission failure selects an immutable image of the stored projection.
#[rule("rule_read_only_checkout_answers_as_an_immutable_image")]
pub(super) async fn open_stored(layout: &ProvenanceLayout) -> anyhow::Result<SqlitePool> {
    match open_existing_cache(layout).await {
        Ok(pool) => Ok(pool),
        Err(error) if permission_failure(layout, &error) => open_immutable_cache(layout).await,
        Err(error) => Err(error),
    }
}

pub(super) fn permission_failure(layout: &ProvenanceLayout, error: &anyhow::Error) -> bool {
    if error.chain().any(|source| {
        source
            .downcast_ref::<std::io::Error>()
            .is_some_and(|error| {
                matches!(
                    error.kind(),
                    std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem
                )
            })
    }) {
        return true;
    }
    // SQLite omits the OS error. PERM and the permission-specific READONLY
    // codes identify access failures. CANTOPEN and IOERR_SHMOPEN need an
    // OS check because a missing database can also produce CANTOPEN.
    let code = error
        .downcast_ref::<sqlx::Error>()
        .and_then(sqlx::Error::as_database_error)
        .and_then(sqlx::error::DatabaseError::code);
    match code.as_deref() {
        Some("3" | "8" | "520" | "1544") => true,
        Some("14" | "4618") => std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(layout.cache_db_path())
            .is_err_and(|error| {
                matches!(
                    error.kind(),
                    std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem
                )
            }),
        _ => false,
    }
}
