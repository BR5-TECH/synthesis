//! The tests that set a file mode. A `tests.rs` file can use `std::fs`, because
//! `FsAccess` has no operation that sets a mode (FSA-FR-19).
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;

use super::convert::NOT_WRITTEN;
use super::convert_apply::{apply_impl, preview_impl};
use super::tests_convert::{corrected, HLD, SPECIFICATION};
use crate::delivery::github::tests::fake::Harness;
use crate::logging::BUFFER;
/// HLC-FR-CGTA: a specification that cannot be written keeps each feature ID
/// that it holds in the HLD, and the result names them.
#[test]
fn an_id_that_a_failed_write_holds_is_reported() {
    let h = Harness::new();
    h.write("docs/HLD.md", HLD);
    h.write("specifications/core/EXP-export.md", SPECIFICATION);
    let folder = h.root().path().join("specifications/core");
    let mode = |mode| std::fs::set_permissions(&folder, PermissionsExt::from_mode(mode)).unwrap();
    let app = h.handle();
    let preview = preview_impl(&app, &BUFFER, &corrected()).unwrap();

    mode(0o555);
    let result = apply_impl(&app, &BUFFER, &corrected(), &[], &preview.basis);
    mode(0o755);
    let result = result.unwrap();

    assert_eq!(result.failures[0].target, "specifications/core/EXP-export.md");
    let reasons: Vec<(&str, &str)> =
        result.unconverted.iter().map(|u| (u.id.as_str(), u.reason)).collect();
    assert_eq!(reasons, [("FA-1", NOT_WRITTEN), ("FA-3", NOT_WRITTEN)]);
    let text = h.root().read_text("docs/HLD.md").unwrap();
    assert!(text.contains("**FA-1 Export.**") && text.contains("**FA-3 Sharing.**"), "{text}");
}
