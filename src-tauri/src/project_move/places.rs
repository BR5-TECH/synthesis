//! The paths of a record, in a form that no computer owns (PMV-FR-WVFH).
//!
//! `hide` puts a neutral name in place of the folder of the project, of the
//! working copies, and of the application data. `show` puts the folders of this
//! computer back. A text that only mentions a path stays as it is.

use std::path::Path;

const PROJECT: &str = "synthesis-place://project";
const COPIES: &str = "synthesis-place://copies";
const DATA: &str = "synthesis-place://data";

pub struct Places {
    /// The folders of this computer and their names, the longest first, because
    /// one can be in another one.
    folders: Vec<(String, &'static str)>,
}

fn plain(path: &Path) -> String {
    crate::repository_store::normalize_identity(path)
}

impl Places {
    pub fn new(project: &Path, copies: &Path, data: &Path) -> Self {
        let mut folders = Vec::new();
        for (path, name) in [(project, PROJECT), (copies, COPIES), (data, DATA)] {
            // A record holds the path as it was entered, or with its links resolved.
            let entered = path.to_string_lossy().replace('\\', "/");
            for folder in [plain(path), entered.trim_end_matches('/').to_string()] {
                if !folders.iter().any(|(known, _)| *known == folder) {
                    folders.push((folder, name));
                }
            }
        }
        folders.sort_by_key(|(folder, _)| std::cmp::Reverse(folder.len()));
        Self { folders }
    }

    pub fn hide(&self, text: &str) -> Option<String> {
        let slashed = text.replace('\\', "/");
        self.folders.iter().find_map(|(folder, name)| {
            let rest = slashed.strip_prefix(folder.as_str())?;
            is_path_end(rest).then(|| format!("{name}{rest}"))
        })
    }

    pub fn show(&self, text: &str) -> Option<String> {
        [PROJECT, COPIES, DATA].iter().find_map(|name| {
            let rest = text.strip_prefix(name)?;
            // The normalised form is the first one of each name with that length.
            let folder = self.folder_of(name)?;
            is_path_end(rest).then(|| format!("{folder}{rest}"))
        })
    }

    fn folder_of(&self, name: &str) -> Option<&str> {
        self.folders.iter().find(|(_, known)| *known == name).map(|(folder, _)| folder.as_str())
    }

    /// Rewrite each text of a record. A record that has no path of these places
    /// stays byte for byte.
    pub fn rewrite(&self, name: &str, bytes: &[u8], to: To) -> Vec<u8> {
        let change = |text: &str| match to {
            To::Neutral => self.hide(text),
            To::Here => self.show(text),
        };
        let Ok(text) = std::str::from_utf8(bytes) else { return bytes.to_vec() };
        let changed = if name.ends_with(".toml") {
            toml::from_str::<toml::Value>(text).ok().and_then(|mut value| {
                in_toml(&mut value, &change).then(|| toml::to_string(&value).ok()).flatten()
            })
        } else if name.ends_with(".json") {
            serde_json::from_str::<serde_json::Value>(text).ok().and_then(|mut value| {
                in_json(&mut value, &change)
                    .then(|| serde_json::to_string_pretty(&value).ok())
                    .flatten()
            })
        } else {
            None
        };
        changed.map_or_else(|| bytes.to_vec(), String::into_bytes)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum To {
    Neutral,
    Here,
}

/// Whether a text is a place of a neutral record.
pub fn is_neutral(text: &str) -> bool {
    text.starts_with("synthesis-place://")
}

/// Whether it is in the working copy of a stream.
pub fn is_copy(text: &str) -> bool {
    text.starts_with(COPIES)
}

fn is_path_end(rest: &str) -> bool {
    rest.is_empty() || rest.starts_with('/')
}

fn in_text(text: &mut String, change: &dyn Fn(&str) -> Option<String>) -> bool {
    change(text).map(|new| *text = new).is_some()
}

fn in_toml(value: &mut toml::Value, change: &dyn Fn(&str) -> Option<String>) -> bool {
    match value {
        toml::Value::String(text) => in_text(text, change),
        toml::Value::Array(items) => {
            items.iter_mut().fold(false, |any, item| in_toml(item, change) | any)
        }
        toml::Value::Table(fields) => {
            let mut any = false;
            let names: Vec<String> = fields.keys().cloned().collect();
            for name in names {
                if let Some(new) = change(&name) {
                    if let Some(held) = fields.remove(&name) {
                        fields.insert(new, held);
                        any = true;
                    }
                }
            }
            fields.iter_mut().fold(any, |any, (_, field)| in_toml(field, change) | any)
        }
        _ => false,
    }
}

pub(super) fn in_json(
    value: &mut serde_json::Value,
    change: &dyn Fn(&str) -> Option<String>,
) -> bool {
    use serde_json::Value;
    match value {
        Value::String(text) => in_text(text, change),
        Value::Array(items) => {
            items.iter_mut().fold(false, |any, item| in_json(item, change) | any)
        }
        Value::Object(fields) => {
            let mut any = false;
            let names: Vec<String> = fields.keys().cloned().collect();
            for name in names {
                if let Some(new) = change(&name) {
                    if let Some(held) = fields.remove(&name) {
                        fields.insert(new, held);
                        any = true;
                    }
                }
            }
            fields.iter_mut().fold(any, |any, (_, field)| in_json(field, change) | any)
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn laptop() -> Places {
        Places::new(
            Path::new("/Users/a/dev/shop"),
            Path::new("/Users/a/.synthesis"),
            Path::new("/Users/a/Library/Application Support/synthesis"),
        )
    }

    fn host() -> Places {
        Places::new(
            Path::new("/home/b/shop"),
            Path::new("/home/b/.synthesis-host/.synthesis"),
            Path::new("/home/b/.synthesis-host/data"),
        )
    }

    // PMV-FR-WVFH: a path of the source is the same place on the destination, and
    // a text that is no such path stays.
    #[test]
    fn a_path_goes_to_the_same_place_on_the_other_computer() {
        for (there, here) in [
            ("/Users/a/dev/shop", "/home/b/shop"),
            ("/Users/a/dev/shop/src/a.rs", "/home/b/shop/src/a.rs"),
            ("/Users/a/.synthesis/w/w1", "/home/b/.synthesis-host/.synthesis/w/w1"),
            ("/Users/a/dev/shop-two", "/Users/a/dev/shop-two"),
            ("see /Users/a/dev/shop", "see /Users/a/dev/shop"),
            ("", ""),
        ] {
            let neutral = laptop().hide(there).unwrap_or_else(|| there.to_string());
            assert_eq!(host().show(&neutral).unwrap_or(neutral), here, "{there}");
        }
    }

    // PMV-FR-WVFH, PMV-FR-HYBO: a record reads the same in its neutral form on
    // both sides, and a log keeps its text.
    #[test]
    fn a_record_has_one_neutral_form() {
        let record = "id = \"w1\"\nprojectKey = \"/Users/a/dev/shop\"\n\n[target]\npath = \"/Users/a/.synthesis/w/w1\"\n";
        let neutral = laptop().rewrite("w1.toml", record.as_bytes(), To::Neutral);
        let here = host().rewrite("w1.toml", &neutral, To::Here);
        assert!(String::from_utf8_lossy(&here).contains("\"/home/b/shop\""));
        assert_eq!(host().rewrite("w1.toml", &here, To::Neutral), neutral);

        let json = br#"{"/Users/a/dev/shop":{"at":["/Users/a/dev/shop/x"]}}"#;
        let neutral = laptop().rewrite("a.json", json, To::Neutral);
        let here = host().rewrite("a.json", &neutral, To::Here);
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&here).unwrap(),
            serde_json::json!({ "/home/b/shop": { "at": ["/home/b/shop/x"] } })
        );
        for (name, text) in [("a.jsonl", json.as_slice()), ("a.toml", b"x = 1 # note\n")] {
            assert_eq!(laptop().rewrite(name, text, To::Neutral), text, "{name}");
        }
    }
}
