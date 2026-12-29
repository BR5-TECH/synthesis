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

/// GRB-FR-VMUW, AIC-FR-ZTTQ: a stream update that needs a turn is refused with
/// the cause where its reconciliation agent has no image, and where the machine
/// has no verified Docker. No branch moves. An update that Git settles asks no
/// agent.
#[test]
fn an_update_is_refused_when_its_reconciliation_agent_cannot_start() {
    use crate::streams::{StreamUpdateState, StreamUpdateStrategy};
    let fx = Fixture::new();
    fx.allow_claude_and_register_codex();
    fx.set_stage("semantic_rebase", "codex");
    assert_eq!(crate::graduation::image_preflight(&fx.app), Ok(()), "a run needs no such agent");

    let update = |name: &str, conflicting: bool| {
        let stream = fx.stream(name);
        let file = format!("{name}.txt");
        if conflicting {
            let worktree = std::path::Path::new(&stream.worktree_path);
            std::fs::write(worktree.join(&file), "stream\n").expect("a stream file");
            change_runs::commit_all(worktree, "stream edit");
        }
        std::fs::write(fx.root().join(&file), "base\n").expect("a base file");
        change_runs::commit_all(&fx.root(), "base edit");
        let tip = |branch: &str| {
            let repo = fx.repo();
            let found = repo.find_branch(branch, git2::BranchType::Local).expect("a branch");
            found.get().target().expect("a tip").to_string()
        };
        let before = (tip(&stream.branch), tip(&stream.base_branch));
        let started = crate::streams::update_work_stream_with(
            &fx.app,
            &stream.id,
            StreamUpdateStrategy::MergeSource,
            tip(&stream.base_branch),
            crate::streams::scripted_update_start(Arc::new(
                crate::graduation::driver::ProjectAgents,
            )),
        );
        started.expect("the update started");
        let record = crate::streams::get_work_stream_update(
            fx.app.clone(),
            stream.id.clone(),
            Default::default(),
        )
        .expect("a known stream")
        .expect("an update record");
        let unmoved = before == (tip(&stream.branch), tip(&stream.base_branch));
        (record.state, record.failure, unmoved)
    };

    assert_eq!(update("settled", false), (StreamUpdateState::Updated, String::new(), false));
    assert_eq!(
        update("no-image", true),
        (StreamUpdateState::Failed, ERR_VENDOR_IMAGE_UNCONFIGURED.to_string(), true)
    );

    fx.commit_codex_image();
    let store = fx.app.state::<crate::global_settings::GlobalSettingsStore>();
    store.save_docker_backend(&Default::default()).expect("an unverified backend");
    assert_eq!(
        update("no-docker", true),
        (StreamUpdateState::Failed, ERR_DOCKER_BACKEND_UNVERIFIED.to_string(), true)
    );
}

/// REX-FR-ZRCG, REX-FR-SHIP: a start needs no Docker on this computer where one
/// executor of the pool builds its image. A shipped image comes from this
/// computer.
#[test]
fn only_a_remote_build_starts_with_no_docker_here() {
    use crate::project_settings::executor_pool::{
        write_executor_pool_to, ExecutorPool, ImageDelivery, PoolMember,
    };
    let fx = Fixture::new();
    fx.allow_execution();
    // A backend that was never verified.
    let store = fx.app.state::<crate::global_settings::GlobalSettingsStore>();
    store.save_docker_backend(&Default::default()).expect("a backend");
    let access = fx.app.state::<crate::fs::FsAccessState>().get().expect("an instance");
    let root = crate::fs::RootFs::new(fx.root(), access);
    let refused = Err(ERR_DOCKER_BACKEND_UNVERIFIED.to_string());
    let here = PoolMember::default;
    let away = || PoolMember::provider("box");

    for (executors, image_delivery, expected) in [
        (vec![here()], ImageDelivery::Build, refused.clone()),
        (vec![away()], ImageDelivery::Ship, refused.clone()),
        (vec![away()], ImageDelivery::Build, Ok(())),
        (vec![here(), away()], ImageDelivery::Build, Ok(())),
        // The project has no Dockerfile.
        (vec![away()], ImageDelivery::Auto, refused.clone()),
        (vec![here(), away()], ImageDelivery::Auto, refused.clone()),
    ] {
        let pool = ExecutorPool { executors, image_delivery };
        write_executor_pool_to(&root, &pool).expect("a pool");

        let answered = crate::graduation::image_preflight(&fx.app);

        assert_eq!(answered, expected, "{pool:?}");
    }

    // The machine builds the image of a project with a Dockerfile.
    let config = fx.root().join(".synthesis/project.toml");
    let images = std::fs::read_to_string(&config).unwrap_or_default();
    let table = images.parse::<toml::Table>().expect("the project settings");
    let mut table = table;
    for vendor in ["claude_code", "codex"] {
        let entry = table
            .entry("dockerImages")
            .or_insert_with(|| toml::Value::Table(Default::default()))
            .as_table_mut()
            .and_then(|images| images.get_mut(vendor))
            .and_then(toml::Value::as_table_mut);
        if let Some(entry) = entry {
            entry.insert("dockerfile".to_string(), "Dockerfile".into());
        }
    }
    std::fs::write(&config, table.to_string()).expect("a Dockerfile entry");
    assert_eq!(crate::graduation::image_preflight(&fx.app), Ok(()));
}
