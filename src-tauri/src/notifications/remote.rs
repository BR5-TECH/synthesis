//! The notifications of the service of a remote environment. The notification
//! centre is on the laptop, so each request goes there as an event
//! (`RNV-remote-environments.md` RNV-FR-NTFY).

use std::sync::OnceLock;

use tauri::Emitter;

use super::{NotificationRequest, NotificationSink, PermissionState, PostError};
use crate::runtime::AppHandle;

/// Carries `{ id, request }` to the laptop.
pub const NOTIFICATION_REQUESTED: &str = "environment-notification";

static APP: OnceLock<AppHandle> = OnceLock::new();

pub(super) fn install(app: &AppHandle) {
    let _ = APP.set(app.clone());
}

pub struct OsSink;

impl NotificationSink for OsSink {
    fn deliver(
        &self,
        id: &str,
        request: &NotificationRequest,
        _on_click: Box<dyn FnOnce() + Send>,
    ) -> Result<(), PostError> {
        let app = APP.get().ok_or(PostError::DeliveryFailed)?;
        let payload = serde_json::json!({ "id": id, "request": request });
        app.emit(NOTIFICATION_REQUESTED, payload).map_err(|_| PostError::DeliveryFailed)
    }

    fn retract(&self, _id: &str) {}

    /// The laptop asks the author.
    fn permission(&self) -> PermissionState {
        PermissionState::Granted
    }

    fn request_permission(&self) -> PermissionState {
        self.permission()
    }
}
