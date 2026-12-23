//! GDP-FR-VNNU, GDP-FR-IRDD: apply one edit of the plan: take the turn of the
//! edit queue, run the edit against the tracker or the overlay, and store the
//! read cache.

use super::*;

/// GDP-FR-VNNU, GDP-FR-YBHD, GDP-FR-IRDD: apply one edit for the target. The
/// caller holds the turn of the edit queue. It returns the plan and the id of
/// a new item.
pub(crate) fn apply_for_target<R: Runtime>(
    app: &AppHandle<R>,
    target: &GithubTarget,
    edit: &GithubDeliveryEdit,
    seen: Option<SeenValue>,
) -> Result<(GithubDeliveryPlan, Option<String>), DeliveryError> {
    let store = machine_store(app)?;
    if edit.is_overlay() {
        let mut overlay =
            read_delivery_overlay(app, buffer_of(app), &store, &target.project_node_id)?;
        apply_overlay_edit(&mut overlay, edit);
        write_delivery_overlay(app, buffer_of(app), &store, &target.project_node_id, &overlay)?;
        return Ok((load_target(app, target, false)?, None));
    }
    let mut read = match cached(app, target)? {
        Some(read) => read,
        None => shared_read(app, target)?,
    };
    let overlay = read_delivery_overlay(app, buffer_of(app), &store, &target.project_node_id)?;
    let plan = build_plan(&read, &target.settings, &overlay, &target.statuses);
    let adapter = connect(app)?;
    let before = read.clone();
    let result = TrackerEdit {
        adapter: adapter.as_ref(),
        project_id: &target.project_node_id,
        settings: &target.settings,
        read: &mut read,
        plan: &plan,
        seen: Seen::of(edit, seen),
    }
    .apply(edit);
    if read != before {
        store_edit(app, target, &read)?;
    }
    let new_id = result?;
    Ok((answer(app, target, &read, false, None)?, new_id))
}

/// GDP-FR-VNNU, GDP-FR-QHQR: `apply_github_delivery_edit(edit)` on the calling
/// thread.
pub fn apply_edit_impl<R: Runtime>(
    app: &AppHandle<R>,
    edit: GithubDeliveryEdit,
) -> Result<GithubDeliveryPlan, DeliveryError> {
    apply_edit_seen(app, edit, None).map(|(plan, _)| plan)
}

/// GDP-FR-VNNU, GDP-FR-UDOL: [`apply_edit_impl`], which also answers the id
/// of a new item.
pub fn apply_edit_with_id<R: Runtime>(
    app: &AppHandle<R>,
    edit: GithubDeliveryEdit,
) -> Result<(GithubDeliveryPlan, Option<String>), DeliveryError> {
    apply_edit_seen(app, edit, None)
}

/// GDP-FR-GBDF: [`apply_edit_with_id`] with the value that the author saw.
pub fn apply_edit_seen<R: Runtime>(
    app: &AppHandle<R>,
    edit: GithubDeliveryEdit,
    seen: Option<SeenValue>,
) -> Result<(GithubDeliveryPlan, Option<String>), DeliveryError> {
    let started = Instant::now();
    let name = edit.name();
    log(
        app,
        LogLevel::Debug,
        "github delivery edit started",
        crate::log_fields! { "edit" => name },
    );
    let result = delivery_target(app).and_then(|target| {
        let state = app.project_store::<GithubDeliveryState>();
        let _turn = state.edits.enter();
        apply_for_target(app, &target, &edit, seen)
    });
    match &result {
        Ok(_) => log(
            app,
            LogLevel::Info,
            "github delivery edit applied",
            crate::log_fields! { "edit" => name, "ms" => started.elapsed().as_millis() as u64 },
        ),
        Err(e) => log(
            app,
            LogLevel::Warn,
            "github delivery edit refused",
            crate::log_fields! { "edit" => name, "code" => &e.code, "ms" => started.elapsed().as_millis() as u64 },
        ),
    }
    result
}
