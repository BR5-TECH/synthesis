//! The three commands of `TIX-ticket-index.md`.

use tauri::{AppHandle, Manager, Runtime};

use super::store::meta;
use super::{mount, state, TicketSearchState, ERR_NOT_INDEXED, ERR_NO_PROJECT};
use crate::global_settings::GlobalSettingsStore;
use crate::log_fields;
use crate::logging::{self, Domain, BUFFER};
use crate::project::OpenProject;

/// "get ticket search state".
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn get_ticket_search_state(
    app: crate::runtime::AppHandle,
) -> Result<TicketSearchState, String> {
    state(&app)
}

/// "set ticket search enabled (enabled)".
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn set_ticket_search_enabled(
    enabled: bool,
    app: crate::runtime::AppHandle,
) -> Result<TicketSearchState, String> {
    set_enabled(&app, enabled)
}

/// TIX-FR-XPPW, TIX-FR-PLXI, TIX-FR-JXNF.
pub(super) fn set_enabled<R: Runtime>(
    app: &AppHandle<R>,
    enabled: bool,
) -> Result<TicketSearchState, String> {
    let service = mount(app)?;
    let key = app.open_project_state().ok_or(ERR_NO_PROJECT)?.slot_key();
    app.try_state::<GlobalSettingsStore>()
        .ok_or(ERR_NO_PROJECT)?
        .save_ticket_search(&key, enabled)?;
    service.set_enabled(enabled)?;
    service.ensure_worker(app);
    logging::log_info(
        app,
        &BUFFER,
        &[Domain::Backend],
        "ticket search setting changed",
        log_fields! { "enabled" => enabled },
    );
    service.emit(app);
    state(app)
}

/// "open indexed ticket (number)".
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn open_indexed_ticket(number: u64, app: crate::runtime::AppHandle) -> Result<(), String> {
    let url = indexed_address(&app, number)?;
    crate::open_url::open_url(&app, &url).map_err(|_| {
        logging::log_warn(
            &app,
            &BUFFER,
            &[Domain::Backend],
            "a ticket could not be opened",
            log_fields! { "ticket" => number },
        );
        ERR_NOT_INDEXED.to_string()
    })
}

/// TIX-FR-ZYEO: the address of one indexed ticket. The value comes from a
/// file, so only the HTTPS issue page of that number is given to the system.
pub(super) fn indexed_address<R: Runtime>(
    app: &AppHandle<R>,
    number: u64,
) -> Result<String, String> {
    let held = mount(app)?.read_current(|s| Ok((s.meta(meta::REPOSITORY)?, s.ticket(number)?)))?;
    match held {
        Some((Some(repository), Some(ticket)))
            if is_issue_page(&ticket.url, &repository, number) =>
        {
            Ok(ticket.url)
        }
        _ => Err(ERR_NOT_INDEXED.to_string()),
    }
}

/// Whether `url` is `https://<host>/<owner>/<name>/issues/<number>` on the host
/// of `repository`. A renamed repository keeps its host.
fn is_issue_page(url: &str, repository: &str, number: u64) -> bool {
    let host = repository.split('/').next().unwrap_or_default();
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let parts: Vec<&str> = rest.split('/').collect();
    let plain = |part: &str| {
        !part.is_empty()
            && part.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    matches!(parts.as_slice(), [at, owner, name, "issues", last]
        if at.eq_ignore_ascii_case(host)
            && plain(owner)
            && plain(name)
            && *last == number.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    // TIX-FR-ZYEO: only the HTTPS issue page of that number on the host of the
    // repository.
    #[test]
    fn only_the_issue_page_of_the_number_is_opened() {
        let repository = "github.com/o/r";
        for (url, accepted) in [
            ("https://github.com/O/R/issues/7", true),
            ("https://GitHub.com/renamed/r.new/issues/7", true),
            ("http://github.com/o/r/issues/7", false),
            ("https://evil.example/o/r/issues/7", false),
            ("https://github.com/o/r/issues/8", false),
            ("https://github.com/o/r/pull/7", false),
            ("https://github.com/o/r/issues/7?x=1", false),
            ("https://github.com@evil.example/o/r/issues/7", false),
            ("file:///etc/passwd", false),
        ] {
            assert_eq!(is_issue_page(url, repository, 7), accepted, "{url}");
        }
    }
}
