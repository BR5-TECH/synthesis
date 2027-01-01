//! The text of the linked HLD parts in the prompt of a run
//! (`GSU-graduation-start.md` GSU-FR-MVCA, `HLI-hld-index.md` HLI-FR-ICDR,
//! HLI-FR-RIGY).

use serde_json::json;

use super::*;
use crate::delivery::settings::{DeliverySettings, DeliverySourceChoice};

const HLD: &str = "\
## Views

- **Export.** The user takes a view. See #7.
  - TF-1 It shall be fast.
- **Replay.** The user sees a run.
";

/// The section that names `Export`, with the part inside it one time.
const SECTION: &str = "## Linked HLD parts\n\n### Export (docs/HLD.md)\n\n\
    - **Export.** The user takes a view. See #7.\n  - TF-1 It shall be fast.\n";

// GSU-FR-MVCA, HLI-FR-ICDR, HLI-FR-RIGY: the captured prompt ends with the text
// of the linked parts and its checksum is the one of that text. A plan that
// cannot be read adds nothing and stops no start.
#[test]
fn a_run_captures_the_text_of_the_linked_hld_parts() {
    let fx = Fixture::new();
    fx.allow_execution();
    fx.app.state::<GraduationState>().set_loop_enabled(false);
    // A task holds one run, so each case has a task of its own.
    let tasks = ["named", "inside", "large", "unreadable"].map(|name| fx.task(name));
    let root = fx.root();
    std::fs::create_dir_all(root.join("docs")).unwrap();
    // A part larger than the limit of the section, before the part `Export`.
    let large = format!("- **Large.** {}\n- **Export.**", "x".repeat(60_000));
    std::fs::write(root.join("docs/HLD.md"), HLD.replace("- **Export.**", &large)).unwrap();
    let left_out = SECTION.replacen(
        "### Export",
        "### Large (docs/HLD.md)\n\nThe text of this part does not fit in this prompt. \
         Read it in `docs/HLD.md`.\n\n### Export",
        1,
    );
    let access = fx.app.state::<crate::fs::FsAccessState>().get().expect("an instance");
    let settings =
        DeliverySettings { source: DeliverySourceChoice::plan(), ..DeliverySettings::default() };
    let root_fs = crate::fs::RootFs::new(root.clone(), access);
    crate::project_settings::save_delivery_settings_to(&root_fs, &settings).unwrap();
    let plan = |items: serde_json::Value| {
        json!({ "version": 3, "name": "Plan", "items": items }).to_string()
    };
    let cases = [
        (
            "a task under a feature that the HLD alone names",
            plan(json!([
                { "id": "issue-7", "kind": "feature", "name": "F" },
                { "id": "t1", "kind": "task", "name": "T", "parentId": "issue-7",
                    "draftId": tasks[0] }
            ])),
            Some(SECTION),
        ),
        (
            "a part inside another linked part",
            plan(json!([{ "id": "t1", "kind": "task", "name": "T", "draftId": tasks[1],
                "hld": ["TF-1", "Export"] }])),
            Some(SECTION),
        ),
        (
            "a part larger than the limit is named, and the parts after it follow",
            plan(json!([{ "id": "t1", "kind": "task", "name": "T", "draftId": tasks[2],
                "hld": ["Large", "Export"] }])),
            Some(left_out.as_str()),
        ),
        ("a plan that cannot be read", "{ \"version\": 2 }".to_string(), None),
    ];
    for ((case, body, section), task) in cases.into_iter().zip(&tasks) {
        std::fs::write(root.join(".synthesis/plan.flow"), body).unwrap();
        fx.commit_all(case);
        let text = crate::tasks::read_task_prompt(&root_fs, task).unwrap().content;
        let input = fx.start_direct(task).expect(case).input;
        let expected = match section {
            Some(section) => format!("{}\n\n{section}", text.trim_end()),
            None => text,
        };
        assert_eq!(input.prompt, expected, "{case}");
        assert_eq!(
            input.prompt_checksum,
            crate::fs::sha256_bytes(input.prompt.as_bytes()),
            "{case}"
        );
    }
}
