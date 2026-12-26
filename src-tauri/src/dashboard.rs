//! The reminders of the Dashboard (`PST-project-storage.md` PST-FR-12). They come
//! from the notes that carry a reminder (`NTC-notes-storage.md` NTC-FR-17), read
//! at each call.

use serde::Serialize;

use crate::log_fields;
use crate::logging::{log_debug, log_warn, Domain, BUFFER};
use crate::notes::Note;
use crate::project::ProjectState;
use crate::statistics::time::parse_instant_ms;

/// PST-FR-12: how far ahead a reminder is served.
const AHEAD_MS: i64 = 24 * 60 * 60 * 1000;

/// The most characters of the first words of a note.
const TEXT_CHARS: usize = 80;

/// PST-FR-12 contract surface.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DueReminder {
    pub note_id: String,
    /// The first words of the note.
    pub text: String,
    /// The entity that the note is attached to, or `null` for a note of the
    /// project.
    pub entity: Option<String>,
    /// The instant of the reminder, as the note holds it.
    pub at: String,
}

/// The first line of a note that holds words, without its Markdown marks, cut to
/// [`TEXT_CHARS`].
fn first_words(body: &str) -> String {
    let marks = |c: char| c.is_whitespace() || matches!(c, '#' | '>' | '-' | '+');
    let lines = body.lines().map(|line| line.replace(['*', '`'], ""));
    let line = lines.map(|line| line.trim_matches(marks).to_string()).find(|l| !l.is_empty());
    crate::tools::bounded_argument(&line.unwrap_or_default(), TEXT_CHARS)
}

/// PST-FR-12 (pure): the notes of `notes` whose reminder is due at `now_ms`, or
/// comes in the next 24 hours, in the given order. An instant that does not read
/// is never due.
fn due_from(notes: Vec<Note>, now_ms: i64) -> Vec<DueReminder> {
    notes
        .into_iter()
        .filter_map(|note| {
            let at = note.reminder?;
            let due = parse_instant_ms(&at)? <= now_ms.saturating_add(AHEAD_MS);
            due.then(|| DueReminder {
                note_id: note.id,
                text: first_words(&note.body),
                entity: note.scope.entity_id().map(str::to_string),
                at,
            })
        })
        .collect()
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as i64)
}

/// PST-FR-12: `"list due reminders"`, the soonest first. With no project open
/// there is none.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn list_due_reminders(
    app: crate::runtime::AppHandle,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<Vec<DueReminder>, String> {
    let Ok(root) = project.require_root() else {
        log_warn(
            &app,
            &BUFFER,
            &[Domain::Backend],
            "due reminders not read: no project is open",
            log_fields! {},
        );
        return Ok(Vec::new());
    };
    let notes = crate::notes::reminder_notes(&root);
    let with_reminder = notes.len();
    let due = due_from(notes, now_ms());
    log_debug(
        &app,
        &BUFFER,
        &[Domain::Backend],
        "due reminders read",
        log_fields! { "notes" => with_reminder, "due" => due.len() },
    );
    Ok(due)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notes::NoteScope;

    fn note(id: &str, body: &str, reminder: Option<&str>, entity: Option<&str>) -> Note {
        let scope = entity.map_or(NoteScope::Project, |path| NoteScope::Entity {
            entity_path: path.into(),
            entity_id: path.into(),
        });
        Note {
            id: id.into(),
            scope,
            body: body.into(),
            reminder: reminder.map(str::to_string),
            revision: None,
            created_at: "2026-12-01T00:00:00Z".into(),
            updated_at: "2026-12-01T00:00:00Z".into(),
        }
    }

    // PST-FR-12: a reminder that is due or comes in the next 24 hours is served
    // with its entity. A later one, a note with none, and an instant that does
    // not read are not.
    #[test]
    fn the_reminders_of_the_next_day_are_served() {
        let now = parse_instant_ms("2026-12-26T10:00:00Z").unwrap();
        let notes = vec![
            note("past", "Call the bank", Some("2026-12-20T10:00:00.000Z"), None),
            note("edge", "# Review", Some("2026-12-27T10:00:00Z"), Some("docs/HLD.md")),
            note("later", "Later", Some("2026-12-27T10:00:01Z"), None),
            note("none", "None", None, None),
            note("broken", "Broken", Some("tomorrow"), None),
        ];
        let due = due_from(notes, now);
        assert_eq!(
            serde_json::to_value(due).unwrap(),
            serde_json::json!([
                {
                    "noteId": "past", "text": "Call the bank", "entity": null,
                    "at": "2026-12-20T10:00:00.000Z",
                },
                {
                    "noteId": "edge", "text": "Review", "entity": "docs/HLD.md",
                    "at": "2026-12-27T10:00:00Z",
                },
            ])
        );
    }

    // PST-FR-12: the first words of a note.
    #[test]
    fn the_text_is_the_first_words_of_the_note() {
        let long = "x".repeat(81);
        let cut = format!("{}…", "x".repeat(80));
        for (name, body, text) in [
            ("empty", " \n", ""),
            ("a heading after a blank line", "\n## Ship it\n\nToday.", "Ship it"),
            ("a list", "- **Ask** Ada\n- Wait", "Ask Ada"),
            ("a rule first", "---\nAfter it", "After it"),
            ("a long line", long.as_str(), cut.as_str()),
        ] {
            assert_eq!(first_words(body), text, "{name}");
        }
    }
}
