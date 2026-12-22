//! SNV-FR-GLBN: the windows of the application never leave its own pages.
//!
//! The rich editor is an editable field, so the system context menu opens on
//! it (SNV-FR-WCQH), and that menu can open a link in the window itself. A
//! window that goes to another address loses the application until a reload.
//! This plugin refuses every navigation of a webview away from the pages of the
//! application, and opens a refused web address in the system browser.
//!
//! A request to open a new window needs no hook here: no webview of the
//! application installs a new-window handler, and with none the webview
//! refuses the request.

use tauri::plugin::{Builder, TauriPlugin};
use tauri::{Manager, Runtime, Url};

use crate::log_fields;
use crate::logging::{self, Domain, BUFFER};

/// What the guard does with one navigation.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Navigation {
    /// A page of the application.
    Allow,
    /// Not a page of the application. A web address opens in the system
    /// browser; any other address opens nowhere.
    Refuse { open_externally: bool },
}

/// SNV-FR-GLBN: decide one navigation. `dev_url` is the address of the
/// development server, where the build has one.
pub(crate) fn decide(url: &Url, dev_url: Option<&Url>) -> Navigation {
    if is_application_page(url, dev_url) {
        return Navigation::Allow;
    }
    Navigation::Refuse { open_externally: matches!(url.scheme(), "http" | "https") }
}

fn is_application_page(url: &Url, dev_url: Option<&Url>) -> bool {
    match url.scheme() {
        // The bundled pages on macOS and Linux.
        "tauri" => url.host_str() == Some("localhost"),
        // An empty document carries no page of anybody else. The inline document
        // of a frame (`srcdoc`) is text that the application gives the frame,
        // such as the restricted proof viewer. The webview sends the
        // navigations of its frames here too.
        "about" => matches!(url.path(), "blank" | "srcdoc"),
        // The bundled pages on Windows, which carry no port, and the
        // development server.
        "http" | "https" => {
            (url.host_str() == Some("tauri.localhost") && url.port().is_none())
                || dev_url.is_some_and(|dev| same_origin(url, dev))
        }
        _ => false,
    }
}

fn same_origin(a: &Url, b: &Url) -> bool {
    a.scheme() == b.scheme()
        && a.host_str() == b.host_str()
        && a.port_or_known_default() == b.port_or_known_default()
}

/// The plugin that applies [`decide`] to every webview of the application.
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("navigation-guard")
        .on_navigation(|webview, url| {
            let app = webview.app_handle();
            // The development server serves the pages of a development build
            // alone: a bundled build keeps the address in its configuration.
            let dev_url = tauri::is_dev().then(|| app.config().build.dev_url.clone()).flatten();
            match decide(url, dev_url.as_ref()) {
                Navigation::Allow => true,
                Navigation::Refuse { open_externally } => {
                    refuse(app, webview.label(), url, open_externally);
                    false
                }
            }
        })
        .build()
}

/// SNV-FR-GLBN: the fields of a refusal record. The scheme alone of the
/// address: the address can name a file or carry a token.
fn refusal_fields(label: &str, url: &Url, open_externally: bool) -> logging::Fields {
    log_fields! {
        "window" => label,
        "scheme" => url.scheme(),
        "opens_externally" => open_externally,
    }
}

fn refuse<R: Runtime>(app: &tauri::AppHandle<R>, label: &str, url: &Url, open_externally: bool) {
    logging::log_warn(
        app,
        &BUFFER,
        &[Domain::Frontend, Domain::Backend],
        "window navigation away from the application was refused",
        refusal_fields(label, url, open_externally),
    );
    if !open_externally {
        return;
    }
    use tauri_plugin_opener::OpenerExt;
    if app.opener().open_url(url.as_str(), None::<&str>).is_err() {
        logging::log_error(
            app,
            &BUFFER,
            &[Domain::Frontend, Domain::Backend],
            "a refused web address could not be opened in the system browser",
            log_fields! { "scheme" => url.scheme() },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).expect("a valid address")
    }

    // SNV-FR-GLBN: the pages of the application are allowed: the bundled
    // pages on each platform, the development server, an empty document, and
    // the inline document of a frame.
    #[test]
    fn the_pages_of_the_application_are_allowed() {
        let dev = url("http://localhost:1420");
        for page in [
            "tauri://localhost/",
            "tauri://localhost/index.html?settings=1#x",
            "http://tauri.localhost/",
            "https://tauri.localhost/index.html",
            "http://localhost:1420/",
            "http://localhost:1420/src/main.tsx?window=settings",
            "about:blank",
            "about:srcdoc",
        ] {
            assert_eq!(decide(&url(page), Some(&dev)), Navigation::Allow, "{page}");
        }
    }

    // SNV-FR-GLBN: a web address is refused and opens in the system browser.
    // A look-alike of a page of the application is not one.
    #[test]
    fn a_web_address_is_refused_and_opens_externally() {
        let dev = url("http://localhost:1420");
        for address in [
            "https://example.com/",
            "http://localhost:1421/",
            "https://localhost:1420/",
            "http://tauri.localhost.example.com/",
            "https://github.com/org/repo/pull/7",
        ] {
            assert_eq!(
                decide(&url(address), Some(&dev)),
                Navigation::Refuse { open_externally: true },
                "{address}"
            );
        }
    }

    // SNV-FR-GLBN: with no development server, its address is no page of the
    // application.
    #[test]
    fn without_a_development_server_localhost_is_refused() {
        assert_eq!(
            decide(&url("http://localhost:1420/"), None),
            Navigation::Refuse { open_externally: true }
        );
    }

    // SNV-FR-GLBN: an address that is not a web address is refused, and opens
    // nowhere.
    #[test]
    fn any_other_address_is_refused_and_opens_nowhere() {
        for address in [
            "file:///etc/passwd",
            "tauri://example.com/",
            "about:config",
            "data:text/html,hello",
            "blob:tauri://localhost/1234",
            "javascript:alert(1)",
            "mailto:someone@example.com",
        ] {
            assert_eq!(
                decide(&url(address), None),
                Navigation::Refuse { open_externally: false },
                "{address}"
            );
        }
    }

    // SNV-FR-GLBN: the edges of the allowed pages. A fragment on an empty
    // document is still an empty document, a host in capitals is the same
    // host, and the Windows origin with a port of its own is no page of the
    // application.
    #[test]
    fn the_edges_of_the_application_pages() {
        assert_eq!(decide(&url("about:blank#x"), None), Navigation::Allow);
        assert_eq!(decide(&url("HTTP://TAURI.LOCALHOST/index.html"), None), Navigation::Allow);
        assert_eq!(
            decide(&url("https://tauri.localhost:8443/"), None),
            Navigation::Refuse { open_externally: true }
        );
    }

    // SNV-FR-GLBN: the refusal record names the window, the scheme, and
    // whether the address opens externally, and carries no part of the
    // address itself.
    #[test]
    fn the_refusal_record_carries_no_address() {
        let address = url("https://example.com/secret/path?token=abc123#frag");
        let fields = refusal_fields("main", &address, true);
        assert_eq!(fields.get("window"), Some(&serde_json::json!("main")));
        assert_eq!(fields.get("scheme"), Some(&serde_json::json!("https")));
        assert_eq!(fields.get("opens_externally"), Some(&serde_json::json!(true)));
        assert_eq!(fields.len(), 3);
        let text = serde_json::to_string(&fields).unwrap();
        for part in ["example.com", "secret", "token", "abc123", "frag"] {
            assert!(!text.contains(part), "{part} in {text}");
        }

        let file = url("file:///Users/someone/notes.md");
        let fields = refusal_fields("settings", &file, false);
        assert_eq!(fields.get("opens_externally"), Some(&serde_json::json!(false)));
        assert!(!serde_json::to_string(&fields).unwrap().contains("someone"));
    }
}
