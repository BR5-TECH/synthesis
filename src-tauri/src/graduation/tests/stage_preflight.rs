//! The image preflight checks every vendor a run's stages resolve to
//! (GSU-FR-GLVQ, AIC-FR-ZTTQ).

use super::*;

fn codex_record() -> crate::agentic::AgenticRecord {
    crate::agentic::AgenticRecord {
        vendor: "codex".into(),
        binary_path: Some("/opt/agents/codex".into()),
        path_origin: crate::agentic::PathOrigin::Detected,
        ..crate::agentic::AgenticRecord::default()
    }
}

impl Fixture {
    /// Claude Code verified, active and with its image committed, as
    /// `allow_execution` leaves it, plus a verified Codex with no image.
    fn allow_claude_and_register_codex(&self) {
        self.allow_execution();
        let store = self.app.state::<crate::global_settings::GlobalSettingsStore>();
        let (mut records, active) = store.load_agentic_registry().expect("a registry");
        records.push(codex_record());
        store.save_agentic_registry(records, active).expect("a registry");
    }

    fn commit_codex_image(&self) {
        let access = self.app.state::<crate::fs::FsAccessState>().get().expect("an instance");
        let root = crate::fs::RootFs::new(self.root(), access);
        crate::project_settings::save_project_vendor_image_to(
            &root,
            "codex",
            &crate::project_settings::images::ProjectVendorImage {
                image_name: "acme/codex-agent".into(),
                tag: Some("latest".into()),
                dockerfile: None,
                build_context: None,
            },
        )
        .expect("an image");
    }

    fn set_stage(&self, stage: &str, vendor: &str) {
        let store = self.app.state::<crate::global_settings::GlobalSettingsStore>();
        let key = super::super::queue::project_key(&self.app);
        store.save_agentic_stage_override(&key, stage, Some(vendor)).expect("a stage override");
    }
}

/// GSU-FR-GLVQ, AIC-FR-ZTTQ: a stage that runs on a vendor with no committed
/// image refuses the start, and committing that image lets the start pass.
#[test]
fn a_stage_vendor_without_an_image_refuses_the_start() {
    let fx = Fixture::new();
    fx.allow_claude_and_register_codex();
    assert_eq!(crate::graduation::image_preflight(&fx.app), Ok(()), "one vendor, one image");

    for stage in ["work", "review"] {
        let fx = Fixture::new();
        fx.allow_claude_and_register_codex();
        fx.set_stage(stage, "codex");
        assert_eq!(
            crate::graduation::image_preflight(&fx.app),
            Err(ERR_VENDOR_IMAGE_UNCONFIGURED.to_string()),
            "{stage}: Codex runs that stage and has no image",
        );
        fx.commit_codex_image();
        assert_eq!(crate::graduation::image_preflight(&fx.app), Ok(()), "{stage}");
    }
}
