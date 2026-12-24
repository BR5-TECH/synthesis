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
}
