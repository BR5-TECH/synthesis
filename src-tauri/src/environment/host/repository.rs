//! The folder of a clone (RNV-FR-CLON).

/// The name of the folder that a URL gives.
pub fn name_of(url: &str) -> Option<String> {
    let url = url.trim().trim_end_matches('/');
    let last = url.rsplit(['/', ':']).next()?;
    let name = last.strip_suffix(".git").unwrap_or(last);
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.');
    let good = !name.is_empty() && !name.starts_with(['.', '-']) && name.chars().all(plain);
    good.then(|| name.to_string())
}

/// The host and the path that a URL names, in one form for SSH and HTTPS.
fn place_of(url: &str) -> String {
    let url = url.trim().trim_end_matches('/');
    let (rest, is_url) = match url.split_once("://") {
        Some((_, rest)) => (rest, true),
        None => (url, false),
    };
    let start = rest.split('/').next().unwrap_or_default();
    let rest = &rest[start.rfind('@').map_or(0, |at| at + 1)..];
    // `host:path` of SSH, and `host:port/path` of a URL.
    let (host, path) = match (is_url, rest.split_once(if is_url { '/' } else { ':' })) {
        (_, Some((host, path))) => (host.split(':').next().unwrap_or(host), path),
        (_, None) => ("", rest),
    };
    let path = path.trim_start_matches('/');
    format!("{host}/{}", path.strip_suffix(".git").unwrap_or(path)).to_lowercase()
}

/// RNV-FR-XGPE: whether two URLs name one repository.
pub fn is_same(one: &str, other: &str) -> bool {
    place_of(one) == place_of(other)
}

#[cfg(test)]
mod tests {
    use super::*;

    // RNV-FR-CLON: the folder has the name of the repository, and no URL can
    // name a place outside the chosen folder or an option of git.
    #[test]
    fn a_url_names_one_folder() {
        for (url, name) in [
            ("https://github.com/acme/widgets.git", Some("widgets")),
            ("git@github.com:acme/widgets", Some("widgets")),
            ("https://github.com/acme/widgets/", Some("widgets")),
            ("https://github.com/acme/..", None),
            ("https://github.com/acme/-x", None),
            ("https://github.com/acme/a b", None),
            ("", None),
        ] {
            assert_eq!(name_of(url).as_deref(), name, "{url}");
        }
    }

    // RNV-FR-XGPE.
    #[test]
    fn two_urls_can_name_one_repository() {
        let own = "https://github.com/acme/widgets.git";
        for (url, same) in [
            ("https://token@github.com/Acme/Widgets/", true),
            ("git@github.com:acme/widgets.git", true),
            ("ssh://git@github.com:22/acme/widgets", true),
            ("https://github.com/acme/widgets-2", false),
            ("https://example.com/acme/widgets", false),
            ("/srv/github.com/acme/widgets", false),
        ] {
            assert_eq!(is_same(own, url), same, "{url}");
        }
    }
}
