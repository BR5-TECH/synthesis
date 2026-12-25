//! The merge of a pull request (`FMR-factory-merge-rule.md` FMR-FR-VQLT,
//! FMR-FR-BFAO). One request to GitHub, which names the head commit that the
//! caller decided on. It enables no auto-merge, forces nothing, and overrides
//! no protection.

use serde_json::{json, Value};

use super::client::GithubWriteFailure;
use super::{run_reported, PullRequestAccess};
use crate::log_fields;
use crate::logging::{LogBuffer, LogSink};

/// The head of the pull request is not the commit that the caller named.
pub const ERR_HEAD_MOVED: &str = "head_moved";
/// GitHub refused the merge. Its reason follows the code after a colon.
pub const ERR_MERGE_REFUSED: &str = "merge_refused";

/// The longest reason of GitHub that is kept, in characters.
const REASON_CHARS: usize = 200;

/// FMR-FR-BFAO: the methods to try, in this order: squash, merge commit,
/// rebase. It is the first one that the repository allows. GitHub leaves the
/// settings out for a token that cannot read them, and then each one is tried
/// until GitHub allows one.
fn methods_of(repository: &Value) -> Vec<&'static str> {
    let all = [
        ("allow_squash_merge", "squash"),
        ("allow_merge_commit", "merge"),
        ("allow_rebase_merge", "rebase"),
    ];
    let flag = |key: &str| repository.get(key).and_then(Value::as_bool);
    match all.iter().find(|(key, _)| flag(key) == Some(true)) {
        Some((_, method)) => vec![method],
        None => all.iter().filter(|(key, _)| flag(key).is_none()).map(|(_, m)| *m).collect(),
    }
}

/// Whether GitHub refused the method alone, for example with
/// `Squash merges are not allowed on this repository.`
fn refuses_method(failure: &GithubWriteFailure) -> bool {
    matches!(failure, GithubWriteFailure::Invalid(reason) if reason.contains("not allowed on this repository"))
}

fn refused(reason: &str) -> String {
    let line = reason.split_whitespace().collect::<Vec<_>>().join(" ");
    let line: String = line.chars().take(REASON_CHARS).collect();
    if line.is_empty() {
        ERR_MERGE_REFUSED.to_string()
    } else {
        format!("{ERR_MERGE_REFUSED}: {line}")
    }
}

fn merge_error(failure: GithubWriteFailure) -> String {
    match failure {
        // GitHub answers 409 where the named head is not the head any more.
        GithubWriteFailure::Conflict => ERR_HEAD_MOVED.to_string(),
        GithubWriteFailure::Invalid(reason) => refused(&reason),
        // FMR-FR-FQVU: a token with no right gets the same answer each time, so
        // it is a refusal that the author sees, and not a request to repeat.
        GithubWriteFailure::Rejected | GithubWriteFailure::NotFound => {
            refused("The GitHub token has no right to merge this pull request.")
        }
        other => super::create::write_error(other),
    }
}

/// Merge the pull request `number` where its head is `head`.
pub(crate) fn merge_pull_request_reported<S>(
    sink: &S,
    buffer: &'static LogBuffer,
    access: &PullRequestAccess<'_>,
    number: u64,
    head: &str,
) -> Result<(), String>
where
    S: LogSink + Clone + Send + 'static,
{
    run_reported(
        sink,
        buffer,
        "merge_pull_request",
        log_fields! { "number" => number },
        access,
        |target, client| {
            let repository = format!("/repos/{}/{}", target.owner, target.repo);
            let settings = client.get_json(&target.secret, &repository).unwrap_or(Value::Null);
            let path = format!("{repository}/pulls/{number}/merge");
            let mut last = Err(refused("The repository allows no merge method."));
            for method in methods_of(&settings) {
                let request = json!({ "sha": head, "merge_method": method });
                match client.put_json(&target.secret, &path, &request) {
                    Ok(answer) if answer.get("merged").and_then(Value::as_bool) == Some(true) => {
                        return Ok(())
                    }
                    Ok(_) => return Err(refused("")),
                    Err(failure) => {
                        let next = refuses_method(&failure);
                        last = Err(merge_error(failure));
                        if !next {
                            break;
                        }
                    }
                }
            }
            last
        },
        |_| log_fields! {},
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // FMR-FR-BFAO: the first allowed method, in the order of the rule.
    #[test]
    fn the_method_is_the_first_one_that_the_repository_allows() {
        for (settings, method) in [
            (json!({ "allow_squash_merge": true, "allow_merge_commit": true }), "squash"),
            (json!({ "allow_squash_merge": false, "allow_merge_commit": true }), "merge"),
            (json!({ "allow_rebase_merge": true }), "rebase"),
            (Value::Null, "squash,merge,rebase"),
        ] {
            assert_eq!(methods_of(&settings).join(","), method, "{settings}");
        }
    }

    // FMR-FR-VQLT, FMR-FR-FQVU: a moved head and a refusal are typed, and the
    // refusal keeps the reason of GitHub.
    #[test]
    fn a_refused_merge_names_its_cause() {
        for (failure, wire) in [
            (GithubWriteFailure::Conflict, "head_moved"),
            (
                GithubWriteFailure::Invalid("Required review is missing".into()),
                "merge_refused: Required review is missing",
            ),
            (GithubWriteFailure::Invalid(String::new()), "merge_refused"),
            (GithubWriteFailure::Unreachable, "github_unreachable"),
            (
                GithubWriteFailure::Rejected,
                "merge_refused: The GitHub token has no right to merge this pull request.",
            ),
        ] {
            assert_eq!(merge_error(failure), wire);
        }
    }
}
