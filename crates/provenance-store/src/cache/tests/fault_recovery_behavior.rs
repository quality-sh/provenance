//! Regression tests for cache corruption recovery, checked WAL checkpointing,
//! read-only half-migrated refusal, and URI metacharacter paths.

use super::super::*;
use super::fixtures::seeded_layout;
use super::wal_behavior::wal_files;
use crate::layout::ProvenanceLayout;
use crate::operations::queries;
use crate::operations::read_policy::{FreshnessPolicy, ReadPolicy};
use crate::operations::reader::ReadRefusal;
use provenance_core::protocol::{GetQuery, SearchQuery, StampPolicy, SDK_PROTOCOL_VERSION};
use provenance_core::NodeType;

#[cfg(unix)]
struct RestorePerms(Vec<(camino::Utf8PathBuf, std::fs::Permissions)>);

#[cfg(unix)]
impl RestorePerms {
    fn set(&mut self, path: camino::Utf8PathBuf, mode: u32) {
        use std::os::unix::fs::PermissionsExt;
        let previous = std::fs::metadata(&path).unwrap().permissions();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
        self.0.push((path, previous));
    }
}

#[cfg(unix)]
impl Drop for RestorePerms {
    fn drop(&mut self) {
        for (path, permissions) in self.0.drain(..).rev() {
            let _ = std::fs::set_permissions(path, permissions);
        }
    }
}

#[cfg(unix)]
fn directory_is_writable_despite_0555(dir: &camino::Utf8Path) -> bool {
    let probe = dir.join("perm-probe");
    if std::fs::write(&probe, b"").is_ok() {
        let _ = std::fs::remove_file(probe);
        return true;
    }
    false
}

/// Fault #2: `CatchUpFailed` must refuse a `HalfMigrated` cache instead of
/// returning empty rows with an attested stamp.
#[cfg(unix)]
#[tokio::test]
async fn catch_up_failed_refuses_half_migrated_cache_on_read_only_dir() {
    let (_dir, layout, scope) = seeded_layout();
    materialize_state(&layout).await.unwrap();

    let pool = open_cache(&layout).await.unwrap();
    for table in [
        "projection_family_digests",
        "projection_unit_digests",
        "requirements",
    ] {
        sqlx::query(&format!("DELETE FROM {table}"))
            .execute(&pool)
            .await
            .unwrap();
    }
    close_cache(&pool).await.unwrap();

    let mut restore = RestorePerms(Vec::new());
    restore.set(layout.cache_db_path(), 0o444);
    restore.set(layout.cache_dir(), 0o555);
    if directory_is_writable_despite_0555(&layout.cache_dir()) {
        return;
    }

    let error = queries::get(
        Some(layout.root().to_path_buf()),
        &scope,
        ReadPolicy::with_freshness(FreshnessPolicy::CatchUp),
        GetQuery {
            protocol_version: Some(SDK_PROTOCOL_VERSION),
            node_type: NodeType::Requirement,
            id: "req_schads_overtime".into(),
            include_retired: false,
        },
    )
    .await
    .unwrap_err();
    assert!(
        matches!(
            error.downcast_ref::<ReadRefusal>(),
            Some(ReadRefusal::HalfMigrated { .. })
        ),
        "expected HalfMigrated refusal on CatchUpFailed, got: {error:#}"
    );
}

/// Fault #4: `materialize_state` checkpoints WAL frames into `provenance.db`
/// and leaves no sidecars, and `checkpoint_wal` surfaces SQLite checkpoint
/// errors instead of silently ignoring them.
#[tokio::test]
async fn materialize_checkpoints_wal_and_checkpoint_wal_surfaces_errors() {
    let (_dir, layout, _scope) = seeded_layout();
    materialize_state(&layout).await.unwrap();
    assert_eq!(wal_files(&layout), Vec::<String>::new());

    // Copy only provenance.db (without any -wal/-shm) and verify immutable read
    // sees the materialized records.
    let copy_dir = tempfile::tempdir().unwrap();
    let copy_root = camino::Utf8PathBuf::from_path_buf(copy_dir.path().to_path_buf()).unwrap();
    let copy_layout = ProvenanceLayout::new(copy_root);
    std::fs::create_dir_all(copy_layout.cache_dir()).unwrap();
    std::fs::copy(layout.cache_db_path(), copy_layout.cache_db_path()).unwrap();

    let immutable = open_immutable_cache(&copy_layout).await.unwrap();
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM requirements")
        .fetch_one(&immutable)
        .await
        .unwrap();
    assert!(count >= 1, "checkpointed .db alone must hold requirements");
    close_cache(&immutable).await.unwrap();

    // `checkpoint_wal` must propagate SQLite errors when a WAL checkpoint
    // cannot write to the main database (e.g. a read-only WAL connection
    // attempting to checkpoint uncheckpointed frames).
    let writer = open_cache(&layout).await.unwrap();
    sqlx::query("CREATE TABLE checkpoint_probe (x INTEGER)")
        .execute(&writer)
        .await
        .unwrap();
    sqlx::query("INSERT INTO checkpoint_probe VALUES (1)")
        .execute(&writer)
        .await
        .unwrap();
    let ro_pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(
            SqliteConnectOptions::new()
                .filename(layout.cache_db_path())
                .read_only(true),
        )
        .await
        .unwrap();
    let err = checkpoint_wal(&ro_pool)
        .await
        .expect_err("checkpoint_wal must surface errors on uncheckpointable pool");
    assert!(
        err.to_string().contains("checkpoint cache WAL"),
        "unexpected error: {err:#}"
    );
    let ro_pool_for_close = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(
            SqliteConnectOptions::new()
                .filename(layout.cache_db_path())
                .read_only(true),
        )
        .await
        .unwrap();
    let close_err = close_cache(&ro_pool_for_close)
        .await
        .expect_err("close_cache must surface WAL checkpoint I/O errors");
    assert!(
        close_err.to_string().contains("checkpoint cache WAL"),
        "unexpected close error: {close_err:#}"
    );
    assert_eq!(
        ro_pool_for_close.size(),
        0,
        "pool must still close on checkpoint error"
    );
    ro_pool.close().await;
    close_cache(&writer).await.unwrap();
    assert_eq!(wal_files(&layout), Vec::<String>::new());
}

/// Fault #5: `materialize_state`, `materialize_empty_state`, and default
/// `CatchUp` reads recover from truncated (SQLITE_CORRUPT) and non-database
/// (SQLITE_NOTADB) derived cache files.
#[tokio::test]
async fn materialize_and_catch_up_recover_from_corrupt_or_truncated_cache() {
    let (_dir, layout, scope) = seeded_layout();
    materialize_state(&layout).await.unwrap();

    // Case A: truncated 512-byte database plus stale sidecars.
    std::fs::OpenOptions::new()
        .write(true)
        .open(layout.cache_db_path())
        .unwrap()
        .set_len(512)
        .unwrap();
    std::fs::write(format!("{}-wal", layout.cache_db_path()), b"garbage-wal").unwrap();
    std::fs::write(format!("{}-shm", layout.cache_db_path()), b"garbage-shm").unwrap();

    let report = materialize_state(&layout)
        .await
        .expect("materialize must recover from truncated cache");
    assert!(report.records_loaded >= 1);
    assert_eq!(wal_files(&layout), Vec::<String>::new());

    // Case B: garbage non-SQLite bytes -> materialize_state recovers.
    std::fs::write(
        layout.cache_db_path(),
        "NOT A SQLITE DATABASE".repeat(100),
    )
    .unwrap();
    let report = materialize_state(&layout)
        .await
        .expect("materialize must recover from garbage header");
    assert!(report.records_loaded >= 1);

    // Case C: garbage bytes -> default CatchUp read recovers and answers.
    std::fs::write(
        layout.cache_db_path(),
        "NOT A SQLITE DATABASE".repeat(100),
    )
    .unwrap();
    let answer = queries::get(
        Some(layout.root().to_path_buf()),
        &scope,
        ReadPolicy::default(),
        GetQuery {
            protocol_version: Some(SDK_PROTOCOL_VERSION),
            node_type: NodeType::Requirement,
            id: "req_schads_overtime".into(),
            include_retired: false,
        },
    )
    .await
    .expect("default catch-up read must recover from corrupt cache");
    assert!(answer.result.found);
    assert_eq!(answer.stamp.policy, StampPolicy::CatchUp);

    // Case D: materialize_empty_state recovers from garbage bytes.
    std::fs::write(
        layout.cache_db_path(),
        "NOT A SQLITE DATABASE".repeat(100),
    )
    .unwrap();
    materialize_empty_state(&layout)
        .await
        .expect("materialize_empty_state must recover from corrupt cache");
}

/// Fault #6 verification: read-only `.provenance/cache` immediately after
/// `materialize_state` answers structured search under all freshness policies.
#[cfg(unix)]
#[tokio::test]
async fn read_only_cache_after_materialize_answers_search_under_all_policies() {
    let (_dir, layout, scope) = seeded_layout();
    materialize_state(&layout).await.unwrap();

    let mut restore = RestorePerms(Vec::new());
    restore.set(layout.cache_db_path(), 0o644);
    restore.set(layout.cache_dir(), 0o555);
    if directory_is_writable_despite_0555(&layout.cache_dir()) {
        return;
    }

    for (policy, expected_stamp) in [
        (FreshnessPolicy::CatchUp, StampPolicy::CatchUpFailed),
        (FreshnessPolicy::AnnotateOnly, StampPolicy::AnnotateOnly),
        (FreshnessPolicy::RefuseStale, StampPolicy::RefuseStale),
    ] {
        let answer = queries::search(
            Some(layout.root().to_path_buf()),
            &scope,
            ReadPolicy::with_freshness(policy),
            SearchQuery {
                protocol_version: Some(SDK_PROTOCOL_VERSION),
                text: "overtime".into(),
                node_types: Vec::new(),
                include_retired: false,
                limit: 20,
            },
        )
        .await
        .unwrap_or_else(|err| panic!("search failed under {policy:?}: {err:#}"));
        assert!(!answer.result.nodes.is_empty());
        assert_eq!(answer.stamp.policy, expected_stamp);
    }
}

/// Fault #7: `open_cache`, `open_immutable_cache`, and `close_cache` preserve
/// exact paths containing SQLite URI metacharacters (`#`, `?`, `%20`), even
/// when closing an immutable pool in a read-only cache directory.
#[cfg(unix)]
#[tokio::test]
async fn cache_open_and_immutable_close_preserve_uri_metacharacter_paths() {
    for meta in ["repo#1", "repo?mode=ro", "repo%20space"] {
        let outer = tempfile::tempdir().unwrap();
        let repo_dir = outer.path().join(meta);
        std::fs::create_dir_all(&repo_dir).unwrap();
        let layout =
            ProvenanceLayout::new(camino::Utf8PathBuf::from_path_buf(repo_dir).unwrap());
        materialize_empty_state(&layout).await.unwrap();
        assert!(
            layout.cache_db_path().exists(),
            "cache db missing for {meta}"
        );

        let mut restore = RestorePerms(Vec::new());
        restore.set(layout.cache_dir(), 0o555);
        if directory_is_writable_despite_0555(&layout.cache_dir()) {
            continue;
        }
        let immutable = open_immutable_cache(&layout)
            .await
            .unwrap_or_else(|err| panic!("open_immutable_cache failed for {meta}: {err:#}"));
        close_cache(&immutable)
            .await
            .unwrap_or_else(|err| panic!("close_cache immutable failed for {meta}: {err:#}"));
    }
}
