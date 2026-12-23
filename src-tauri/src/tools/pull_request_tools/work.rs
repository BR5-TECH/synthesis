//! The work of each call, over the [`Backend`](super::Backend) seam.

use serde_json::{json, Value};

use super::args::{Call, Comment, Create, Update};
use super::refusal::Refusal;
use super::{status, Actor, Identity, PullRequestDesk};
use crate::git::pull_requests::client::{read_pages, GithubPullRequests, GithubWriteFailure};
use crate::git::pull_requests::protection::encode_branch;

/// What the log record of a call names.
#[derive(Default)]
pub(super) struct Trace {
    pub repository: String,
    pub acting_as: &'static str,
    pub number: Option<u64>,
}

/// The repository, the credential, and the client of one call.
struct Session<'a> {
    desk: &'a PullRequestDesk,
    owner: String,
    /// `/repos/<owner>/<repo>`.
    path: String,
    identity: Identity,
    client: Box<dyn GithubPullRequests>,
}

pub(super) fn perform(
    desk: &PullRequestDesk,
    call: Call,
    trace: &mut Trace,
) -> Result<Value, Refusal> {
    let session = Session::open(desk, trace)?;
    match call {
        Call::Create(create) => session.create(create, trace),
        Call::Get(read) => {
            let number = session.number(read.number, trace)?;
            session.status(number).map(Value::Object)
        }
        Call::Comments(read) => {
            let number = session.number(read.number, trace)?;
            session.comments(number)
        }
        Call::Update(update) => session.update(update, trace),
        Call::Comment(comment) => session.comment(comment, trace),
    }
}

fn no_such_pull_request() -> Refusal {
    Refusal::new(
        "pull_request_not_found",
        "GitHub shows no pull request with that number in this repository.",
    )
}

impl<'a> Session<'a> {
    /// PRT-FR-ZBFK: the repository first, then who acts.
    fn open(desk: &'a PullRequestDesk, trace: &mut Trace) -> Result<Self, Refusal> {
        let of_code = |code: String| Refusal::of_code(&code);
        let repository = desk.backend.repository(&desk.binding).map_err(of_code)?;
        trace.repository = format!("{}/{}", repository.owner, repository.repo);
        let identity = desk.backend.identity(&desk.binding, &repository).map_err(of_code)?;
        trace.acting_as = match identity.actor {
            Actor::App(_) => "app",
            Actor::Author(_) => "author",
        };
        Ok(Session {
            desk,
            path: format!("/repos/{}/{}", repository.owner, repository.repo),
            client: desk.backend.client(&repository),
            owner: repository.owner,
            identity,
        })
    }

    fn own_branch(&self) -> &str {
        &self.desk.binding.own_branch
    }

    fn get(&self, path: &str, missing: Refusal) -> Result<Value, Refusal> {
        self.client
            .get_json(self.identity.secret.expose(), path)
            .map_err(|failure| Refusal::of_read(failure, &self.identity.actor, missing))
    }

    fn read_failed(&self, failure: crate::git::pull_requests::client::GithubFailure) -> Refusal {
        Refusal::of_read(failure, &self.identity.actor, no_such_pull_request())
    }

    fn write_failed(&self, failure: GithubWriteFailure) -> Refusal {
        Refusal::of_write(failure, &self.identity.actor)
    }

    fn pull(&self, number: u64) -> Result<Value, Refusal> {
        self.get(&format!("{}/pulls/{number}", self.path), no_such_pull_request())
    }

    /// The newest open pull request of the own branch, into `base` where it is
    /// given.
    fn open_of_own_branch(&self, base: Option<&str>) -> Result<Option<Value>, Refusal> {
        let mut path = format!(
            "{}/pulls?state=open&sort=created&direction=desc&head={}:{}",
            self.path,
            self.owner,
            encode_branch(self.own_branch())
        );
        if let Some(base) = base {
            path.push_str(&format!("&base={}", encode_branch(base)));
        }
        let pages = read_pages(self.client.as_ref(), self.identity.secret.expose(), &path)
            .map_err(|failure| self.read_failed(failure))?;
        Ok(pages.items.into_iter().find(|pull| status::is_of_branch(pull, self.own_branch())))
    }

    /// PRT-FR-ABBX: the given number, or the open pull request of the branch.
    fn number(&self, given: Option<u64>, trace: &mut Trace) -> Result<u64, Refusal> {
        let number = match given {
            Some(number) => number,
            None => self
                .open_of_own_branch(None)?
                .and_then(|pull| pull.get("number").and_then(Value::as_u64))
                .ok_or_else(|| {
                    Refusal::new(
                        "no_open_pull_request",
                        format!(
                            "The branch {} has no open pull request. Give a number to use another one.",
                            self.own_branch()
                        ),
                    )
                })?,
        };
        trace.number = Some(number);
        Ok(number)
    }

    /// PRT-FR-JOPI: the pull request, where this launch can write to it.
    fn writable(&self, number: u64) -> Result<Value, Refusal> {
        let pull = self.pull(number)?;
        if !status::is_of_branch(&pull, self.own_branch()) {
            return Err(Refusal::new(
                "not_own_pull_request",
                format!(
                    "Pull request {number} is not the one of your branch {}, so you cannot change it.",
                    self.own_branch()
                ),
            ));
        }
        Ok(pull)
    }

    fn status(&self, number: u64) -> Result<serde_json::Map<String, Value>, Refusal> {
        let pull = self.pull(number)?;
        let secret = self.identity.secret.expose();
        let sha = status::nested(&pull, &["head", "sha"]);
        let checks = status::checks(self.client.as_ref(), secret, &self.path, sha)
            .map_err(|failure| self.read_failed(failure))?;
        let reviews = read_pages(
            self.client.as_ref(),
            secret,
            &format!("{}/pulls/{number}/reviews", self.path),
        )
        .map_err(|failure| self.read_failed(failure))?;
        let mut fields = status::header(&pull, &self.identity.actor);
        // PRT-FR-JWFL: a title is free text that other people can write.
        if self.desk.binding.access == super::Access::State {
            fields.remove("title");
        }
        fields.insert("checks".into(), checks);
        fields.insert("reviews".into(), status::decisions(&reviews.items));
        Ok(fields)
    }

    fn comments(&self, number: u64) -> Result<Value, Refusal> {
        let (items, truncated) = status::comments(
            self.client.as_ref(),
            self.identity.secret.expose(),
            &self.path,
            number,
        )
        .map_err(|failure| self.read_failed(failure))?;
        Ok(json!({
            "acting_as": status::acting_as(&self.identity.actor),
            "number": number,
            "truncated": truncated,
            "items": items,
        }))
    }

    fn base_of(&self, given: Option<String>) -> Result<String, Refusal> {
        if let Some(base) = given.or_else(|| self.desk.binding.default_base.clone()) {
            return Ok(base.trim().to_string());
        }
        let repository = self.get(&self.path, Refusal::of_code("github_unreachable"))?;
        match status::text(&repository, "default_branch") {
            "" => Err(Refusal::of_code("github_unreachable")),
            branch => Ok(branch.to_string()),
        }
    }

    /// PRT-FR-HUQI to PRT-FR-PKFY.
    fn create(&self, create: Create, trace: &mut Trace) -> Result<Value, Refusal> {
        let base = self.base_of(create.base)?;
        let own = self.own_branch();
        let facts = if base == own {
            None
        } else {
            let facts = self.desk.backend.branch_facts(&self.desk.binding, &base);
            Some(facts.map_err(|code| {
                Refusal::new(&code, format!("The branch {own} could not be read."))
            })?)
        };
        if facts.is_some_and(|facts| facts.is_default) {
            return Err(Refusal::new(
                "own_branch_is_default",
                format!("Your branch {own} is the default branch of the repository, so it is not pushed and not proposed. Work on a branch of its own first."),
            ));
        }
        let Some(facts) = facts.filter(|facts| facts.ahead_of_base) else {
            return Err(Refusal::new(
                "nothing_to_propose",
                format!(
                    "The branch {own} has no commit that {base} does not have, so there is nothing to propose. Work that is not committed is not part of a pull request."
                ),
            ));
        };
        let existing = self.open_of_own_branch(Some(&base))?;
        if facts.unpushed {
            self.desk.backend.push(&self.desk.binding).map_err(|error| {
                let code = error.split(':').next().unwrap_or(&error).trim().to_string();
                Refusal::new(
                    &format!("push_failed:{code}"),
                    format!(
                        "The branch {own} could not be pushed ({code}), so no pull request was created."
                    ),
                )
            })?;
        }
        let number_of = |pull: &Value| pull.get("number").and_then(Value::as_u64);
        let (number, created) = match existing.as_ref().and_then(number_of) {
            Some(number) => (number, false),
            None => {
                let body = json!({
                    "title": create.title.trim(),
                    "body": create.body,
                    "head": own,
                    "base": base,
                    "draft": create.draft.unwrap_or(false),
                });
                let answer = self
                    .client
                    .post_json(
                        self.identity.secret.expose(),
                        &format!("{}/pulls", self.path),
                        &body,
                    )
                    .map_err(|failure| self.write_failed(failure))?;
                let number = number_of(&answer)
                    .ok_or_else(|| self.write_failed(GithubWriteFailure::Unreachable))?;
                (number, true)
            }
        };
        trace.number = Some(number);
        let mut fields = self.status(number).map_err(|refusal| match created {
            false => refusal,
            // The pull request exists, and the agent must not make it again.
            true => Refusal::new(
                &refusal.code,
                format!("Pull request {number} was created, but its state could not be read. Read it with get_pull_request."),
            ),
        })?;
        fields.insert("created".into(), Value::from(created));
        Ok(Value::Object(fields))
    }

    /// PRT-FR-IUOR, PRT-FR-YUIE.
    fn update(&self, update: Update, trace: &mut Trace) -> Result<Value, Refusal> {
        let number = self.number(update.number, trace)?;
        let pull = self.writable(number)?;
        let state = status::state_of(&pull);
        if state != "open" {
            return Err(Refusal::new(
                "pull_request_not_open",
                format!("Pull request {number} is {state}, so it cannot be changed."),
            ));
        }
        let mut change = serde_json::Map::new();
        if let Some(title) = update.title {
            change.insert("title".into(), Value::from(title.trim()));
        }
        if let Some(body) = update.body {
            change.insert("body".into(), Value::from(body));
        }
        let secret = self.identity.secret.expose();
        let changed = !change.is_empty();
        if changed {
            self.client
                .patch_json(
                    secret,
                    &format!("{}/pulls/{number}", self.path),
                    &Value::Object(change),
                )
                .map_err(|failure| self.write_failed(failure))?;
        }
        let draft = pull.get("draft").and_then(Value::as_bool).unwrap_or(false);
        if update.ready.is_some() && draft {
            // The REST API cannot end a draft.
            self.client
                .graphql(
                    secret,
                    "mutation($id: ID!) { markPullRequestReadyForReview(input: { pullRequestId: $id }) { pullRequest { isDraft } } }",
                    &json!({ "id": status::text(&pull, "node_id") }),
                )
                .map_err(|failure| self.ready_failed(failure, number, changed))?;
        }
        self.status(number).map(Value::Object)
    }

    /// PRT-FR-IUOR: the refusal of `ready`. GitHub needs more from an App for it
    /// than for the other changes, and says so only in general words.
    fn ready_failed(&self, failure: GithubWriteFailure, number: u64, changed: bool) -> Refusal {
        // The words of GitHub for a permission that an App lacks. Any other
        // reason reaches the agent as it is.
        let lacks = matches!(&failure, GithubWriteFailure::Invalid(reason) if reason.contains("not accessible by integration"));
        let mut refusal = self.write_failed(failure);
        if let (Actor::App(slug), true) = (&self.identity.actor, lacks) {
            refusal.code = "app_cannot_mark_ready".to_string();
            refusal.text = format!("GitHub does not let the GitHub App {slug} mark pull request {number} as ready. The author can do it on GitHub, or give the App write access to Contents. Do not try again.");
        }
        if changed {
            refusal.text.push_str(" The title and the description that you gave were changed.");
        }
        refusal
    }

    /// PRT-FR-DSMJ.
    fn comment(&self, comment: Comment, trace: &mut Trace) -> Result<Value, Refusal> {
        let number = self.number(comment.number, trace)?;
        self.writable(number)?;
        let path = match comment.reply_to {
            Some(id) => format!("{}/pulls/{number}/comments/{id}/replies", self.path),
            None => format!("{}/issues/{number}/comments", self.path),
        };
        let answer = self
            .client
            .post_json(self.identity.secret.expose(), &path, &json!({ "body": comment.body }))
            .map_err(|failure| match (failure, comment.reply_to) {
                (GithubWriteFailure::NotFound, Some(id)) => Refusal::new(
                    "review_comment_not_found",
                    format!("Pull request {number} has no review comment {id} that can be answered. Only an item of the kind review_comment takes a reply."),
                ),
                (failure, _) => self.write_failed(failure),
            })?;
        Ok(json!({
            "acting_as": status::acting_as(&self.identity.actor),
            "number": number,
            "id": answer.get("id"),
            "url": status::text(&answer, "html_url"),
        }))
    }
}
