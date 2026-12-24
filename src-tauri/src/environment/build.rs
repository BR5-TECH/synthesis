//! The build of this program (RNC-FR-BLDI, RNB-FR-BLID).

/// Two programs work together only where this is the same.
pub const BUILD_ID: &str = env!("SYNTHESIS_BUILD_ID");

/// The time of the last commit, in Unix seconds.
pub fn build_time() -> u64 {
    env!("SYNTHESIS_BUILD_TIME").parse().unwrap_or(0)
}

/// What a laptop does with a service of another build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    Same,
    /// RNC-FR-UPDT: the laptop replaces the service.
    Replace,
    /// RNC-FR-OLDL: the laptop is the older one.
    LaptopTooOld,
}

/// Two builds with the same time are two states of one working copy, so the
/// laptop, which the author just started, counts as the newer one.
pub fn fit(laptop: (&str, u64), service: (&str, u64)) -> Fit {
    if laptop.0 == service.0 {
        Fit::Same
    } else if service.1 > laptop.1 {
        Fit::LaptopTooOld
    } else {
        Fit::Replace
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // RNC-FR-BLDI, RNC-FR-UPDT, RNC-FR-OLDL.
    #[test]
    fn a_service_only_moves_to_a_newer_build() {
        for (laptop, service, expected) in [
            (("a", 5), ("a", 9), Fit::Same),
            (("b", 9), ("a", 5), Fit::Replace),
            (("b", 5), ("a", 5), Fit::Replace),
            (("b", 5), ("a", 9), Fit::LaptopTooOld),
        ] {
            assert_eq!(fit(laptop, service), expected, "{laptop:?} {service:?}");
        }
        assert_eq!(BUILD_ID.len(), 32);
    }
}
