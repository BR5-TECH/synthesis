//! The one way to the browser of the author.
//!
//! In a remote environment the browser is on the laptop, so the service sends
//! the address there (`RNC-remote-connection.md` RNC-FR-TRST).

use tauri::{AppHandle, Runtime};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotOpened;

/// Whether an address can go to a browser.
pub fn is_web_address(url: &str) -> bool {
    url::Url::parse(url).is_ok_and(|url| matches!(url.scheme(), "http" | "https"))
}

#[cfg(feature = "desktop")]
pub fn open_url<R: Runtime>(app: &AppHandle<R>, url: &str) -> Result<(), NotOpened> {
    use tauri_plugin_opener::OpenerExt;
    app.opener().open_url(url, None::<&str>).map_err(|_| NotOpened)
}

/// The event that carries an address to the laptop.
pub const OPEN_URL_REQUESTED: &str = "environment-open-url";

#[cfg(not(feature = "desktop"))]
pub fn open_url<R: Runtime>(app: &AppHandle<R>, url: &str) -> Result<(), NotOpened> {
    use tauri::Emitter;
    if !is_web_address(url) {
        return Err(NotOpened);
    }
    app.emit(OPEN_URL_REQUESTED, serde_json::json!({ "url": url })).map_err(|_| NotOpened)
}

#[cfg(test)]
mod tests {
    use super::is_web_address;

    // RNC-FR-TRST: a host opens a web page here and starts nothing else.
    #[test]
    fn only_a_web_address_goes_to_the_browser() {
        for (url, web) in [
            ("https://example.com/a", true),
            ("http://127.0.0.1:1/a", true),
            ("file:///etc/passwd", false),
            ("javascript:alert(1)", false),
            ("ssh://box", false),
            ("/Applications/Calculator.app", false),
        ] {
            assert_eq!(is_web_address(url), web, "{url}");
        }
    }
}
