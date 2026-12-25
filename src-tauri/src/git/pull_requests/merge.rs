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

/// FMR-FR-BFAO: the first method that the repository allows: squash, merge
/// commit, rebase. GitHub leaves the settings out for a token that cannot read
/// them, and then a refusal of the squash names the reason.
fn method_of(repository: &Value) -> &'static str {
    let allowed = |key: &str| repository.get(key).and_then(Value::as_bool).unwrap_or(false);
    [("allow_squash_merge", "squash"), ("allow_merge_commit", "merge")]
        .into_iter()
        .chain([("allow_rebase_merge", "rebase")])
        .find_map(|(key, method)| allowed(key).then_some(method))
        .unwrap_or("squash")
}

fn merge_error(failure: GithubWriteFailure) -> String {
    match failure {
        // GitHub answers 409 where the named head is not the head any more.
        GithubWriteFailure::Conflict => ERR_HEAD_MOVED.to_string(),
        GithubWriteFailure::Invalid(reason) if !reason.trim().is_empty() => {
            format!("{ERR_MERGE_REFUSED}: {}", reason.trim())
        }
        GithubWriteFailure::Invalid(_) => ERR_MERGE_REFUSED.to_string(),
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
            let request = json!({ "sha": head, "merge_method": method_of(&settings) });
            let path = format!("{repository}/pulls/{number}/merge");
            let answer = client.put_json(&target.secret, &path, &request).map_err(merge_error)?;
            match answer.get("merged").and_then(Value::as_bool) {
                Some(true) => Ok(()),
                _ => Err(ERR_MERGE_REFUSED.to_string()),
            }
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
            (Value::Null, "squash"),
        ] {
            assert_eq!(method_of(&settings), method, "{settings}");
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
        ] {
            assert_eq!(merge_error(failure), wire);
        }
    }
}
