//! The archive step that succeeds (`OAR-openspec-archive.md` OAR-FR-KGDP
//! through OAR-FR-SOFQ, OAR-FR-MSOM, OAR-FR-LUSO), with the OpenSpec CLI
//! faked.

use super::archive_support::*;
use super::*;
use crate::openspec_archive::ArchivedChange;

fn archived(change: &str) -> ArchivedChange {
    ArchivedChange { change: change.into(), archived_as: format!("{DATE}-{change}") }
}

// OAR-FR-KGDP, OAR-FR-SEQU, OAR-FR-AEOK, OAR-FR-IAKL, OAR-FR-VAGH,
// OAR-FR-LZLS, OAR-FR-BLBJ, OAR-FR-SOFQ, OAR-FR-HQAI, OSM-FR-GMKV: the change of a completed
// apply run is checked with one `instructions apply`, archived with one
// `archive <change> --json --yes` in the stream's working copy, and committed
// on the stream branch as one commit of exactly the archive's paths; the
// pull request carries it, and the step names it.
#[test]
fn a_built_change_is_archived_on_the_stream() {
    let (fx, runner, _) = archive_fixture(ALL_DONE);
    let stream = stream_with_changes(&fx, "editor", &["add-logout"]);
    completed_apply(&fx, &stream, "add-logout", "2026-11-10T10:00:00Z");
    let stream_before = tip(&fx, &stream.branch);

    let result = archive(&fx, &stream).expect("archived");

    assert_eq!(result, vec![archived("add-logout")]);
    assert_eq!(
        messages_since(&fx, &stream.branch, stream_before),
        ["Archive OpenSpec change add-logout"]
    );
    let archive_commit = tip(&fx, &stream.branch);
    let message = fx.repo().find_commit(archive_commit).unwrap().message().unwrap().to_string();
    assert_eq!(message, "Archive OpenSpec change add-logout", "one line with no body");
    assert_eq!(
        commit_paths(&fx, archive_commit),
        [
            "openspec/changes/add-logout/proposal.md".to_string(),
            "openspec/changes/add-logout/specs/auth/spec.md".to_string(),
            "openspec/changes/add-logout/tasks.md".to_string(),
            format!("openspec/changes/archive/{DATE}-add-logout/proposal.md"),
            format!("openspec/changes/archive/{DATE}-add-logout/specs/auth/spec.md"),
            format!("openspec/changes/archive/{DATE}-add-logout/tasks.md"),
            "openspec/specs/auth/spec.md".to_string(),
        ]
    );
    // The stream holds the code, the live spec, and the archive.
    let base = stream.worktree();
    assert_eq!(std::fs::read_to_string(base.join("src.txt")).unwrap(), "built by editor\n");
    assert!(std::fs::read_to_string(base.join("openspec/specs/auth/spec.md"))
        .unwrap()
        .contains("From add-logout"));
    assert!(!base.join("openspec/changes/add-logout").exists());
    assert!(dirty(&stream.worktree()).is_empty(), "the stream is clean");
    // OAR-FR-AEOK: after the CLI check, one `instructions apply` and one
    // `archive`, both in the stream's working copy.
    let calls: Vec<_> =
        runner.inner.calls().into_iter().filter(|c| c.args[0] != "--version").collect();
    let names: Vec<&str> = calls.iter().map(|c| c.args[0].as_str()).collect();
    assert_eq!(names, ["instructions", "archive"]);
    assert_eq!(calls[0].args[1], "apply");
    assert!(calls[0].args.contains(&"add-logout".to_string()), "{:?}", calls[0].args);
    assert_eq!(calls[1].args, ["archive", "add-logout", "--json", "--yes"]);
    for call in &calls {
        assert_eq!(canonical(&call.cwd), canonical(&stream.worktree()), "{:?}", call.args);
    }
    // OAR-FR-HQAI: the commit is told with the stream, the change, the archive
    // folder, the count of committed paths, and the duration.
    let record = one_record(&stream, "openspec archive committed");
    assert_eq!(record.level, crate::logging::LogLevel::Info);
    assert_eq!(record.fields["change"], "add-logout");
    assert_eq!(record.fields["archivedAs"], format!("{DATE}-add-logout").as_str());
    assert_eq!(record.fields["paths"], 7);
    assert!(record.fields["durationMs"].is_u64());
    // OSM-FR-GMKV: the change workspace now reads the change as archived.
    let read = tauri::async_runtime::block_on(crate::openspec::change::read_openspec_change(
        fx.app.clone(),
        crate::openspec::ChangeLocation::Stream { stream_id: stream.id.clone() },
        "add-logout".into(),
        Default::default(),
    ));
    let failure = read.unwrap_err();
    assert_eq!(failure.code, "change_archived");
    assert_eq!(failure.detail, Some(format!("{DATE}-add-logout")));
    // The archive commit makes no run record: no merge run.
    let key = fx.project_key();
    let fs = fx.app.state::<crate::fs::FsAccessState>().get().unwrap();
    let base = crate::graduation::StoreBase::new(canonical(fx.store.path()));
    assert!(read_queue_index(&fs, &base, &key).runs.iter().all(|entry| !entry.merge));
}

// OAR-FR-SURB, OAR-FR-KGDP: the changes are archived in the order in which the
// first apply run of each completed, once each; a reverted run and a change whose folder is gone are not archived.
#[test]
fn the_changes_are_archived_in_the_order_their_first_run_completed() {
    let (fx, runner, _) = archive_fixture(ALL_DONE);
    let stream = stream_with_changes(&fx, "editor", &["first-done", "second-done", "reverted"]);
    completed_apply(&fx, &stream, "second-done", "2026-11-10T12:00:00Z");
    completed_apply(&fx, &stream, "first-done", "2026-11-10T11:00:00Z");
    completed_apply(&fx, &stream, "second-done", "2026-11-10T09:00:00Z");
    completed_apply(&fx, &stream, "missing-folder", "2026-11-10T08:00:00Z");
    let mut reverted = completed_apply(&fx, &stream, "reverted", "2026-11-10T07:00:00Z");
    reverted.reverts.push(Landing {
        branch: stream.branch.clone(),
        commit: tip(&fx, &stream.branch).to_string(),
        at: "2026-11-10T07:30:00Z".into(),
    });
    save_run(&fx.app, &mut reverted).unwrap();

    let result = archive(&fx, &stream).expect("archived");

    assert_eq!(result, vec![archived("second-done"), archived("first-done")]);
    let archives: Vec<String> = runner.archive_calls().into_iter().map(|a| a[1].clone()).collect();
    assert_eq!(archives, ["second-done", "first-done"]);
    assert_eq!(runner.inner.calls_of("instructions"), 2);
    assert!(stream.worktree().join("openspec/changes/reverted").is_dir());
}

// OAR-FR-LZLW: a stream with no change to archive starts no CLI process and
// makes no archive commit.
#[test]
fn a_stream_with_no_change_to_archive_archives_nothing() {
    let (fx, runner, _) = archive_fixture(ALL_DONE);
    let stream = stream_with_changes(&fx, "editor", &["add-logout"]);
    let before = runner.inner.calls().len();
    let stream_before = tip(&fx, &stream.branch);

    let result = archive(&fx, &stream).expect("archived");

    assert!(result.is_empty());
    assert_eq!(runner.inner.calls().len(), before, "no CLI process");
    assert_eq!(tip(&fx, &stream.branch), stream_before, "no archive commit");
    assert!(stream.worktree().join("openspec/changes/add-logout").is_dir());
}

// OAR-FR-MSOM, OAR-FR-LUSO, CST-FR-YKGS, CAR-FR-MKQC, CEP-FR-KBZY,
// NCP-FR-CYQJ, CMS-FR-ZILU: the records of the change move to
// `changes/<stream-id>/archive/<archivedAs>/` with the commit, so a change of
// the same name starts with none; a target that exists gets the lowest free
// suffix from `-2`.
#[test]
fn the_records_of_the_change_move_to_the_archive_folder() {
    let (fx, _, _) = archive_fixture(ALL_DONE);
    let stream = stream_with_changes(&fx, "editor", &["add-logout"]);
    completed_apply(&fx, &stream, "add-logout", "2026-11-10T10:00:00Z");
    write_record(&fx, &stream, "add-logout", "statistics.jsonl", "{}\n");
    write_record(&fx, &stream, "add-logout", "comments/t1.jsonl", "{}\n");
    write_record(
        &fx,
        &stream,
        "add-logout",
        "proposals/p1.toml",
        &edit_proposal(&stream, "add-logout", "accepted", false),
    );
    write_record(&fx, &stream, "add-logout", "split.toml", "x = 1\n");
    let archive_root = records_store(&fx).path().join("changes").join(&stream.id).join("archive");
    std::fs::create_dir_all(archive_root.join(format!("{DATE}-add-logout"))).unwrap();
    std::fs::create_dir_all(archive_root.join(format!("{DATE}-add-logout-2"))).unwrap();

    archive(&fx, &stream).expect("archived");

    let moved = archive_root.join(format!("{DATE}-add-logout-3"));
    for rel in ["statistics.jsonl", "comments/t1.jsonl", "proposals/p1.toml", "split.toml"] {
        assert!(moved.join(rel).is_file(), "{rel} moved");
    }
    let store = records_store(&fx);
    assert!(!store.path().join("changes").join(&stream.id).join("add-logout").exists());
    assert!(
        crate::change_proposals::list_proposals_impl(&store, &stream.id, "add-logout").is_empty()
    );
}

// OAR-FR-LUSO: a change with no store folder moves nothing, and the target
// rule picks the first free name.
#[test]
fn a_change_with_no_records_moves_nothing() {
    let (fx, _, _) = archive_fixture(ALL_DONE);
    let stream = stream_with_changes(&fx, "editor", &["add-logout"]);
    completed_apply(&fx, &stream, "add-logout", "2026-11-10T10:00:00Z");
    archive(&fx, &stream).expect("archived");
    let store = records_store(&fx);
    assert!(!store.path().join("changes").join(&stream.id).exists());
    let target = crate::openspec_archive::store_target(&store, &stream.id, "2026-11-11-x");
    assert_eq!(target, Path::new("changes").join(&stream.id).join("archive/2026-11-11-x"));
}

// OAR-FR-KSZI: a store move that fails is told with `store_move_failed`, does
// not refuse the merge, and leaves the folder and the commit where they are.
#[cfg(unix)]
#[test]
fn a_store_move_that_fails_does_not_refuse_the_end() {
    let (fx, _, _) = archive_fixture(ALL_DONE);
    let stream = stream_with_changes(&fx, "editor", &["add-logout"]);
    completed_apply(&fx, &stream, "add-logout", "2026-11-10T10:00:00Z");
    write_record(&fx, &stream, "add-logout", "statistics.jsonl", "{}\n");
    let folder = records_store(&fx).path().join("changes").join(&stream.id).join("add-logout");
    // A link in the tree is refused by the move under the filesystem policy.
    std::os::unix::fs::symlink(folder.join("statistics.jsonl"), folder.join("link")).unwrap();

    let result = archive(&fx, &stream).expect("archived");

    assert_eq!(result.len(), 1);
    assert!(folder.join("statistics.jsonl").is_file(), "the folder stays");
    assert_eq!(
        fx.repo().find_commit(tip(&fx, &stream.branch)).unwrap().summary().ok().flatten(),
        Some("Archive OpenSpec change add-logout")
    );
    let warned: Vec<_> = stream_records(&stream)
        .into_iter()
        .filter(|r| r.fields.get("code") == Some(&serde_json::json!("store_move_failed")))
        .collect();
    assert_eq!(warned.len(), 1, "{warned:?}");
    assert_eq!(warned[0].level, crate::logging::LogLevel::Warn);
    assert_eq!(warned[0].fields["stream_id"], stream.id.as_str());
    assert_eq!(warned[0].fields["change"], "add-logout");
}
