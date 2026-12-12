//! The UTF-8 locale of a terminal process (TRS-FR-UIKT).
//!
//! An application that the Finder starts has no `LANG`, `LC_CTYPE` or
//! `LC_ALL`. A program in the C locale shows text with special characters
//! wrongly, so a terminal process gets a UTF-8 `LANG` in that case.

use std::sync::OnceLock;

/// The locale where the system locale is not installed, on macOS.
const MACOS_FALLBACK: &str = "en_US.UTF-8";
/// The locale on Linux, which every C library has.
const LINUX_LOCALE: &str = "C.UTF-8";

/// Whether a locale value names the UTF-8 character set.
fn names_utf8(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    lower.contains("utf-8") || lower.contains("utf8")
}

/// TRS-FR-UIKT: the `LANG` that a terminal process gets, or `None` where the
/// application environment names a UTF-8 locale already. A non-UTF-8
/// `LC_ALL` or `LC_CTYPE` that the user set stays, and it wins over `LANG`. `system` gives the
/// macOS locale identifier, for example `en_GB@rg=gbzzzz`, and `installed`
/// tells whether a locale with that name is on the system.
pub fn utf8_lang(
    var: impl Fn(&str) -> Option<String>,
    macos: bool,
    system: impl FnOnce() -> Option<String>,
    installed: impl Fn(&str) -> bool,
) -> Option<String> {
    let has_utf8 = ["LC_ALL", "LC_CTYPE", "LANG"]
        .iter()
        .any(|name| var(name).is_some_and(|value| names_utf8(&value)));
    if has_utf8 {
        return None;
    }
    if !macos {
        return Some(LINUX_LOCALE.to_string());
    }
    let candidate = system()
        .map(|id| id.split('@').next().unwrap_or_default().trim().to_string())
        .filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
        .map(|id| format!("{id}.UTF-8"))
        .filter(|name| installed(name));
    Some(candidate.unwrap_or_else(|| MACOS_FALLBACK.to_string()))
}

/// The identifier of the current macOS locale.
#[cfg(target_os = "macos")]
fn system_locale() -> Option<String> {
    let locale = objc2_foundation::NSLocale::currentLocale();
    Some(locale.localeIdentifier().to_string())
}

#[cfg(not(target_os = "macos"))]
fn system_locale() -> Option<String> {
    None
}

/// TRS-FR-UIKT: the `LANG` of this application process, read once.
pub fn terminal_lang() -> Option<String> {
    static LANG: OnceLock<Option<String>> = OnceLock::new();
    LANG.get_or_init(|| {
        utf8_lang(
            |name| std::env::var(name).ok(),
            cfg!(target_os = "macos"),
            system_locale,
            |name| crate::fs::probe_exists(&std::path::Path::new("/usr/share/locale").join(name)),
        )
    })
    .clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> =
            pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        move |name| map.get(name).cloned()
    }

    // TRS-FR-UIKT: a UTF-8 locale in any of the three variables needs no LANG.
    #[test]
    fn a_utf8_locale_needs_no_lang() {
        for name in ["LC_ALL", "LC_CTYPE", "LANG"] {
            let found = utf8_lang(env(&[(name, "de_DE.utf8")]), true, || None, |_| true);
            assert_eq!(found, None, "{name}");
        }
    }

    // TRS-FR-UIKT: on macOS, the system locale with `.UTF-8` where it is installed.
    #[test]
    fn macos_uses_the_installed_system_locale() {
        let lang =
            utf8_lang(env(&[]), true, || Some("en_GB@rg=gbzzzz".into()), |n| n == "en_GB.UTF-8");
        assert_eq!(lang.as_deref(), Some("en_GB.UTF-8"));
    }

    // TRS-FR-UIKT: on macOS, `en_US.UTF-8` where the system locale is not
    // installed, unknown, or not a plain name.
    #[test]
    fn macos_falls_back_to_en_us() {
        let missing = utf8_lang(env(&[("LANG", "C")]), true, || Some("xx_YY".into()), |_| false);
        assert_eq!(missing.as_deref(), Some("en_US.UTF-8"));
        let unknown = utf8_lang(env(&[]), true, || None, |_| true);
        assert_eq!(unknown.as_deref(), Some("en_US.UTF-8"));
        let odd = utf8_lang(env(&[]), true, || Some("../x".into()), |_| true);
        assert_eq!(odd.as_deref(), Some("en_US.UTF-8"));
    }

    // TRS-FR-UIKT: on Linux, `C.UTF-8`.
    #[test]
    fn linux_uses_c_utf8() {
        let lang = utf8_lang(env(&[("LANG", "POSIX")]), false, || None, |_| false);
        assert_eq!(lang.as_deref(), Some("C.UTF-8"));
    }
}
