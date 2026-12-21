//! FOR-FR-KNKB, FOR-FR-TFKN: the agent profiles that a run of a Factory item
//! uses in place of the project stage integration.
//!
//! The implementation profile overrides the `work` stage, and the review
//! profile the `review` stage (`AIC-agentic-integrations.md` AIC-FR-HOCA). A
//! role with no profile is not named, so its stage takes the project stage
//! override, and the project integration after it.

use std::collections::BTreeMap;

use tauri::{AppHandle, Runtime};

use crate::graduation::GraduationRun;
use crate::logging::{log_warn, Domain, BUFFER};

use super::model::ItemProfiles;
use super::store::{home, load};

/// FOR-FR-KNKB: the stage overrides that `profiles` name.
pub fn overrides_of(profiles: &ItemProfiles) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    if let Some(profile) = profiles.implementation.as_ref() {
        out.insert("work".to_string(), profile.clone());
    }
    if let Some(profile) = profiles.review.as_ref() {
        out.insert("review".to_string(), profile.clone());
    }
    out
}

/// FOR-FR-TFKN: the stage overrides that the item of `run` stores now. A run
/// of no item names none. `None` where the Factory state cannot be read, so
/// the caller reads it again at its next dispatch.
pub fn stage_overrides_of<R: Runtime>(
    app: &AppHandle<R>,
    run: &GraduationRun,
) -> Option<BTreeMap<String, String>> {
    let state = match home(app).and_then(|h| load(&h)) {
        Ok(state) => state,
        Err(error) => {
            log_warn(
                app,
                &BUFFER,
                &[Domain::Backend],
                "factory read no item profiles for a run",
                crate::log_fields! { "run_id" => run.id.clone(), "code" => error.code },
            );
            return None;
        }
    };
    let Some(item_id) = crate::factory::spend::turn::item_of_run(&state, run) else {
        return Some(BTreeMap::new());
    };
    Some(overrides_of(&state.profiles_of(&item_id)))
}

#[cfg(test)]
mod tests {
    use super::*;

    // FOR-FR-KNKB, FOR-FR-TFKN: the implementation profile names the `work`
    // stage, the review profile the `review` stage, and an unset role names
    // no stage.
    #[test]
    fn the_profiles_name_their_stages() {
        let both = ItemProfiles {
            implementation: Some("codex".into()),
            review: Some("protocol:b1".into()),
        };
        let map = overrides_of(&both);
        assert_eq!(map.get("work").map(String::as_str), Some("codex"));
        assert_eq!(map.get("review").map(String::as_str), Some("protocol:b1"));
        let review = ItemProfiles { implementation: None, review: Some("claude_code".into()) };
        assert_eq!(overrides_of(&review).keys().collect::<Vec<_>>(), vec!["review"]);
        assert!(overrides_of(&ItemProfiles::default()).is_empty());
    }
}
