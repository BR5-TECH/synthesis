use super::*;

/// EAC-FR-CNAK: a text inside the bound is kept whole. A longer one keeps its
/// start and its end, says that it was cut, and is cut between characters.
#[test]
fn a_long_text_keeps_its_start_and_its_end() {
    assert_eq!(CutText::of("short"), CutText { text: "short".into(), cut: false });
    let whole = "x".repeat(LIMIT_DETAIL_TEXT);
    assert!(!CutText::of(&whole).cut, "the bound itself is not cut");

    let long = format!("first {} last", "é".repeat(LIMIT_DETAIL_TEXT));
    let cut = CutText::of(&long);
    assert!(cut.cut);
    assert!(cut.text.starts_with("first é") && cut.text.ends_with("é last"));
    assert!(cut.text.len() <= LIMIT_DETAIL_TEXT + "\n[…]\n".len());
}

/// EAC-FR-BAQS: a message names its text only where the summary does not hold
/// all of it, and keeps its line breaks.
#[test]
fn a_message_keeps_the_text_that_its_summary_does_not_hold() {
    assert_eq!(ActivityPart::message("Reading the spec.\n").text, None);
    let two = ActivityPart::message("First.\n\nSecond.");
    assert_eq!(
        (two.summary.as_str(), two.text.as_deref()),
        ("First. Second.", Some("First.\n\nSecond."))
    );

    let long = ActivityPart::message(&"a".repeat(LIMIT_MESSAGE_TEXT + 1)).text.expect("a text");
    assert_eq!(long.chars().count(), LIMIT_MESSAGE_TEXT);
    assert!(long.ends_with('…'));
}

/// CCP-FR-TVTX: only a change of directory before a command is left out.
#[test]
fn a_change_of_directory_before_a_command_is_left_out() {
    for (command, shown) in [
        ("cd /work/tree && cargo test", "cargo test"),
        ("  cd /work/tree; cargo test", "cargo test"),
        ("cd /work/tree\ncargo test", "cargo test"),
        ("cd \"/work && tree\" && cargo test", "cargo test"),
        ("cd src && cd ui && ls", "cd ui && ls"),
        ("cd /work/tree", "cd /work/tree"),
        ("cd /work/tree && ", "cd /work/tree && "),
        ("cd /work || exit 1", "cd /work || exit 1"),
        ("cd \"/open", "cd \"/open"),
        ("cdk deploy", "cdk deploy"),
        ("cargo test && cd x", "cargo test && cd x"),
    ] {
        assert_eq!(without_leading_cd(command), shown, "{command}");
    }
}

/// CCP-FR-QEMZ: a replacement shows the lines both texts share as context.
#[test]
fn a_replacement_shows_what_changed_between_shared_lines() {
    let patch = CallPatch::replacing("a\nb\nc", "a\nB\nB2\nc").expect("a patch");
    let read: Vec<_> = patch.lines.iter().map(|l| (l.kind, l.text.as_str())).collect();
    use PatchLineKind::*;
    assert_eq!(read, [(Context, "a"), (Del, "b"), (Add, "B"), (Add, "B2"), (Context, "c")]);
    assert_eq!(line_counts(&patch.lines), (2, 1));
    assert!(patch.lines.iter().all(|l| l.old.is_none() && l.new.is_none()));

    assert_eq!(CallPatch::replacing("same", "same"), None);
    // Repeated lines are counted once, from the start.
    let grown = CallPatch::replacing("x\nx", "x\nx\nx").expect("a patch");
    assert_eq!(line_counts(&grown.lines), (1, 0));
}

/// EAC-FR-CNAK: a patch is bounded too.
#[test]
fn a_long_patch_is_cut() {
    let patch = CallPatch::replacing("", &"line\n".repeat(5000)).expect("a patch");
    assert!(patch.cut && patch.lines.len() == 2000);
    let wide = |first: usize| {
        CallPatch::replacing("", &format!("{}\nend", "w".repeat(first))).expect("a patch")
    };
    assert!(!wide(LIMIT_DETAIL_TEXT - 10).cut);
    let short = wide(LIMIT_DETAIL_TEXT - 2);
    assert!(short.cut && short.lines.len() == 1, "it keeps its start");
    // One line over the bound is cut as a text is, and the patch is not empty.
    let line = wide(LIMIT_DETAIL_TEXT + 1);
    assert!(line.cut && line.lines.len() == 1 && line.lines[0].text.contains("[…]"));
}

/// EAC-FR-MMBY: a path of the working copy is relative, and a longer path that
/// holds the same characters is another path.
#[test]
fn a_path_of_the_working_copy_is_relative() {
    for (text, shown) in [
        ("/workspace/src/a.rs", "src/a.rs"),
        ("diff /workspace/a /workspace/b", "diff a b"),
        ("cat \"/workspace/a b\"", "cat \"a b\""),
        ("ls --dir=/workspace/src", "ls --dir=src"),
        ("ls /workspace", "ls ."),
        ("ls /workspace/ && pwd", "ls ./ && pwd"),
        ("/workspace", "."),
        ("cat /home/u/workspace/a", "cat /home/u/workspace/a"),
        ("ls packages/workspace/src", "ls packages/workspace/src"),
        ("ls /workspace2/a /workspace.bak", "ls /workspace2/a /workspace.bak"),
        ("ls $HOME/workspace/a", "ls $HOME/workspace/a"),
        ("", ""),
    ] {
        assert_eq!(relative_to(text, "/workspace"), shown, "{text}");
        assert_eq!(relative_to(text, "/workspace/"), shown, "{text}");
    }
    assert_eq!(relative_to("/a", "/"), "/a", "the root is no working copy");
}
