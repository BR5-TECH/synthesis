//! FDS-FR-MIIP: the brief as the text that an agent of the surface `floor`
//! reads. The desktop renders the same brief from its data.

use super::model::{FactoryBrief, FocusView, NextReason, RootBlocker};

/// FBR-FR-UENR: what stands for a part that could not be read.
const UNREAD: &str = "Not available now. Do not guess.";

/// FBR-FR-BJEJ: the focus as one line, or `None` where the project has none.
pub fn focus_line(focus: Option<&FocusView>) -> Option<String> {
    let focus = focus?;
    let items: Vec<String> = focus
        .items
        .iter()
        .map(|i| if i.finished { format!("{} (finished)", i.item_id) } else { i.item_id.clone() })
        .collect();
    let items =
        if items.is_empty() { String::new() } else { format!(" Items: {}.", items.join(", ")) };
    Some(format!("{}{items}", focus.text))
}

fn root_text(root: &RootBlocker) -> String {
    match root {
        RootBlocker::Item { item_id, status } => format!("{item_id}, which is {}", status.as_str()),
        RootBlocker::External(wait) => {
            format!("the issue \"{}\" of another project: {}", wait.title, wait.url)
        }
        RootBlocker::TrackerStatus { item_id } => {
            format!("the Blocked status that a person set on {item_id}")
        }
    }
}

/// The brief in plain lines. A part with no entry is left out, and a part that
/// could not be read says so (FBR-FR-UENR). `name_of` gives the name of an
/// item.
pub fn brief_text(brief: &FactoryBrief, name_of: &dyn Fn(&str) -> String) -> String {
    let mut out: Vec<String> = Vec::new();
    let named = |id: &str| match name_of(id) {
        name if name.is_empty() => id.to_string(),
        name => format!("{id} \"{name}\""),
    };
    let mut part = |title: String, rows: Vec<String>| {
        if !rows.is_empty() {
            out.push(title);
            out.extend(rows.into_iter().map(|row| format!("- {row}")));
        }
    };
    part("Focus of the author:".into(), focus_line(brief.focus.as_ref()).into_iter().collect());
    match &brief.changed {
        None => part("Changed:".into(), vec![UNREAD.into()]),
        Some(changed) => part(
            format!("Changed since {}:", brief.since),
            changed
                .iter()
                .map(|c| {
                    let before = c.before.map_or("new", |s| s.as_str());
                    format!("{}: {before} -> {}", named(&c.item_id), c.after.as_str())
                })
                .collect(),
        ),
    }
    part(
        "Running:".into(),
        brief
            .running
            .iter()
            .map(|r| match &r.latest_run {
                Some(run) => {
                    format!("{}: run {}, pass {}", named(&r.item_id), run.run_id, run.pass)
                }
                None => named(&r.item_id),
            })
            .collect(),
    );
    let counts = &brief.waits.counts;
    part(
        format!(
            "Waits for the author: {} block work, {} approvals, {} merges. The first ones:",
            counts.blocks_work, counts.approvals, counts.merges
        ),
        brief.waits.first.iter().map(|i| format!("[{}] {}", i.kind.as_str(), i.title)).collect(),
    );
    part(
        "Stuck:".into(),
        brief
            .stuck
            .iter()
            .map(|s| format!("{} waits for {}", named(&s.item_id), root_text(&s.root)))
            .collect(),
    );
    part(
        "Next:".into(),
        brief
            .next
            .iter()
            .map(|n| {
                let what = match n.reason {
                    NextReason::Start => "is ready to start",
                    NextReason::Go => "has tasks that wait for the author's Go",
                    NextReason::Plan => "has no task yet",
                };
                let focus = if n.in_focus { " (in the focus)" } else { "" };
                format!("{} {what}{focus}", named(&n.item_id))
            })
            .collect(),
    );
    if let Some(outside) = &brief.outside {
        part(
            "Merged outside the Factory, so the plan may not know it:".into(),
            outside
                .iter()
                .map(|m| match m.feature_ids.is_empty() {
                    true => format!("{} {}", m.commit, m.title),
                    false => format!("{} {} [{}]", m.commit, m.title, m.feature_ids.join(", ")),
                })
                .collect(),
        );
    } else {
        part("Merged outside the Factory:".into(), vec![UNREAD.into()]);
    }
    if let Some(r) = &brief.reminders {
        let mut rows = Vec::new();
        for (count, what) in [
            (r.unplanned, "HLD features have no plan item"),
            (r.changed_since_planned, "HLD features changed after they were planned"),
            (r.off_hld_specifications, "specifications name no HLD feature"),
            (r.notes.len(), "warnings of run agents are not read"),
        ] {
            if count > 0 {
                rows.push(format!("{count} {what}"));
            }
        }
        rows.extend(
            r.change_sets
                .iter()
                .map(|c| format!("{}: {} tasks have no text yet", named(&c.item_id), c.count)),
        );
        rows.extend(r.shelf_due.iter().map(|e| {
            format!(
                "{} is on the shelf until {}",
                named(e.target.id()),
                e.until.as_deref().unwrap_or("now")
            )
        }));
        // FBR-FR-MWKJ.
        rows.extend(
            r.features_to_close.iter().map(|id| {
                format!("{}: each task is merged, and its ticket is still open", named(id))
            }),
        );
        part("Reminders:".into(), rows);
    } else {
        part("Reminders:".into(), vec![UNREAD.into()]);
    }
    if out.is_empty() {
        out.push("Nothing changed, nothing runs, and nothing waits.".to_string());
    }
    out.join("\n")
}
