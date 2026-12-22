//! The assertions one recorded dispatch reads (GTE-FR-XKGB).
//!
//! Split out of `scenario.rs`, which had reached a thousand lines. What a
//! scenario chain says and what it asserts are unchanged; the language's own
//! entry point stays [`super::scenario::Scenario`].

use std::path::{Path, PathBuf};

use super::super::Seen;
use crate::tools::agent_exec::TurnKind;

/// One recorded dispatch, with the assertions that read it (GTE-FR-XKGB).
pub(crate) struct DispatchAssert {
    pub(super) scenario: &'static str,
    pub(super) index: usize,
    pub(super) seen: Seen,
}

impl DispatchAssert {
    pub(crate) fn part(self, part: &str) -> Self {
        assert_eq!(
            self.seen.part, part,
            "[{}] dispatch {} is the {part} turn",
            self.scenario, self.index
        );
        self
    }

    pub(crate) fn purpose(self, purpose: &str) -> Self {
        assert_eq!(
            self.seen.purpose, purpose,
            "[{}] dispatch {} purpose",
            self.scenario, self.index
        );
        self
    }

    pub(crate) fn pass(self, pass: u32) -> Self {
        assert_eq!(self.seen.pass, pass, "[{}] dispatch {} pass", self.scenario, self.index);
        self
    }

    pub(crate) fn turn_kind(self, kind: TurnKind) -> Self {
        assert_eq!(
            self.seen.turn_kind, kind,
            "[{}] dispatch {} turn kind",
            self.scenario, self.index
        );
        self
    }

    pub(crate) fn directory(self, directory: &PathBuf) -> Self {
        assert_eq!(
            &self.seen.directory, directory,
            "[{}] dispatch {} execution directory",
            self.scenario, self.index
        );
        self
    }

    /// GRL-FR-DXLU / GRL-FR-OTRH: the instruction the turn was handed, whole.
    pub(crate) fn instruction(self, expected: &str) -> Self {
        assert_eq!(
            self.seen.instruction, expected,
            "[{}] dispatch {} instruction",
            self.scenario, self.index
        );
        self
    }

    /// GRL-FR-YKRI / GRL-FR-BIQX: the turn stood in a review checkout of its
    /// own, `rv-<nonce>` directly under the run home `home`.
    pub(crate) fn directory_is_review_checkout_under(self, home: &Path) -> Self {
        let name = self.seen.directory.file_name().map(|n| n.to_string_lossy().into_owned());
        assert!(
            self.seen.directory.parent().map(super::super::canonical)
                == Some(super::super::canonical(home))
                && name.is_some_and(|n| super::super::checkout_paths::is_nonced_name("rv", &n)),
            "[{}] dispatch {} stood in a review checkout under {}: {}",
            self.scenario,
            self.index,
            home.display(),
            self.seen.directory.display()
        );
        self
    }

    /// GRL-FR-YKRI: the turn stood somewhere other than `directory`: the
    /// stream's working copy for a review, or an earlier turn's checkout.
    pub(crate) fn directory_is_not(self, directory: &Path) -> Self {
        assert_ne!(
            self.seen.directory.as_path(),
            directory,
            "[{}] dispatch {} stood elsewhere than {}",
            self.scenario,
            self.index,
            directory.display()
        );
        self
    }

    /// GXD-FR-ODGX: one field of the structured task input.
    pub(crate) fn field(self, key: &str, value: &str) -> Self {
        assert_eq!(
            self.seen.instruction_field(key).as_deref(),
            Some(value),
            "[{}] dispatch {} carries {key}",
            self.scenario,
            self.index
        );
        self
    }

    pub(crate) fn field_contains(self, key: &str, fragment: &str) -> Self {
        let held = self.seen.instruction_field(key).unwrap_or_default();
        assert!(
            held.contains(fragment),
            "[{}] dispatch {} carries {key} holding {fragment:?}, but it holds {held:?}",
            self.scenario,
            self.index
        );
        self
    }

    /// GRL-FR-DWRG, GRL-FR-ZTQI: a field of any JSON shape, whole.
    pub(crate) fn field_is(self, key: &str, value: serde_json::Value) -> Self {
        assert_eq!(
            self.seen.input.get(key),
            Some(&value),
            "[{}] dispatch {} carries {key}",
            self.scenario,
            self.index
        );
        self
    }

    /// One value of any JSON shape, for a scenario that reads a part of it.
    pub(crate) fn json(&self, key: &str) -> serde_json::Value {
        self.seen.input.get(key).cloned().unwrap_or_default()
    }

    /// GRL-FR-DWRG: a list field holds `value` as one of its entries.
    pub(crate) fn list_holds(self, key: &str, value: serde_json::Value) -> Self {
        let held = self.json(key);
        assert!(
            held.as_array().is_some_and(|list| list.contains(&value)),
            "[{}] dispatch {} carries {value} in {key}, but it holds {held}",
            self.scenario,
            self.index
        );
        self
    }

    /// The input holds no value of any shape under `key`.
    pub(crate) fn lacks(self, key: &str) -> Self {
        assert_eq!(
            self.seen.input.get(key),
            None,
            "[{}] dispatch {} carries no {key}",
            self.scenario,
            self.index
        );
        self
    }

    pub(crate) fn has_no_field(self, key: &str) -> Self {
        assert!(
            self.seen.instruction_field(key).is_none(),
            "[{}] dispatch {} carries no {key}",
            self.scenario,
            self.index
        );
        self
    }

    /// GRB-FR-KMXT: the answers the author's decisions carry into a semantic
    /// turn, in order.
    pub(crate) fn decision_answers(self, answers: &[&str]) -> Self {
        let held: Vec<String> = self
            .seen
            .input
            .get("author_decisions")
            .and_then(|v| v.as_array())
            .map(|list| {
                list.iter()
                    .filter_map(|entry| {
                        entry.get("answer").and_then(|v| v.as_str()).map(str::to_string)
                    })
                    .collect()
            })
            .unwrap_or_default();
        assert_eq!(
            held,
            answers.iter().map(|a| a.to_string()).collect::<Vec<_>>(),
            "[{}] dispatch {} carries the author's decisions in order",
            self.scenario,
            self.index
        );
        self
    }

    /// How many entries one list field of the task input holds.
    pub(crate) fn list_len(self, key: &str, count: usize) -> Self {
        assert_eq!(
            self.seen.list_len(key),
            count,
            "[{}] dispatch {} carries {count} entries in {key}",
            self.scenario,
            self.index
        );
        self
    }

    /// GXD-FR-BJYT: the answers delivered into this turn, in order.
    pub(crate) fn escalation_answers(self, answers: &[&str]) -> Self {
        let held: Vec<String> = self
            .seen
            .input
            .get("escalation_answers")
            .and_then(|v| v.as_array())
            .map(|list| {
                list.iter()
                    .filter_map(|entry| {
                        entry.get("answer").and_then(|v| v.as_str()).map(str::to_string)
                    })
                    .collect()
            })
            .unwrap_or_default();
        assert_eq!(
            held,
            answers.iter().map(|a| a.to_string()).collect::<Vec<_>>(),
            "[{}] dispatch {} carries the author's answers in order",
            self.scenario,
            self.index
        );
        self
    }

    /// GXD-FR-BTIN: the decision ledger this turn carries, as
    /// `(question, answer, turn, pass)` in order. `key` is `decisions`, or
    /// `author_decisions` for a semantic turn.
    pub(crate) fn decisions(self, expected: &[(&str, &str, &str, u32)]) -> Self {
        let key = if self.seen.input.contains_key("author_decisions") {
            "author_decisions"
        } else {
            "decisions"
        };
        let text = |entry: &serde_json::Value, name: &str| {
            entry.get(name).and_then(|v| v.as_str()).unwrap_or_default().to_string()
        };
        let held: Vec<(String, String, String, u32)> = self
            .seen
            .input
            .get(key)
            .and_then(|v| v.as_array())
            .map(|list| {
                list.iter()
                    .map(|entry| {
                        (
                            text(entry, "question"),
                            text(entry, "answer"),
                            text(entry, "turn"),
                            entry.get("pass").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        let expected: Vec<(String, String, String, u32)> = expected
            .iter()
            .map(|(q, a, t, p)| (q.to_string(), a.to_string(), t.to_string(), *p))
            .collect();
        assert_eq!(
            held, expected,
            "[{}] dispatch {} carries the decision ledger in order",
            self.scenario, self.index
        );
        self
    }

    /// GRL-FR-AXSN: the IDs of the open findings this turn carries, in order.
    pub(crate) fn open_findings(self, ids: &[&str]) -> Self {
        let held: Vec<&str> = self.seen.input["open_findings"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|finding| finding["id"].as_str())
            .collect();
        assert_eq!(held, ids, "[{}] dispatch {} open findings", self.scenario, self.index);
        self
    }

    /// GXD-FR-HAQW: the IDs the milestone items of this turn may name.
    pub(crate) fn addressable(self, ids: &[&str]) -> Self {
        let held = &self.seen.addressable_ids;
        assert_eq!(held, ids, "[{}] dispatch {} addressable IDs", self.scenario, self.index);
        self
    }

    /// One whole field of the task input.
    pub(crate) fn json_field(self, key: &str, expected: &serde_json::Value) -> Self {
        let held = self.seen.input.get(key);
        assert_eq!(held, Some(expected), "[{}] dispatch {} {key}", self.scenario, self.index);
        self
    }

    /// GXD-FR-WRVH: the passes of the findings in this turn's review history,
    /// in order, one per finding.
    pub(crate) fn review_history_passes(self, passes: &[u32]) -> Self {
        let held: Vec<u32> = self
            .seen
            .input
            .get("review_history")
            .and_then(|v| v.as_array())
            .map(|list| {
                list.iter()
                    .map(|entry| entry.get("pass").and_then(|v| v.as_u64()).unwrap_or(0) as u32)
                    .collect()
            })
            .unwrap_or_default();
        assert_eq!(
            held, passes,
            "[{}] dispatch {} carries the review history",
            self.scenario, self.index
        );
        self
    }

    /// GXD-FR-MTVR: the execution timeout this dispatch was composed under.
    pub(crate) fn execution_timeout_ms(self, expected: u64) -> Self {
        assert_eq!(
            self.seen.timeout_ms, expected,
            "[{}] dispatch {} execution timeout",
            self.scenario, self.index
        );
        self
    }

    /// GXD-FR-XPUR: the vendor session this dispatch asked to resume.
    pub(crate) fn resumes_session(self, session_id: &str) -> Self {
        assert_eq!(
            self.seen.resume_session.as_deref(),
            Some(session_id),
            "[{}] dispatch {} resumes the session",
            self.scenario,
            self.index
        );
        self
    }

    /// GXD-FR-XPUR / GRL-FR-OTRH: this dispatch resumes no earlier session.
    /// EAC-FR-IGXZ: the dispatch carries `token` as its continuation token.
    pub(crate) fn resumes_with_token(self, token: &str) -> Self {
        assert_eq!(
            self.seen.resume_token.as_deref(),
            Some(token),
            "[{}] dispatch {} resumes with the continuation token",
            self.scenario,
            self.index
        );
        self
    }

    /// EAC-FR-WLOC / GXD-FR-GBBC: the vendor of the session this dispatch
    /// asked to resume, carried back unchanged.
    pub(crate) fn resumes_vendor(self, vendor: &str) -> Self {
        assert_eq!(
            self.seen.resume_vendor.as_deref(),
            Some(vendor),
            "[{}] dispatch {} resumes the session of the vendor",
            self.scenario,
            self.index
        );
        self
    }

    pub(crate) fn resumes_no_session(self) -> Self {
        assert_eq!(
            self.seen.resume_session, None,
            "[{}] dispatch {} resumes no session",
            self.scenario, self.index
        );
        self
    }

    /// GRL-FR-CKBL: what the ignore rules kept out, as this turn was told.
    pub(crate) fn hidden_paths(self, paths: &[&str]) -> Self {
        let mut held = self.seen.path_list("hidden_paths");
        held.sort();
        let mut expected: Vec<String> = paths.iter().map(|p| p.to_string()).collect();
        expected.sort();
        assert_eq!(held, expected, "[{}] dispatch {} hidden paths", self.scenario, self.index);
        self
    }

    /// GXD-FR-XQJR / GRB-FR-TOOU: a semantic turn, with its artifact mounted.
    pub(crate) fn semantic_turn(self) -> Self {
        assert_eq!(
            self.seen.turn_kind,
            TurnKind::SemanticRebase,
            "[{}] dispatch {} is a semantic turn",
            self.scenario,
            self.index
        );
        assert!(
            self.seen.semantic_mount,
            "[{}] dispatch {} carries the semantic-rebase mount",
            self.scenario, self.index
        );
        self
    }

    /// The paths the working copy held against the base commit when this turn
    /// started (GRL-FR-NVBZ: read from the copy, never from an envelope).
    pub(crate) fn changed_paths(self, paths: &[&str]) -> Self {
        let mut held = self.seen.path_list("changed_paths");
        held.sort();
        let mut expected: Vec<String> = paths.iter().map(|p| p.to_string()).collect();
        expected.sort();
        assert_eq!(held, expected, "[{}] dispatch {} changed paths", self.scenario, self.index);
        self
    }

    // -- the merge context of a merge run's turns (GTE-FR-RDPE) -------------------

    fn merge_value(&self, key: &str) -> Option<serde_json::Value> {
        self.seen.input.get("merge").and_then(|merge| merge.get(key)).cloned()
    }

    /// GRL-FR-TXEB: one scalar of the task's `merge` context.
    pub(crate) fn merge_field(self, key: &str, value: &str) -> Self {
        assert_eq!(
            self.merge_value(key).as_ref().and_then(|v| v.as_str()),
            Some(value),
            "[{}] dispatch {} carries merge.{key}",
            self.scenario,
            self.index
        );
        self
    }

    /// GRL-FR-TXEB: one list of paths of the task's `merge` context.
    pub(crate) fn merge_paths(self, key: &str, paths: &[&str]) -> Self {
        let mut held: Vec<String> = self
            .merge_value(key)
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default()
            .iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect();
        held.sort();
        let mut expected: Vec<String> = paths.iter().map(|p| p.to_string()).collect();
        expected.sort();
        assert_eq!(
            held, expected,
            "[{}] dispatch {} carries merge.{key}",
            self.scenario, self.index
        );
        self
    }

    /// GRL-FR-TXEB: what each side did to one unresolved path.
    pub(crate) fn merge_conflict(self, path: &str, base_change: &str, stream_change: &str) -> Self {
        let held =
            self.merge_value("conflicts").and_then(|v| v.as_array().cloned()).unwrap_or_default();
        let found = held
            .iter()
            .find(|entry| entry.get("path").and_then(|v| v.as_str()) == Some(path))
            .unwrap_or_else(|| {
                panic!("[{}] dispatch {} carries a conflict for {path}", self.scenario, self.index)
            });
        assert_eq!(
            (
                found.get("base_change").and_then(|v| v.as_str()),
                found.get("stream_change").and_then(|v| v.as_str())
            ),
            (Some(base_change), Some(stream_change)),
            "[{}] dispatch {} carries what each side did to {path}",
            self.scenario,
            self.index
        );
        self
    }

    /// GRL-FR-TXEB: a merge work turn carries no `reconciled_paths`, and an
    /// ordinary turn carries no `merge` context at all.
    pub(crate) fn merge_has_no(self, key: &str) -> Self {
        assert!(
            self.merge_value(key).is_none(),
            "[{}] dispatch {} carries no merge.{key}",
            self.scenario,
            self.index
        );
        self
    }

    pub(crate) fn has_no_merge(self) -> Self {
        assert!(
            self.seen.input.get("merge").is_none(),
            "[{}] dispatch {} carries no merge context",
            self.scenario,
            self.index
        );
        self
    }

    /// GRL-FR-GADT: the instruction is the merge work instruction, whole, and is
    /// none of the other three.
    pub(crate) fn merge_work_instruction(self) -> Self {
        let expected = crate::graduation::driver::prompts::MERGE_WORK_PROMPT.as_str();
        self.merge_instruction(expected)
    }

    /// GRL-FR-GADT: the instruction is the merge review instruction, whole, and
    /// is none of the other three.
    pub(crate) fn merge_review_instruction(self) -> Self {
        let expected = crate::graduation::driver::prompts::MERGE_REVIEW_PROMPT.as_str();
        self.merge_instruction(expected)
    }

    fn merge_instruction(self, expected: &str) -> Self {
        use crate::graduation::driver::prompts as p;
        assert_eq!(
            self.seen.instruction, expected,
            "[{}] dispatch {} instruction",
            self.scenario, self.index
        );
        for other in [p::WORK_PROMPT.as_str(), p::REVIEW_PROMPT.as_str(), p::REBASE_PROMPT.as_str()]
        {
            assert_ne!(
                self.seen.instruction, other,
                "[{}] dispatch {} carries an instruction a merge run never compiles",
                self.scenario, self.index
            );
        }
        self
    }

    /// GXD-FR-MKTZ: neither merge turn carries a supplementary mount.
    pub(crate) fn no_supplementary_mount(self) -> Self {
        assert!(
            !self.seen.semantic_mount,
            "[{}] dispatch {} carries no supplementary mount",
            self.scenario, self.index
        );
        self
    }

    /// GTE-FR-RDPE: what the execution directory held at one path when this turn
    /// started, so a resumed merge worktree is read to hold its earlier edits.
    pub(crate) fn directory_held(self, path: &str, content: &str) -> Self {
        assert_eq!(
            self.seen.tree.get(path).map(String::as_str),
            Some(content),
            "[{}] dispatch {} found {path} in its execution directory",
            self.scenario,
            self.index
        );
        self
    }

    /// GRL-FR-KYYW: the execution directory held nothing at one path when this
    /// turn started.
    pub(crate) fn directory_lacks(self, path: &str) -> Self {
        assert!(
            !self.seen.tree.contains_key(path),
            "[{}] dispatch {} found no {path} in its execution directory",
            self.scenario,
            self.index
        );
        self
    }

    /// GRL-FR-LCSB: a fragment the instruction this turn was handed does not
    /// hold.
    pub(crate) fn instruction_lacks(self, fragment: &str) -> Self {
        assert!(
            !self.seen.instruction.contains(fragment),
            "[{}] dispatch {} was handed an instruction without {fragment:?}",
            self.scenario,
            self.index
        );
        self
    }
}
