//! In-process reads of the milestones of the polling repository for the plan
//! tools (`GDP-github-delivery-plan.md` GDP-FR-RPLM). A milestone read is wider
//! than the plan milestones of GDP-FR-MYLM: it holds every milestone of the
//! repository, open and closed, because a reopen needs the closed ones. The
//! counts of plan issues come from the read cache. None of these functions
//! changes GitHub, and no log record of this module carries a title or a
//! description (GDP-FR-QHQR).

use std::collections::HashSet;
use std::time::Instant;

use serde::Serialize;
use tauri::{AppHandle, Runtime};

use crate::delivery::source;
use crate::delivery::DeliveryError;
use crate::logging::LogLevel;

use super::adapter::{TrackerIssue, TrackerMilestone};
use super::cache::TrackerRead;
use super::plan_reads::{plan_issues, plan_of};
use super::*;

/// One milestone with the count of the plan issues in it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanMilestoneRow {
    pub number: u64,
    pub url: String,
    pub title: String,
    /// The whole description. The caller cuts it where it needs to.
    pub description: String,
    /// `YYYY-MM-DD`, or `None`.
    pub due: Option<String>,
    /// `open` or `closed`.
    pub state: String,
    pub updated_at: String,
    /// The count of open plan issues in the milestone, from the read cache.
    pub open_issues: u64,
    /// The count of closed plan issues in the milestone, from the read cache.
    pub closed_issues: u64,
}

/// The answer of [`read_plan_milestones`].
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanMilestoneRead {
    pub milestones: Vec<PlanMilestoneRow>,
    /// True where the GitHub read failed and the answer holds the plan
    /// milestones of the read cache.
    pub stale: bool,
    pub error: Option<DeliveryError>,
    /// The instant of the GitHub read, or the `read_at` of the cache where
    /// `stale`.
    pub read_at: String,
}

/// The count of open and of closed plan issues in each milestone, by number.
fn counts_of(
    read: &TrackerRead,
    plan: &[(&TrackerIssue, Option<&str>)],
) -> std::collections::HashMap<u64, (u64, u64)> {
    let mut counts = std::collections::HashMap::new();
    for (issue, _) in plan {
        let Some(number) = issue.milestone.filter(|m| read.milestone(*m).is_some()) else {
            continue;
        };
        let entry = counts.entry(number).or_insert((0, 0));
        if issue.state == "open" {
            entry.0 += 1;
        } else {
            entry.1 += 1;
        }
    }
    counts
}

fn row_of(
    milestone: &TrackerMilestone,
    counts: &std::collections::HashMap<u64, (u64, u64)>,
) -> PlanMilestoneRow {
    let (open_issues, closed_issues) = counts.get(&milestone.number).copied().unwrap_or((0, 0));
    PlanMilestoneRow {
        number: milestone.number,
        url: milestone.url.clone(),
        title: milestone.title.clone(),
        description: milestone.description.clone(),
        due: milestone.due.clone(),
        state: milestone.state.clone(),
        updated_at: milestone.updated_at.clone(),
        open_issues,
        closed_issues,
    }
}

/// GDP-FR-MYLM: the plan milestones of a read cache: every open milestone, and
/// each closed milestone that a plan issue names. Pure.
pub fn plan_milestones_of<'a>(
    read: &'a TrackerRead,
    plan: &[(&TrackerIssue, Option<&str>)],
) -> Vec<&'a TrackerMilestone> {
    let named: HashSet<u64> = plan.iter().filter_map(|(i, _)| i.milestone).collect();
    read.milestones.iter().filter(|m| m.state == "open" || named.contains(&m.number)).collect()
}

/// GDP-FR-RPLM: every milestone of the repository, read from GitHub now, with
/// the counts of plan issues. Where the read fails, the plan milestones of the
/// read cache, marked `stale`. The read puts what it read into the read cache.
pub async fn read_plan_milestones<R: Runtime>(
    app: AppHandle<R>,
) -> Result<PlanMilestoneRead, DeliveryError> {
    source::off_thread(move || read_plan_milestones_blocking(&app)).await
}

fn read_plan_milestones_blocking<R: Runtime>(
    app: &AppHandle<R>,
) -> Result<PlanMilestoneRead, DeliveryError> {
    let started = Instant::now();
    let (target, read, built) = plan_of(app)?;
    let plan = plan_issues(&read, &built);
    let counts = counts_of(&read, &plan);
    let fetched = connect(app)
        .and_then(|adapter| adapter.read_milestones().map_err(|code| github_error(&code)));
    let ms = started.elapsed().as_millis() as u64;
    match fetched {
        Ok(list) => {
            let milestones: Vec<PlanMilestoneRow> =
                list.iter().map(|m| row_of(m, &counts)).collect();
            let counts_read = crate::log_fields! { "count" => milestones.len(), "ms" => ms };
            log(app, LogLevel::Debug, "plan milestones read", counts_read);
            store_fresh_milestones(app, &target, &list);
            Ok(PlanMilestoneRead {
                milestones,
                stale: false,
                error: None,
                read_at: crate::notes::now_rfc3339(),
            })
        }
        Err(error) => {
            log(
                app,
                LogLevel::Warn,
                "plan milestones read fell back to the cache",
                crate::log_fields! { "code" => &error.code, "ms" => ms },
            );
            let milestones =
                plan_milestones_of(&read, &plan).into_iter().map(|m| row_of(m, &counts)).collect();
            Ok(PlanMilestoneRead {
                milestones,
                stale: true,
                error: Some(error),
                read_at: read.read_at.clone(),
            })
        }
    }
}

/// GDP-FR-RPLM, GDP-FR-PBSD: put the milestones that a read found into the
/// read cache, and announce the change. A failure here leaves the cache as it
/// was and never refuses the read: it is logged. The write takes the turn of
/// the edit queue (GDP-FR-IRDD).
pub(crate) fn store_fresh_milestones<R: Runtime>(
    app: &AppHandle<R>,
    target: &GithubTarget,
    fresh: &[TrackerMilestone],
) {
    let state = app.project_store::<GithubDeliveryState>();
    let _turn = state.edits.enter();
    let stored = cached(app, target).and_then(|read| {
        let Some(mut read) = read else { return Ok(false) };
        let before = read.clone();
        for milestone in fresh {
            read.replace_milestone(milestone.clone());
        }
        if read == before {
            return Ok(false);
        }
        store_edit(app, target, &read).map(|_| true)
    });
    match stored {
        Ok(changed) => log(
            app,
            LogLevel::Debug,
            "plan milestones cached",
            crate::log_fields! { "milestones" => fresh.len(), "changed" => changed },
        ),
        Err(error) => log(
            app,
            LogLevel::Warn,
            "plan milestone cache update failed",
            crate::log_fields! { "code" => &error.code },
        ),
    }
}
