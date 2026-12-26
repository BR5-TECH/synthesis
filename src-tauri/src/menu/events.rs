//! The id-to-action mapping and the two event handlers the runtime calls (SNV-FR-24, SNV-FR-25, SNV-FR-26).

use super::*;
use tauri::Emitter;

/// The intent a File-menu item carries once its native menu event fires. Pure
/// data so the id -> action mapping (`menu_event_action`) is unit-testable
/// without a Tauri runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MenuAction {
    /// Open the New File modal (owned by NFI-new-file.md, SNV-FR-24).
    NewFile,
    /// Open the New Folder modal (owned by NFW-new-folder.md, SNV-FR-24).
    NewFolder,
    /// Open the New Artifact modal (owned by NAW-new-artifact.md, SNV-FR-24).
    NewArtifact,
    /// Write the active tab's content (SNV-FR-29).
    Save,
    /// Write everything holding unsaved changes (SNV-FR-31).
    SaveAll,
    /// Close the open project and return to the Project picker (SNV-FR-25).
    CloseProject,
    /// Open the Project picker as a modal over the focused project window
    /// (PJT-FR-PILG).
    NewTab,
    /// Open the move dialog in the focused project window (SNV-FR-PYBG).
    MoveProject,
    /// Activate the next tab (PJT-FR-EKKA).
    NextTab,
    /// Activate the previous tab (PJT-FR-EKKA).
    PreviousTab,
    /// Quit the whole application (SNV-FR-26).
    Exit,
    /// Open, switch to, or toggle the Editor's Find panel (SNV-FR-43).
    Find,
    /// The same for the Find & Replace panel (SNV-FR-43).
    FindReplace,
    /// Open or focus the Settings child window (SWN-FR-14).
    Settings,
    /// Open the About panel in the window that is showing (SNV-FR-KXPE,
    /// ABT-FR-KMVD).
    About,
    /// Open the Diagnostics panel in the window that is showing (SNV-FR-MRGA,
    /// DGN-FR-LJMU).
    Diagnostics,
    /// Zoom In, Zoom Out, and Actual Size of the Zoom submenu (SNV-FR-LVDP).
    ZoomIn,
    ZoomOut,
    ZoomReset,
    /// A step item of the Zoom submenu, with its step in percent (SNV-FR-LVDP).
    ZoomTo(u32),
}

impl MenuAction {
    /// SWN-FR-02: whether this action survives the Settings window being open.
    ///
    /// While it is open the parent window "accepts no pointer, keyboard, or
    /// menu interaction", so every item that acts on the parent is inert. The
    /// settings entry is not among them — a second activation focuses the
    /// window already open (SWN-FR-06) — and neither is the quit, which writes
    /// the window's pending changes first and then goes (SWN-FR-19).
    pub(super) fn reaches_past_a_settings_window(self) -> bool {
        matches!(self, Self::Settings | Self::Exit)
    }

    /// SNV-FR-QHMA: whether the check marks of the Zoom submenu must be shown
    /// again. The menu layer toggles a step item on its click, and the command
    /// items have no check mark.
    pub(super) fn resyncs_zoom_check_marks(self) -> bool {
        matches!(self, Self::ZoomTo(_))
    }
}

/// Map a native menu-event id to the menu action it represents, or `None` for
/// any id we do not own (the predefined Edit/Window roles, which the OS
/// dispatches itself). Pure — unit-tested in `tests`.
pub(super) fn menu_event_action(id: &str) -> Option<MenuAction> {
    match id {
        MENU_NEW_FILE => Some(MenuAction::NewFile),
        MENU_NEW_FOLDER => Some(MenuAction::NewFolder),
        MENU_NEW_ARTIFACT => Some(MenuAction::NewArtifact),
        MENU_SAVE => Some(MenuAction::Save),
        MENU_SAVE_ALL => Some(MenuAction::SaveAll),
        MENU_CLOSE_PROJECT => Some(MenuAction::CloseProject),
        MENU_NEW_TAB => Some(MenuAction::NewTab),
        MENU_MOVE_PROJECT => Some(MenuAction::MoveProject),
        MENU_NEXT_TAB => Some(MenuAction::NextTab),
        MENU_PREVIOUS_TAB => Some(MenuAction::PreviousTab),
        MENU_FIND => Some(MenuAction::Find),
        MENU_FIND_REPLACE => Some(MenuAction::FindReplace),
        MENU_SETTINGS => Some(MenuAction::Settings),
        MENU_ABOUT => Some(MenuAction::About),
        MENU_DIAGNOSTICS => Some(MenuAction::Diagnostics),
        // Both quit entry points — File -> Exit and the app submenu's Quit —
        // are the same action (SNV-FR-26).
        MENU_EXIT | MENU_QUIT => Some(MenuAction::Exit),
        MENU_ZOOM_IN => Some(MenuAction::ZoomIn),
        MENU_ZOOM_OUT => Some(MenuAction::ZoomOut),
        MENU_ZOOM_RESET => Some(MenuAction::ZoomReset),
        other => zoom_step_of(other).map(MenuAction::ZoomTo),
    }
}

/// Dispatch a native menu event (SNV-FR-24 / SNV-FR-25 / SNV-FR-26). Unowned
/// ids (the predefined Edit/Window roles) are ignored — the OS handles them.
/// Every owned item relays its intent to the frontend and changes no backend
/// state here: Close Project's teardown waits for the frontend's `close_project`
/// call, because the pending Editor writes that must precede it (EDT-FR-33) can
/// only happen while the project is still open, and Exit waits for the
/// frontend's `finish_exit` for the same reason. Emits are best-effort.
pub fn handle_menu_event<R: tauri::Runtime>(app: &tauri::AppHandle<R>, id: &str) {
    let Some(action) = menu_event_action(id) else {
        return;
    };
    // SNV-FR-QHMA: the menu layer toggled the check mark of the clicked step
    // item. Show the pushed state again before anything can swallow the click.
    if action.resyncs_zoom_check_marks() {
        reapply(app);
    }
    // SWN-FR-02: the Settings window blocks its parent, and the
    // application menu is the parent's. Everything that would act on the parent
    // is swallowed here rather than relayed to a window that cannot show what it
    // did — a disabled webview still runs its JavaScript, so an unfiltered
    // ⌘S would write while the author believes the window is inert.
    if !action.reaches_past_a_settings_window()
        && crate::settings_window::a_settings_window_is_open(app)
    {
        // SES-FR-AJEA: the accelerator of Find can reach the menu before the
        // Settings window, whose search field it belongs to while it is open.
        if action == MenuAction::Find {
            crate::settings_window::relay_find(app);
        }
        return;
    }
    let mut payload = serde_json::Value::Null;
    let event = match action {
        // SWN-FR-14: the settings entry opens or focuses the window from this
        // side. It relays nothing: the Settings window is a window of the
        // application rather than a surface of the main one, so there is no
        // frontend to ask (SWN-FR-01).
        MenuAction::Settings => {
            crate::settings_window::request_open(app, None);
            return;
        }
        MenuAction::NewFile => MENU_NEW_FILE,
        MenuAction::NewFolder => MENU_NEW_FOLDER,
        MenuAction::NewArtifact => MENU_NEW_ARTIFACT,
        MenuAction::Save => MENU_SAVE,
        MenuAction::SaveAll => MENU_SAVE_ALL,
        MenuAction::CloseProject => MENU_CLOSE_PROJECT,
        MenuAction::NewTab => MENU_NEW_TAB,
        MenuAction::MoveProject => MENU_MOVE_PROJECT,
        MenuAction::NextTab => {
            crate::project_windows::activate_neighbour(app, 1);
            return;
        }
        MenuAction::PreviousTab => {
            crate::project_windows::activate_neighbour(app, -1);
            return;
        }
        // ABT-FR-KMVD: the panel is drawn inside the window, so this side only
        // relays the intent. It is swallowed above while a settings window is
        // open (ABT-FR-NVQT).
        MenuAction::About => MENU_ABOUT,
        // DGN-FR-LJMU, DGN-FR-PDEX: as About, the panel is drawn inside the
        // window, and the entry is swallowed above while a settings window is open.
        MenuAction::Diagnostics => MENU_DIAGNOSTICS,
        // SNV-FR-43: the panels live entirely in the frontend, so this side
        // contributes the items, their accelerators, and their enabled state
        // and relays the intent (EFR-FR-AYNZ / EFR-FR-BJUY).
        MenuAction::Find => MENU_FIND,
        MenuAction::FindReplace => MENU_FIND_REPLACE,
        // SNV-FR-LVDP: the level lives in the frontend (EZM-FR-SOZM), so this
        // side relays the intent. A step item carries its step.
        MenuAction::ZoomIn => MENU_ZOOM_IN,
        MenuAction::ZoomOut => MENU_ZOOM_OUT,
        MenuAction::ZoomReset => MENU_ZOOM_RESET,
        MenuAction::ZoomTo(percent) => {
            payload = serde_json::json!({ "percent": percent });
            MENU_ZOOM_SET
        }
        MenuAction::Exit => {
            request_exit(app);
            return;
        }
    };
    // PWN-FR-AINZ: a menu item acts on the project window that has focus.
    let focused = crate::project_windows::focused_project_window_label(app);
    let several = app
        .try_state::<crate::project_windows::ProjectWindows>()
        .is_some_and(|windows| windows.entries().len() > 1);
    if several && app.get_webview_window(&focused).is_some() {
        let _ = app.emit_to(focused.as_str(), event, payload);
    } else {
        let _ = app.emit(event, payload);
    }
}

/// Ask the frontend to write its pending changes and then quit (SNV-FR-26 /
/// EDT-FR-33). When the request cannot be held — there is no webview left to
/// answer it, or an earlier request went unanswered past its grace period — the
/// application quits now, so neither a wedged frontend nor a missing one can
/// leave the user with an application that refuses to close.
pub(super) fn request_exit<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    if !begin_exit(app, &app.state::<ExitGate>(), None) {
        app.exit(0);
    }
}

/// EMB-FR-VQSK: ask for a root-tip check of the project of the window that
/// gained focus. A window with no project asks for no check of another one.
fn note_root_tip_check_of<R: tauri::Runtime>(window: &tauri::Window<R>) {
    let app = window.app_handle();
    let project = app
        .try_state::<crate::project_windows::ProjectWindows>()
        .and_then(|windows| windows.project_of(window.label()));
    match project {
        Some(id) => crate::project_scope::context::run_in(&id, || {
            crate::embeddings::note_root_tip_check(app)
        }),
        None => crate::embeddings::note_root_tip_check(app),
    }
}

/// Intercept a request to close a window (SNV-FR-26 / EDT-FR-33). Closing the
/// *last* window quits the application, so it is held exactly like any other
/// quit request — and it has to be held here, while the webview still exists to
/// flush and to answer. The frontend replies with `finish_exit`: `true` quits
/// via `app.exit`, `false` cancels and leaves the window open (EDT-FR-32).
///
/// Closing a window that is not the last one is left alone: it closes the window
/// without quitting, so there is nothing to hold. The application declares a
/// single window today, which makes that branch unreachable — it is here so that
/// adding a second one closes it rather than quitting the application out from
/// under the user.
pub fn handle_window_event<R: tauri::Runtime>(
    window: &tauri::Window<R>,
    event: &tauri::WindowEvent,
) {
    // SWN-FR-08: a settings window owns what happens to itself — closing one
    // writes every pending change in every one of its sections first, which is
    // a different teardown from the application's.
    if crate::settings_window::handle_window_event(window, event) {
        return;
    }
    // EMB-FR-VQSK: the main window gained focus, so the root branch tip may
    // have moved while the author was elsewhere.
    if matches!(event, tauri::WindowEvent::Focused(true)) {
        // PWN-FR-CFSW: the tab of a window that gains focus is the active one.
        crate::project_windows::note_window_focused(window.app_handle(), window.label());
        crate::environment::laptop::note_focus(window.app_handle(), window.label());
        note_root_tip_check_of(window);
        return;
    }
    if matches!(event, tauri::WindowEvent::Destroyed) {
        crate::environment::laptop::note_window_left(window.app_handle(), window.label());
        return;
    }
    let tauri::WindowEvent::CloseRequested { api, .. } = event else {
        return;
    };
    let app = window.app_handle();
    // PJT-FR-PCCL: the close control of a project window runs the close flow of
    // its project tab, while other project tabs stay open.
    if let Some(windows) = app.try_state::<crate::project_windows::ProjectWindows>() {
        if windows.entries().len() > 1 {
            if let Some(project_id) = windows.project_of(window.label()) {
                api.prevent_close();
                let _ = app.emit_to(
                    window.label(),
                    crate::project_windows::EVENT_CLOSE_REQUESTED,
                    serde_json::json!({ "projectId": project_id }),
                );
                return;
            }
        }
    }
    // The closing window is still counted here; more than one means the
    // application survives this close.
    if app.webview_windows().len() > 1 {
        return;
    }
    if begin_exit(app, &app.state::<ExitGate>(), None) {
        api.prevent_close();
    }
}
