//! The executors that are set aside (EXP-FR-ASID).

use std::sync::atomic::Ordering;

use super::world::{record, world, CLOCK, MINUTE};
use crate::compute::registry::{ProviderKind, ProviderRecord};
use crate::compute::set_aside::AsideKind;
use crate::compute::{ComputeError, ERR_CAPACITY, ERR_IMAGE_MISSING, ERR_SSH_UNREACHABLE};

fn failed(code: &'static str) -> ComputeError {
    ComputeError::new(code, "It failed.")
}

// EXP-FR-ASID, EXP-FR-DOWN, EXP-FR-REFS: which failure sets a provider aside,
// for which project, and what ends it.
#[tokio::test]
async fn a_provider_that_fails_is_set_aside_until_it_can_serve() {
    let world = world();
    let vendor = record();
    let host = ProviderRecord {
        id: "box".to_string(),
        kind: ProviderKind::Ssh,
        host: "box.example".to_string(),
        host_fingerprint: Some("SHA256:box".to_string()),
        ..Default::default()
    };
    world.manager.registry.secrets.set("box", "key").unwrap();
    let providers = [vendor.clone(), host.clone()];
    let aside = &world.manager.aside;
    let now = || CLOCK.load(Ordering::SeqCst);

    // A refusal is of one project, and no try of the application ends it.
    aside.note(&host, "/a", &failed(ERR_IMAGE_MISSING), 1, now());
    assert_eq!(aside.of("box", "/a").map(|s| s.kind), Some(AsideKind::Refused));
    assert_eq!(aside.of("box", "/b"), None);
    assert!(!world.manager.retry_set_aside(&providers).await);
    aside.forget_refusals("/b");
    assert!(aside.of("box", "/a").is_some());
    aside.forget_refusals("/a");
    assert_eq!(aside.of("box", "/a"), None);
    // EXP-FR-HFLB, EXP-FR-OVDN: only an act that removes the cause is a correction,
    // and the next refusal ends it.
    assert!(!aside.is_corrected("box", "/a"));
    for (of_project, other_too) in [(None, true), (Some("/a"), false)] {
        aside.note(&host, "/a", &failed(ERR_IMAGE_MISSING), 1, now());
        assert!(!aside.is_corrected("box", "/a"));
        aside.correct("box", of_project);
        assert!(aside.is_corrected("box", "/a"));
        assert_eq!(aside.is_corrected("box", "/b"), other_too);
    }

    // A host that does not answer is tried at each pass, for every project.
    aside.note(&host, "/a", &failed(ERR_SSH_UNREACHABLE), 1, now());
    world.connector.refusals.store(1, Ordering::SeqCst);
    assert!(!world.manager.retry_set_aside(&providers).await, "it does not answer");
    assert_eq!(aside.of("box", "/b").map(|s| s.kind), Some(AsideKind::NoAnswer));
    assert!(world.manager.retry_set_aside(&providers).await, "it answers");
    assert_eq!(aside.of("box", "/b"), None);

    // A run that stops there again and again is tried less often, and a vendor
    // with no capacity rests for five minutes.
    for (provider, code, tries, rest) in
        [(&host, ERR_SSH_UNREACHABLE, 3, 2 * MINUTE), (&vendor, ERR_CAPACITY, 1, 5 * MINUTE)]
    {
        aside.note(provider, "/a", &failed(code), tries, now() + 1 - rest);
        assert!(!world.manager.retry_set_aside(&providers).await, "{code}: too early");
        aside.note(provider, "/a", &failed(code), tries, now() - rest);
        assert!(world.manager.retry_set_aside(&providers).await, "{code}");
    }
}
