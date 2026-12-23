//! The branch names in run records after the `synthesis` branch migration
//! renamed the stream branches (`SBM-synthesis-migration.md` SBM-FR-NZVI).

use super::*;

/// Give every branch name of the run that moved its new name. Answers whether
/// the record changed.
///
/// A title and a pull request stay: a title is text, and a pull request names a
/// branch of the remote, which the migration does not rename.
fn take_new_names(run: &mut GraduationRun, renamed: &[(String, String)]) -> bool {
    let mut names: Vec<&mut String> = Vec::new();
    if let Some(target) = run.direct_target.as_mut() {
        names.push(&mut target.branch);
    }
    if let Some(hold) = run.target_hold.as_mut() {
        names.push(&mut hold.expected_branch);
        names.extend(hold.actual_branch.as_mut());
    }
    names.extend(run.target_branch.as_mut());
    names
        .extend(run.landings.iter_mut().chain(&mut run.reverts).map(|landing| &mut landing.branch));
    if let Some(data) = run.pr_summary.as_mut() {
        names.extend([&mut data.head, &mut data.base]);
    }
    if let Some(data) = run.merge.as_mut() {
        names.extend([&mut data.stream_branch, &mut data.base_branch]);
        names.extend(data.pull.as_mut().map(|pull| &mut pull.branch));
    }
    let mut changed = false;
    for name in names {
        if let Some((_, new)) = renamed.iter().find(|(old, _)| old == name) {
            name.clone_from(new);
            changed = true;
        }
    }
    changed
}

/// SBM-FR-PMZL, SBM-FR-NZVI: write the new branch names into the run records of
/// the open project. A record that cannot be read or written is logged and left.
///
/// The records are written here and not through `save_run`: a rename is no move
/// of the run, so its update time stays.
pub fn on_branches_renamed<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    renamed: &[(String, String)],
) {
    let warn = |run_id: &str, reason: String| {
        logging::log_warn(
            app,
            &BUFFER,
            &[Domain::Backend],
            "a run record could not take its new branch name",
            log_fields! { "run_id" => run_id, "reason" => reason },
        );
    };
    let key = queue::project_key(app);
    let stores = store::store_fs(app).and_then(|fs| Ok((fs, store::store_base(app)?)));
    let (fs, base) = match stores {
        Ok(_) if key.is_empty() => return warn("", ERR_NO_PROJECT_OPEN.to_string()),
        Ok(stores) => stores,
        Err(reason) => return warn("", reason),
    };
    let written = store::update_queue_index(app, &fs, &base, &key, |index| {
        let mut written = Vec::new();
        for entry in &mut index.runs {
            let mut run = match store::read_run_record(&fs, &base, &entry.run_id) {
                Ok(run) => run,
                Err(reason) => {
                    warn(&entry.run_id, reason);
                    continue;
                }
            };
            if !take_new_names(&mut run, renamed) {
                continue;
            }
            if let Err(reason) = store::write_run_record(&fs, &base, &run) {
                warn(&entry.run_id, reason);
                continue;
            }
            // GRD-FR-HMDW: the head names the queue of a PR summary run.
            if let Some(data) = run.pr_summary.as_ref() {
                entry.pr_head.clone_from(&data.head);
            }
            written.push(run);
        }
        Ok(written)
    });
    // An order that cannot be read or written is already an `ERROR` record, or
    // is reported here.
    match written {
        Ok(written) => {
            logging::log_info(
                app,
                &BUFFER,
                &[Domain::Backend],
                "run records took the new branch names",
                log_fields! { "runs" => written.len() as i64 },
            );
            written.iter().for_each(|run| events::announce_queue(app, run));
        }
        Err(reason) => warn("", reason),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD: &str = "synthesis/a";
    const NEW: &str = "synthesis-work/a";

    /// A run that names `branch` in each field that holds a branch name.
    fn run_on(branch: &str) -> GraduationRun {
        let landing = Landing { branch: branch.into(), commit: "c".into(), at: "t".into() };
        let mut run = GraduationRun::new_for_test("g1", "d1", "2026-05-15T08:00:00Z");
        run.direct_target = Some(DirectTarget {
            worktree_path: "/w".into(),
            worktree_name: "w".into(),
            branch: branch.into(),
        });
        run.target_branch = Some(branch.into());
        run.target_hold = Some(TargetHold {
            code: HOLD_TARGET_BRANCH_CHANGED.into(),
            expected_branch: branch.into(),
            actual_branch: Some(branch.into()),
        });
        run.landings = vec![landing.clone()];
        run.reverts = vec![landing];
        run.pr_summary = Some(PrSummaryData {
            name: pr_summary_title(OLD),
            head: branch.into(),
            base: branch.into(),
            mode: PrSummaryMode::Diff,
            head_tip: None,
            merge_base: None,
            inputs: Vec::new(),
            result: None,
        });
        run.merge = Some(GraduationMergeData {
            name: pull_title("origin/a", OLD),
            stream_branch: branch.into(),
            base_branch: branch.into(),
            base_tip: String::new(),
            stream_tip: String::new(),
            merge_base: String::new(),
            snapshot_commit: String::new(),
            changed_paths: Vec::new(),
            unresolved_paths: Vec::new(),
            conflicts: Vec::new(),
            restarts: Vec::new(),
            carried_commit: None,
            result: None,
            pull: Some(PullMergeSubject {
                branch: branch.into(),
                upstream: "origin/a".into(),
                source: PullSource::Upstream,
                worktree_path: "/w".into(),
                strategy: Default::default(),
            }),
            openspec_gate: false,
        });
        run
    }

    /// The whole record, so a field that must not move is compared too.
    fn stored(run: &GraduationRun) -> serde_json::Value {
        serde_json::to_value(run).unwrap()
    }

    // SBM-FR-NZVI: each branch name moves, and a title stays.
    #[test]
    fn a_run_takes_the_new_name_in_each_branch_field() {
        let renamed = [(OLD.to_string(), NEW.to_string())];
        let mut run = run_on(OLD);
        assert!(take_new_names(&mut run, &renamed));
        assert_eq!(stored(&run), stored(&run_on(NEW)));
        assert!(!take_new_names(&mut run, &renamed), "a second pass changes nothing");

        let mut other = run_on("main");
        assert!(!take_new_names(&mut other, &renamed));
        assert_eq!(stored(&other), stored(&run_on("main")), "a branch that did not move stays");
    }
}
