//! When a project rests long enough to close (RNV-FR-REST).

use std::collections::HashMap;

pub const REST_MS: u64 = 12 * 60 * 60_000;

/// Since when each open project has no work and no laptop.
#[derive(Default)]
pub struct Rested(HashMap<String, u64>);

impl Rested {
    /// The projects whose rest is over at `now`. An active one starts again.
    pub fn over(
        &mut self,
        now: u64,
        open: &[String],
        active: impl Fn(&str) -> bool,
    ) -> Vec<String> {
        self.0.retain(|project, _| open.contains(project));
        let mut over = Vec::new();
        for project in open {
            if active(project) {
                self.0.remove(project);
                continue;
            }
            let since = *self.0.entry(project.clone()).or_insert(now);
            if now.saturating_sub(since) >= REST_MS {
                over.push(project.clone());
            }
        }
        over
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // RNV-FR-REST: 12 hours with no work and no laptop, without a break.
    #[test]
    fn a_project_rests_twelve_hours_without_a_break() {
        let open = ["a".to_string(), "b".to_string()];
        let mut rested = Rested::default();
        for (now, active, expected) in [
            (0, "", vec![]),
            (REST_MS - 1, "", vec![]),
            (REST_MS - 1, "b", vec![]),
            (REST_MS, "", vec!["a"]),
            (REST_MS, "a", vec![]),
            (2 * REST_MS - 1, "", vec![]),
            (2 * REST_MS, "", vec!["b"]),
            (3 * REST_MS, "", vec!["a", "b"]),
        ] {
            assert_eq!(rested.over(now, &open, |project| project == active), expected, "{now}");
        }
        // A project that closed and opened again starts from zero.
        rested.over(3 * REST_MS, &[], |_| false);
        assert_eq!(rested.over(3 * REST_MS, &open, |_| false), [""; 0]);
    }
}
