//! The thread of one remote task: wait for the approval, send one time, and
//! read the remote task until it settles (RDG-FR-YPCE, RDG-FR-QHMS).

use std::collections::BTreeMap;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use serde_json::{json, Value};

use super::client::{CallError, Client, Endpoint};
use super::files::{self, Outbound, MAX_RETURNED_BYTES, MAX_RETURNED_FILES};
use super::jobs::{Host, Shared, Stop, TaskRef};
use super::view::{self, FileContent, View};
use crate::delegation::record::{self, DelegatedTask, DelegatedTaskState};
use crate::delegation::remote::{NotKept, Protocol, RemoteCause, RemoteFile, RemoteTask};
use crate::notes::now_rfc3339;
use crate::remote_agents::fetch::{self, FetchError};
use crate::remote_agents::operations::NoToken;

/// How long a cancel waits for the id of a task that is just sent.
const ID_GRACE: Duration = Duration::from_secs(10);
const FILE_LIMIT: Duration = Duration::from_secs(300);

fn runtime() -> Option<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_current_thread().enable_all().build().ok()
}

pub(super) fn run(shared: &Shared, generation: u64, at: &TaskRef) {
    let Some(host) = shared.host() else { return };
    let Some(runtime) = runtime() else {
        host.failed(&at.delegation_id, &at.task_id, RemoteCause::StoreFailed);
        return;
    };
    runtime.block_on(async {
        let mut worker =
            Worker { shared, generation, at, host, remote_id: None, last: None, expires: true };
        match worker.follow().await {
            Ok(()) | Err(Stop::Closed) => {}
            Err(Stop::Cancel) => worker.tell_cancel().await,
            Err(Stop::Expired) => {
                worker.tell_cancel().await;
                let _ = worker.fail(RemoteCause::Expired, None);
            }
        }
    });
}

/// RDG-FR-DIBN: send `CancelTask` for a task that no worker follows.
pub(super) fn cancel_remote(host: &Arc<dyn Host>, task: DelegatedTask) {
    let Some(remote) = task.remote else { return };
    let host = host.clone();
    crate::project_scope::context::thread_spawn(move || {
        let Some(protocol) = &remote.protocol else { return };
        let Some(id) = &protocol.remote_task_id else { return };
        let Ok(client) = client_of(&host, &remote, protocol) else { return };
        if let Some(runtime) = runtime() {
            // The task is cancelled here also when the agent does not answer.
            let _ = runtime.block_on(client.cancel_task(id));
        }
    });
}

/// A client for the interface of a task, or why it can get no token now.
fn client_of(
    host: &Arc<dyn Host>,
    remote: &RemoteTask,
    protocol: &Protocol,
) -> Result<Client, NoToken> {
    let token = host.token(&remote.address_id, &protocol.interface_url)?;
    Ok(Client::new(Endpoint {
        url: protocol.interface_url.clone(),
        binding: protocol.binding,
        tenant: protocol.tenant.clone(),
        token,
    }))
}

/// The `Message` of A2A 1.0 (RDG-FR-HVSE, RDG-FR-SZHG).
fn message_of(protocol: &Protocol, brief: &str, files: &[Outbound]) -> Value {
    let mut parts = vec![json!({ "text": brief })];
    parts.extend(files.iter().map(Outbound::part));
    let mut message = json!({
        "messageId": uuid::Uuid::new_v4().to_string(),
        "role": "ROLE_USER",
        "parts": parts,
    });
    if let Some(task_id) = &protocol.remote_task_id {
        message["taskId"] = json!(task_id);
    }
    if let Some(context_id) = &protocol.context_id {
        message["contextId"] = json!(context_id);
    }
    if let Some(skill) = &protocol.skill_id {
        message["metadata"] = json!({ "synthesis.skill_id": skill });
    }
    message
}

/// RDG-FR-SLGP: whether the 7 days after the send of the last message are
/// over. A message that is not sent yet has no age.
fn is_expired(remote: &RemoteTask, expiry: Duration) -> bool {
    remote
        .messages
        .last()
        .and_then(|message| message.sent_at.as_deref())
        .and_then(|at| chrono::DateTime::parse_from_rfc3339(at).ok())
        .and_then(|at| {
            chrono::Utc::now().signed_duration_since(at.with_timezone(&chrono::Utc)).to_std().ok()
        })
        .is_some_and(|age| age >= expiry)
}

/// RDG-FR-QHMS: a send that can have arrived, so a task with a known id is read.
fn can_have_arrived(error: CallError) -> bool {
    matches!(error, CallError::Lost | CallError::TimedOut | CallError::Temporary)
}

fn no_token_cause(why: NoToken) -> RemoteCause {
    match why {
        NoToken::Untrusted => RemoteCause::NotOffered,
        NoToken::Unreadable => RemoteCause::AccessUnavailable,
    }
}

fn send_cause(error: CallError) -> RemoteCause {
    match error {
        CallError::Lost => RemoteCause::ConnectionLost,
        CallError::Unreachable => RemoteCause::Unreachable,
        CallError::TimedOut => RemoteCause::TimedOut,
        CallError::UnknownTask | CallError::Temporary => RemoteCause::RemoteFailed,
        CallError::Refused(cause) => cause,
    }
}

struct Worker<'a> {
    shared: &'a Shared,
    generation: u64,
    at: &'a TaskRef,
    host: Arc<dyn Host>,
    /// The id of the remote task, once one is known.
    remote_id: Option<String>,
    /// The last parts of the task that were read, for a cancel.
    last: Option<(RemoteTask, Protocol)>,
    /// Whether the 7 days of RDG-FR-SLGP can stop the work now. Not before the
    /// first read of a task, and not while a settled answer is stored.
    expires: bool,
}

impl Worker<'_> {
    fn parts(&mut self) -> Result<(RemoteTask, Protocol, String), Stop> {
        let (task, discussion) = self.shared.snapshot(self.generation, self.at)?;
        let remote = task.remote.ok_or(Stop::Closed)?;
        let protocol = remote.protocol.clone().ok_or(Stop::Closed)?;
        self.last = Some((remote.clone(), protocol.clone()));
        Ok((remote, protocol, discussion))
    }

    /// Why the worker must stop now, when it must.
    fn check(&self) -> Result<(), Stop> {
        self.shared.check(self.generation, self.at)?;
        let last = self.last.as_ref();
        if self.expires && last.is_some_and(|(r, _)| is_expired(r, self.shared.timing.expiry)) {
            Err(Stop::Expired)
        } else {
            Ok(())
        }
    }

    /// Run `work`, and stop it when the task must stop.
    async fn guarded<T>(&self, work: impl Future<Output = T>) -> Result<T, Stop> {
        tokio::pin!(work);
        loop {
            tokio::select! {
                out = &mut work => return Ok(out),
                () = tokio::time::sleep(self.shared.timing.tick) => {
                    if let Err(stop) = self.check() {
                        // Wait for the id, so the remote agent can be told.
                        if stop == Stop::Cancel && self.remote_id.is_none() {
                            if let Ok(out) = tokio::time::timeout(ID_GRACE, &mut work).await {
                                return Ok(out);
                            }
                        }
                        return Err(stop);
                    }
                }
            }
        }
    }

    async fn pause(&self, length: Duration) -> Result<(), Stop> {
        let end = tokio::time::Instant::now() + length;
        loop {
            self.check()?;
            let now = tokio::time::Instant::now();
            if now >= end {
                return Ok(());
            }
            tokio::time::sleep(self.shared.timing.tick.min(end - now)).await;
        }
    }

    async fn tell_cancel(&self) {
        let (Some(id), Some((remote, protocol))) = (&self.remote_id, &self.last) else { return };
        if let Ok(client) = client_of(&self.host, remote, protocol) {
            let _ = client.cancel_task(id).await;
        }
    }

    fn fail(&self, cause: RemoteCause, detail: Option<String>) -> Result<(), Stop> {
        self.host.failed(&self.at.delegation_id, &self.at.task_id, cause);
        self.shared.update(self.generation, self.at, |task| {
            task.state = DelegatedTaskState::Failed;
            if let Some(remote) = task.remote.as_mut() {
                remote.cause = Some(cause);
                remote.detail = detail;
            }
        })?;
        Ok(())
    }

    async fn follow(&mut self) -> Result<(), Stop> {
        let (remote, protocol, _) = self.parts()?;
        self.remote_id = protocol.remote_task_id.clone();
        if remote.messages.last().is_some_and(|m| m.sent_at.is_none()) {
            self.send().await
        } else {
            self.poll(View::of(protocol.remote_task_id, protocol.context_id)).await
        }
    }

    async fn send(&mut self) -> Result<(), Stop> {
        // RDG-FR-OWRF: nothing is sent until the author approves.
        let (remote, protocol) = loop {
            let (task, _) = self.shared.snapshot(self.generation, self.at)?;
            if task.state != DelegatedTaskState::AwaitingApproval {
                let (remote, protocol, _) = self.parts()?;
                break (remote, protocol);
            }
            tokio::time::sleep(self.shared.timing.tick).await;
        };
        let brief = remote.messages.last().map(|m| m.brief.clone()).unwrap_or_default();
        // RDG-FR-LNPJ, RDG-FR-OSTJ.
        let access = self
            .host
            .may_send(&remote.address_id, &remote.agent_key, &protocol.interface_url)
            .and_then(|()| client_of(&self.host, &remote, &protocol));
        let client = match access {
            Ok(client) => client,
            Err(why) => return self.fail(no_token_cause(why), None),
        };
        let body = message_of(&protocol, &brief, &self.shared.take_files(self.at));
        // RDG-FR-QHMS: the send is on record before it starts.
        let now = now_rfc3339();
        let stored = self.shared.update(self.generation, self.at, |task| {
            task.state = DelegatedTaskState::Working;
            task.started_at.get_or_insert_with(|| now.clone());
            if let Some(remote) = task.remote.as_mut() {
                // Until now a restart could still need the question.
                remote.question = None;
                if let Some(message) = remote.messages.last_mut() {
                    message.sent_at = Some(now.clone());
                }
            }
        })?;
        if !stored {
            return self.fail(RemoteCause::StoreFailed, None);
        }
        self.parts()?;
        let mut view = View::of(protocol.remote_task_id.clone(), protocol.context_id.clone());
        if protocol.streaming {
            let mut stream = match self.guarded(client.send_streaming(body)).await? {
                Ok(stream) => stream,
                Err(error) => return self.send_failed(view, error).await,
            };
            let error = loop {
                match self.guarded(stream.next()).await? {
                    Ok(Some(event)) => {
                        view.apply(&event);
                        self.identify(&view)?;
                        if view.is_settled() {
                            return self.finalize(view).await;
                        }
                    }
                    Ok(None) => break None,
                    Err(error) => break Some(error),
                }
            };
            if view.task_id.is_none() {
                return self.fail(send_cause(error.unwrap_or(CallError::Lost)), None);
            }
        } else {
            match self.guarded(client.send(body)).await? {
                Ok(response) => view.apply(&response),
                Err(error) => return self.send_failed(view, error).await,
            }
            self.identify(&view)?;
            if view.is_settled() {
                return self.finalize(view).await;
            }
            if view.task_id.is_none() {
                return self.fail(RemoteCause::ProtocolError, None);
            }
        }
        self.poll(view).await
    }

    /// The message is never sent again. An answer names a task, which is read
    /// where the message can have arrived (RDG-FR-QHMS).
    async fn send_failed(&mut self, view: View, error: CallError) -> Result<(), Stop> {
        if view.task_id.is_some() && can_have_arrived(error) {
            return self.poll(view).await;
        }
        self.fail(send_cause(error), None)
    }

    /// Keep the ids of the remote task, which a restart reads.
    fn identify(&mut self, view: &View) -> Result<(), Stop> {
        if view.task_id.is_none() {
            return Ok(());
        }
        self.remote_id = view.task_id.clone();
        let known = self.last.as_ref().map(|(_, p)| (&p.remote_task_id, &p.context_id));
        if known == Some((&view.task_id, &view.context_id)) {
            return Ok(());
        }
        self.shared.update(self.generation, self.at, |task| {
            if let Some(protocol) = task.remote.as_mut().and_then(|r| r.protocol.as_mut()) {
                protocol.remote_task_id = view.task_id.clone();
                protocol.context_id = view.context_id.clone();
            }
        })?;
        self.parts()?;
        Ok(())
    }

    async fn poll(&mut self, mut view: View) -> Result<(), Stop> {
        let Some(id) = view.task_id.clone() else {
            return self.fail(RemoteCause::ConnectionLost, None);
        };
        let mut interval = self.shared.timing.first_poll;
        // RDG-FR-SLGP: the task is read one time before the limit applies.
        self.expires = false;
        loop {
            self.pause(interval).await?;
            let (remote, protocol, _) = self.parts()?;
            match client_of(&self.host, &remote, &protocol) {
                Ok(client) => {
                    match self.guarded(client.get_task(&id)).await? {
                        Ok(task) => {
                            view.apply(&task);
                            self.identify(&view)?;
                            if view.is_settled() {
                                return self.finalize(view).await;
                            }
                        }
                        // RDG-FR-SLGP limits how long the reads go on.
                        Err(
                            CallError::Lost
                            | CallError::Unreachable
                            | CallError::TimedOut
                            | CallError::Temporary,
                        ) => {}
                        Err(error) => return self.fail(send_cause(error), None),
                    }
                    // A request went out, so the limit applies from here.
                    self.expires = true;
                }
                Err(NoToken::Untrusted) => return self.fail(RemoteCause::NotOffered, None),
                // RDG-FR-OSTJ: the job runs on, so it is read later.
                Err(NoToken::Unreadable) => {}
            }
            interval = (interval * 2).min(self.shared.timing.max_poll);
        }
    }

    async fn finalize(&mut self, view: View) -> Result<(), Stop> {
        let state = view.state.clone().unwrap_or_default();
        // An answer that came is stored, also when it came late.
        self.expires = false;
        if view.is_direct() || state == view::COMPLETED {
            let Returned { kept, urls, not_kept, stored } = self.keep_files(&view).await?;
            if not_kept.total() > 0 {
                let count = not_kept.total();
                self.host.files_not_kept(&self.at.delegation_id, &self.at.task_id, count);
            }
            let result = view.result_text();
            if !stored {
                self.host.failed(
                    &self.at.delegation_id,
                    &self.at.task_id,
                    RemoteCause::StoreFailed,
                );
            }
            self.shared.update(self.generation, self.at, |task| {
                task.state =
                    if stored { DelegatedTaskState::Done } else { DelegatedTaskState::Failed };
                task.result = result;
                if let Some(remote) = task.remote.as_mut() {
                    remote.cause = (!stored).then_some(RemoteCause::StoreFailed);
                    remote.files.extend(kept);
                    remote.not_kept = not_kept;
                    if let Some(protocol) = remote.protocol.as_mut() {
                        protocol.file_urls.extend(urls);
                    }
                }
            })?;
            return Ok(());
        }
        match state.as_str() {
            view::INPUT_REQUIRED => {
                let question = view.question();
                self.shared.update(self.generation, self.at, |task| {
                    task.state = DelegatedTaskState::InputRequired;
                    if let Some(remote) = task.remote.as_mut() {
                        remote.question = Some(question);
                    }
                })?;
                Ok(())
            }
            view::CANCELED => {
                self.shared.update(self.generation, self.at, |task| {
                    task.state = DelegatedTaskState::Cancelled;
                })?;
                Ok(())
            }
            view::AUTH_REQUIRED => self.fail(RemoteCause::AuthRequired, view.failure_detail()),
            _ => self.fail(RemoteCause::RemoteFailed, view.failure_detail()),
        }
    }

    /// RDG-FR-PIKV: keep the returned files, and count those that are not kept
    /// (RDG-FR-ODDD).
    async fn keep_files(&mut self, view: &View) -> Result<Returned, Stop> {
        let (remote, _, discussion) = self.parts()?;
        let mut out = Returned {
            kept: Vec::new(),
            urls: BTreeMap::new(),
            not_kept: NotKept::default(),
            stored: true,
        };
        let held = remote.files.len();
        for part in view.file_parts() {
            if held + out.kept.len() >= MAX_RETURNED_FILES {
                out.not_kept.over_limit += 1;
                continue;
            }
            let id = format!("f{}", held + out.kept.len() + 1);
            let mut file = RemoteFile {
                id: id.clone(),
                name: part.name,
                media_type: part.media_type,
                size: None,
                host: None,
            };
            let bytes = match part.content {
                FileContent::Raw(text) => {
                    match base64::engine::general_purpose::STANDARD.decode(text.trim()) {
                        Ok(bytes) if bytes.len() as u64 <= MAX_RETURNED_BYTES => Some(bytes),
                        Ok(_) => {
                            out.not_kept.too_large += 1;
                            continue;
                        }
                        Err(_) => {
                            out.not_kept.unreadable += 1;
                            continue;
                        }
                    }
                }
                FileContent::Url(url) => {
                    let Some(host) =
                        url::Url::parse(&url).ok().and_then(|u| u.host_str().map(str::to_string))
                    else {
                        out.not_kept.unreadable += 1;
                        continue;
                    };
                    // RDG-FR-UVCM: only a trusted origin is fetched now.
                    let fetched = match self.host.token(&remote.address_id, &url) {
                        Ok(token) => {
                            let get = fetch::get_async(
                                &url,
                                token.as_deref(),
                                FILE_LIMIT,
                                MAX_RETURNED_BYTES as usize,
                            );
                            match self.guarded(get).await? {
                                Ok(bytes) => Some(bytes),
                                Err(FetchError::TooLarge) => {
                                    out.not_kept.too_large += 1;
                                    continue;
                                }
                                Err(_) => None,
                            }
                        }
                        Err(_) => None,
                    };
                    if fetched.is_none() {
                        file.host = Some(host);
                        out.urls.insert(id.clone(), url);
                    }
                    fetched
                }
            };
            if let Some(bytes) = bytes {
                let path = files::kept_path(&discussion, &self.at.task_id, &id);
                // RDG-FR-JEYM: nothing is written for a removed discussion.
                let written = self
                    .shared
                    .store()
                    .map(|store| record::write_file(&store, &discussion, path, &bytes));
                match written {
                    Some(Ok(())) => file.size = Some(bytes.len() as u64),
                    Some(Err(error)) if error == record::ERR_DISCUSSION_REMOVED => {
                        return Err(Stop::Cancel);
                    }
                    _ => {
                        out.stored = false;
                        continue;
                    }
                }
            }
            out.kept.push(file);
        }
        Ok(out)
    }
}

/// What the files of one answer give.
struct Returned {
    kept: Vec<RemoteFile>,
    /// The URLs of the files that are not fetched.
    urls: BTreeMap<String, String>,
    not_kept: NotKept,
    /// Whether each write worked.
    stored: bool,
}
