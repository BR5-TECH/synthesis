//! What a connection brings to the windows of a laptop (RNC-FR-EVTS,
//! RNC-FR-STRM, RNC-FR-TRST).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde_json::Value;
use tauri::ipc::{Channel, InvokeResponseBody, JavaScriptChannelId};
use tauri::Manager;

use super::keep::Environment;
use super::{address, forward, keys, Environments};
use crate::environment::events::{is_known, NOTIFICATION, OPEN_URL};
use crate::environment::link::Sink;
use crate::notifications::NotificationRequest;
use crate::project_scope::PROJECT_ID_FIELD;

type Channels = HashMap<(String, u32), Channel<InvokeResponseBody>>;

/// The channels of the windows. One object must send all messages of a channel,
/// because it numbers them, and the window waits for the next number.
static CHANNELS: Mutex<Option<Channels>> = Mutex::new(None);

pub struct Receiver {
    pub all: Arc<Environments>,
    pub environment: Arc<Environment>,
}

/// Forget the channels of a window that closed or loaded again.
pub fn forget_channels(label: &str) {
    let mut channels = CHANNELS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(channels) = channels.as_mut() {
        channels.retain(|(window, _), _| window != label);
    }
}

/// Give each project id in a payload its address on this laptop.
pub fn address_projects(environment: &str, value: &mut Value) {
    match value {
        Value::Array(items) => {
            items.iter_mut().for_each(|item| address_projects(environment, item));
        }
        Value::Object(fields) => {
            for (name, field) in fields.iter_mut() {
                match field {
                    Value::String(path) if name == PROJECT_ID_FIELD && path.starts_with('/') => {
                        *path = address::address_of(environment, path);
                    }
                    field => address_projects(environment, field),
                }
            }
        }
        _ => {}
    }
}

impl Receiver {
    fn notify(&self, mut payload: Value) {
        let Ok(mut request) =
            serde_json::from_value::<NotificationRequest>(payload["request"].take())
        else {
            return;
        };
        if request.project_id.starts_with('/') {
            request.project_id = address::address_of(&self.environment.id, &request.project_id);
        }
        // Two environments can use the same key.
        request.key = format!("{}:{}", self.environment.id, request.key);
        let app = self.all.app();
        tauri::async_runtime::spawn(async move {
            let _ = crate::notifications::post(request, app).await;
        });
    }

    /// RNC-FR-TRST: a web address and nothing else goes to the browser.
    fn open_url(&self, payload: &Value) {
        let url = payload["url"].as_str().unwrap_or_default();
        if !crate::open_url::is_web_address(url) {
            self.all.log("an address of a host was refused", &self.environment.id, None, "refused");
            return;
        }
        forward::for_sign_in(&self.all, &self.environment, url);
        if crate::open_url::open_url(&self.all.app(), url).is_err() {
            self.all.log("the browser did not open", &self.environment.id, None, "not_opened");
        }
    }
}

impl Sink for Receiver {
    fn event(&self, name: &str, project: Option<&str>, body: Vec<u8>) {
        let mut payload: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        match name {
            NOTIFICATION => self.notify(payload),
            OPEN_URL => self.open_url(&payload),
            name if is_known(name) => {
                address_projects(&self.environment.id, &mut payload);
                self.all.tell(&self.environment.id, project, name, &payload);
            }
            _ => self.all.log(
                "an unknown event of a host was refused",
                &self.environment.id,
                None,
                "refused",
            ),
        }
    }

    fn resync(&self) {
        self.all.log("events were dropped on a slow connection", &self.environment.id, None, "ok");
        self.all.came_back(&self.environment.id, super::PROJECT_RESYNCED);
    }

    fn channel(&self, window: &str, channel: u32, raw: bool, body: Vec<u8>) {
        if !self.all.shows_in(&self.environment.id, window) {
            return;
        }
        let mut channels = CHANNELS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let channels = channels.get_or_insert_with(Default::default);
        let key = (window.to_string(), channel);
        if !channels.contains_key(&key) {
            let Some(view) = self.all.app().get_webview_window(window) else { return };
            let id: Result<JavaScriptChannelId, _> = format!("__CHANNEL__:{channel}").parse();
            let Ok(id) = id else { return };
            channels.insert(key.clone(), id.channel_on(view.as_ref().clone()));
        }
        let body = match raw {
            true => InvokeResponseBody::Raw(body),
            // The text goes into the page as code, so it must be JSON.
            false => {
                let json = serde_json::from_slice::<serde::de::IgnoredAny>(&body).is_ok();
                match String::from_utf8(body) {
                    Ok(text) if json => InvokeResponseBody::Json(text),
                    _ => return,
                }
            }
        };
        let _ = channels[&key].send(body);
    }

    fn taken(&self, window: &str, by: &str) {
        if self.all.shows_in(&self.environment.id, window) {
            let by: String = by.chars().filter(|c| !c.is_control()).take(100).collect();
            self.all.taken(window, &by);
        }
    }

    fn vault_key(&self, key: &str) {
        let kept = keys::keep_vault_key(&self.environment.id, key);
        self.environment.key_not_kept.store(!kept, std::sync::atomic::Ordering::SeqCst);
        if kept {
            self.environment.set_locked(false);
            self.all.publish(&self.environment.id);
        } else {
            self.all.log(
                "the key of an environment could not be kept",
                &self.environment.id,
                None,
                "keychain_unavailable",
            );
            self.all.publish(&self.environment.id);
        }
    }

    fn port_data(&self, stream: u64, body: Vec<u8>) {
        forward::data(&self.environment.id, stream, body);
    }

    fn port_closed(&self, stream: u64) {
        forward::closed(&self.environment.id, stream);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // RNC-FR-ADDR: each project id of an event or an answer is the one that the
    // window knows, at each depth. Other paths stay as they are.
    #[test]
    fn the_projects_of_a_payload_get_their_address() {
        let mut payload = json!({
            "projectId": "/work/a",
            "path": "/work/a/x.md",
            "runs": [{ "projectId": "/work/a", "id": "1" }, { "projectId": "" }],
        });
        address_projects("ab", &mut payload);
        assert_eq!(
            payload,
            json!({
                "projectId": "remote://ab/work/a",
                "path": "/work/a/x.md",
                "runs": [{ "projectId": "remote://ab/work/a", "id": "1" }, { "projectId": "" }],
            })
        );
    }
}
