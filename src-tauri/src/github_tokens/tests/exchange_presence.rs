//! The token presence of the git branch exchange preflight (GSU-FR-DWFQ,
//! GBX-FR-LXZE).

use super::*;

// GSU-FR-DWFQ / GBX-FR-LXZE: a token resolves for the remote's host only
// when the project resolves one for that host and the vault holds its secret.
#[test]
fn a_token_is_present_only_for_its_host_and_with_its_secret() {
    let h = harness(FakeVerifier::rejecting());
    assert!(!project_token_present(&h.store, &h.tokens, "/repo", "github.com"));

    h.store.save_github_token_registry(vec![record("t1", "Work")]).unwrap();
    assert!(!project_token_present(&h.store, &h.tokens, "/repo", "github.com"));
    h.secrets.set("t1", "ghp_example_not_real").unwrap();
    assert!(project_token_present(&h.store, &h.tokens, "/repo", "github.com"));
    assert!(!project_token_present(&h.store, &h.tokens, "/repo", "company.ghe.com"));

    h.secrets.forget("t1");
    assert!(!project_token_present(&h.store, &h.tokens, "/repo", "github.com"));
}
