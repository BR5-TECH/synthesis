//! The two settings of assisted work (PSS-FR-WQKD,
//! `AWK-assisted-work.md` AWK-FR-BHTR): whether the maintainer agent works, and
//! how many attempts one pull request gets.

use super::{load_project_config_from, ProjectConfig};

/// PSS-FR-WQKD: the key of the switch in `project.toml`.
pub const ASSISTED_WORK_KEY: &str = "assistedWork";
/// PSS-FR-WQKD: the key of the attempt limit.
pub const ASSIST_ATTEMPTS_KEY: &str = "assistAttempts";

pub const MIN_ATTEMPTS: i64 = 1;
pub const MAX_ATTEMPTS: i64 = 10;
pub const DEFAULT_ATTEMPTS: i64 = 3;

/// PSS-FR-WQKD: the refusal of a limit outside its bounds.
pub const ERR_ASSIST_ATTEMPTS_INVALID: &str = "assist_attempts_invalid";

pub(super) fn accepts(attempts: i64) -> bool {
    (MIN_ATTEMPTS..=MAX_ATTEMPTS).contains(&attempts)
}

/// Always `Some` on read: `Some(None)` is unset, which is off.
pub(super) fn read_enabled(table: &toml::value::Table) -> Option<Option<bool>> {
    Some(table.get(ASSISTED_WORK_KEY).and_then(toml::Value::as_bool))
}

/// Always `Some` on read. A value outside its bounds reads as unset.
pub(super) fn read_attempts(table: &toml::value::Table) -> Option<Option<i64>> {
    Some(table.get(ASSIST_ATTEMPTS_KEY).and_then(toml::Value::as_integer).filter(|v| accepts(*v)))
}

/// Refuse a payload with a limit that is not valid, before anything is written.
pub(super) fn validate(config: &ProjectConfig) -> Result<(), String> {
    match config.assist_attempts {
        Some(Some(attempts)) if !accepts(attempts) => Err(ERR_ASSIST_ATTEMPTS_INVALID.to_string()),
        _ => Ok(()),
    }
}

/// An absent key says nothing, `null` clears, a value stores.
pub(super) fn write_into(table: &mut toml::value::Table, config: &ProjectConfig) {
    let entries = [
        (ASSISTED_WORK_KEY, config.assisted_work.map(|v| v.map(toml::Value::Boolean))),
        (ASSIST_ATTEMPTS_KEY, config.assist_attempts.map(|v| v.map(toml::Value::Integer))),
    ];
    for (key, value) in entries {
        match value {
            None => {}
            Some(None) => {
                table.remove(key);
            }
            Some(Some(value)) => {
                table.insert(key.to_string(), value);
            }
        }
    }
}

/// The settings as the watch reads them, each unset value replaced by its
/// default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AssistSettings {
    pub enabled: bool,
    pub attempts: u32,
}

impl Default for AssistSettings {
    fn default() -> Self {
        Self { enabled: false, attempts: DEFAULT_ATTEMPTS as u32 }
    }
}

impl AssistSettings {
    /// Read from the committed project, with no cache.
    pub fn try_read(root: &crate::fs::RootFs) -> Result<Self, String> {
        let config = load_project_config_from(root)?;
        let defaults = Self::default();
        Ok(Self {
            enabled: config.assisted_work.flatten().unwrap_or(defaults.enabled),
            attempts: config.assist_attempts.flatten().map_or(defaults.attempts, |v| v as u32),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // PSS-FR-WQKD, AWK-FR-BHTR: unset is off with 3 attempts, a value outside
    // 1 to 10 reads as unset and is refused on write, and a write changes only
    // what it names.
    #[test]
    fn the_two_settings_read_write_and_refuse_as_specified() {
        let mut table: toml::value::Table =
            toml::from_str("assistedWork = true\nassistAttempts = 11\n").unwrap();
        assert_eq!(read_enabled(&table), Some(Some(true)));
        assert_eq!(read_attempts(&table), Some(None));
        assert_eq!(AssistSettings::default(), AssistSettings { enabled: false, attempts: 3 });
        for (attempts, valid) in [(0, false), (1, true), (10, true), (11, false)] {
            let config =
                ProjectConfig { assist_attempts: Some(Some(attempts)), ..Default::default() };
            let refused = validate(&config).err();
            assert_eq!(refused.is_none(), valid, "{attempts}");
        }

        write_into(&mut table, &ProjectConfig { assisted_work: Some(None), ..Default::default() });
        assert!(!table.contains_key(ASSISTED_WORK_KEY));
        assert!(table.contains_key(ASSIST_ATTEMPTS_KEY), "an unnamed setting stays");
    }
}
