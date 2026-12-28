//! CFR-FR-GLYD: the join of a text by its passages. A passage is a run of lines
//! that one side changed against the version before. Pure.

/// A run of lines, by the position of the first one and the count.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Span {
    pub start: usize,
    pub len: usize,
}

impl Span {
    fn end(self) -> usize {
        self.start + self.len
    }

    /// Whether two runs share a line. An empty run is an insertion, and it also
    /// meets a run that starts or ends at its place.
    fn meets(self, other: Span) -> bool {
        if self.len == 0 || other.len == 0 {
            self.start <= other.end() && other.start <= self.end()
        } else {
            self.start < other.end() && other.start < self.end()
        }
    }
}

/// Lines `old` of one text became lines `new` of another one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Change {
    old: Span,
    new: Span,
}

/// Two texts for one passage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Passage {
    /// Where the passage stands in the joined text.
    pub place: Span,
    pub before: String,
    pub here: String,
    pub there: String,
}

/// The joined text and the passages with two versions.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Joined {
    pub text: String,
    pub passages: Vec<Passage>,
}

fn lines(text: &str) -> Vec<&str> {
    text.split_inclusive('\n').collect()
}

/// The runs of lines that differ, in their order.
fn changes(old: &str, new: &str) -> Vec<Change> {
    let mut options = git2::DiffOptions::new();
    options.context_lines(0).interhunk_lines(0).force_text(true);
    let patch =
        git2::Patch::from_buffers(old.as_bytes(), None, new.as_bytes(), None, Some(&mut options));
    let Ok(patch) = patch else {
        return vec![Change {
            old: Span { start: 0, len: lines(old).len() },
            new: Span { start: 0, len: lines(new).len() },
        }];
    };
    // Git counts from 1, and gives an empty run the number of the line before it.
    let span = |start: u32, len: u32| Span {
        start: if len == 0 { start as usize } else { (start as usize).saturating_sub(1) },
        len: len as usize,
    };
    (0..patch.num_hunks())
        .filter_map(|at| patch.hunk(at).ok())
        .map(|(hunk, _)| Change {
            old: span(hunk.old_start(), hunk.old_lines()),
            new: span(hunk.new_start(), hunk.new_lines()),
        })
        .collect()
}

/// The lines of the new text that stand for the lines `run` of the old one, where
/// `inside` holds the changes that `run` covers.
fn counterpart(run: Span, all: &[Change], inside: &[Change]) -> Span {
    let (Some(first), Some(last)) = (inside.first(), inside.last()) else {
        let above = all.iter().filter(|c| c.old.end() <= run.start);
        let moved: isize = above.map(|c| c.new.len as isize - c.old.len as isize).sum();
        return Span { start: (run.start as isize + moved).max(0) as usize, len: run.len };
    };
    let start = first.new.start.saturating_sub(first.old.start - run.start);
    let end = last.new.end() + (run.end() - last.old.end());
    Span { start, len: end.saturating_sub(start) }
}

/// CFR-FR-GLYD: join two texts that come from `before`.
/// A passage with two versions takes the one of `there`.
pub fn join(before: &str, here: &str, there: &str) -> Joined {
    let (base, ours, theirs) = (lines(before), lines(here), lines(there));
    let (mine, others) = (changes(before, here), changes(before, there));
    let (mut a, mut b, mut at) = (0, 0, 0);
    let mut out: Vec<&str> = Vec::new();
    let mut passages = Vec::new();
    while a < mine.len() || b < others.len() {
        // The next group: a change, and each one that meets it.
        let (first_a, first_b) = (a, b);
        let take_mine =
            b >= others.len() || (a < mine.len() && mine[a].old.start <= others[b].old.start);
        let mut run = if take_mine { mine[a].old } else { others[b].old };
        if take_mine {
            a += 1;
        } else {
            b += 1;
        }
        loop {
            let next = if a < mine.len() && run.meets(mine[a].old) && b > first_b {
                a += 1;
                mine[a - 1].old
            } else if b < others.len() && run.meets(others[b].old) {
                b += 1;
                others[b - 1].old
            } else {
                break;
            };
            let end = run.end().max(next.end());
            run.start = run.start.min(next.start);
            run.len = end - run.start;
        }
        out.extend(&base[at..run.start]);
        at = run.end();
        let (inside_a, inside_b) = (&mine[first_a..a], &others[first_b..b]);
        let of = |side: &[&str], all: &[Change], inside: &[Change]| {
            let span = counterpart(run, all, inside);
            side[span.start..span.end().min(side.len())].concat()
        };
        let (h, t) = (of(&ours, &mine, inside_a), of(&theirs, &others, inside_b));
        let start = lines(&out.concat()).len();
        if inside_b.is_empty() || h == t {
            out.extend(lines_of(&ours, run, &mine, inside_a));
        } else if inside_a.is_empty() {
            out.extend(lines_of(&theirs, run, &others, inside_b));
        } else {
            let kept = lines_of(&theirs, run, &others, inside_b);
            passages.push(Passage {
                place: Span { start, len: kept.len() },
                before: base[run.start..run.end()].concat(),
                here: h,
                there: t,
            });
            out.extend(kept);
        }
    }
    out.extend(&base[at..]);
    Joined { text: out.concat(), passages }
}

fn lines_of<'a>(side: &[&'a str], run: Span, all: &[Change], inside: &[Change]) -> Vec<&'a str> {
    let span = counterpart(run, all, inside);
    side[span.start..span.end().min(side.len())].to_vec()
}

/// CFR-FR-IERM: where the lines `place` of `then` stand in `now`. A passage that
/// somebody changed since then gives the changed lines.
pub fn find(then: &str, place: Span, now: &str) -> Span {
    let all = changes(then, now);
    // Lines that somebody added above or below the passage are no part of it.
    let covers = |c: &Change| {
        let beside = c.old.len == 0 && (c.old.start == place.start || c.old.start == place.end());
        c.old.meets(place) && (place.len == 0 || !beside) && (c.old.len == 0 || place.len > 0)
    };
    let inside: Vec<Change> = all.iter().copied().filter(covers).collect();
    let mut run = place;
    for change in &inside {
        let end = run.end().max(change.old.end());
        run.start = run.start.min(change.old.start);
        run.len = end - run.start;
    }
    counterpart(run, &all, &inside)
}

/// The text of some lines.
pub fn slice(text: &str, place: Span) -> String {
    let all = lines(text);
    let start = place.start.min(all.len());
    all[start..place.end().min(all.len())].concat()
}

/// The text with other lines at `place`. A passage keeps its line end.
pub fn replace(text: &str, place: Span, with: &str) -> String {
    let all = lines(text);
    let start = place.start.min(all.len());
    let end = place.end().min(all.len());
    let mut with = with.to_string();
    let old = all[start..end].concat();
    if !with.is_empty() && !with.ends_with('\n') && (end < all.len() || old.ends_with('\n')) {
        with.push('\n');
    }
    [all[..start].concat(), with, all[end..].concat()].concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    const BEFORE: &str = "# T\n\nA\n\nB\n\nC\n";

    // CFR-FR-GLYD: what fits is in the result, and nothing else is asked.
    #[test]
    fn passages_that_do_not_overlap_join() {
        for (case, before, here, there, joined) in [
            (
                "two passages",
                BEFORE,
                "# T\n\nA2\n\nB\n\nC\n",
                "# T\n\nA\n\nB\n\nC2\n",
                "# T\n\nA2\n\nB\n\nC2\n",
            ),
            ("neighboring lines", "a\nb\nc\n", "a2\nb\nc\n", "a\nb2\nc\n", "a2\nb2\nc\n"),
            ("one side", BEFORE, BEFORE, "# T\n\nB\n\nC\n", "# T\n\nB\n\nC\n"),
            (
                "the same change",
                BEFORE,
                "# T\n\nX\n\nB\n\nC\n",
                "# T\n\nX\n\nB\n\nC\n",
                "# T\n\nX\n\nB\n\nC\n",
            ),
            ("added at both ends", "m\n", "a\nm\n", "m\nz\n", "a\nm\nz\n"),
            ("no line end", "a\n\nb", "a2\n\nb", "a\n\nb2", "a2\n\nb2"),
            (
                "removed here, changed far away",
                BEFORE,
                "# T\n\nB\n\nC\n",
                "# T\n\nA\n\nB\n\nC2\n",
                "# T\n\nB\n\nC2\n",
            ),
        ] {
            let result = join(before, here, there);
            assert_eq!((result.text.as_str(), result.passages.len()), (joined, 0), "{case}");
        }
    }

    // CFR-FR-FLBQ: a passage with two versions keeps the one of the remote, and the
    // other one can take its place.
    #[test]
    fn a_passage_with_two_versions_is_a_conflict() {
        for (case, before, here, there, texts) in [
            (
                "changed",
                BEFORE,
                "# T\n\nA1\n\nB\n\nC\n",
                "# T\n\nA2\n\nB\n\nC\n",
                ("A\n", "A1\n", "A2\n"),
            ),
            ("inserted at one place", "a\nb\n", "a\nx\nb\n", "a\ny\nb\n", ("", "x\n", "y\n")),
            (
                "removed and changed",
                BEFORE,
                "# T\n\nA\n\n\nC\n",
                "# T\n\nA\n\nB2\n\nC\n",
                ("B\n", "", "B2\n"),
            ),
            (
                "one long, two short",
                "a\nb\nc\nd\n",
                "A\nB\nC\nd\n",
                "a2\nb\nc2\nd\n",
                ("a\nb\nc\n", "A\nB\nC\n", "a2\nb\nc2\n"),
            ),
            ("no text before", "", "mine\n", "theirs\n", ("", "mine\n", "theirs\n")),
        ] {
            let result = join(before, here, there);
            let [passage] = &result.passages[..] else { panic!("{case}: {result:?}") };
            let found = (passage.before.as_str(), passage.here.as_str(), passage.there.as_str());
            assert_eq!(found, texts, "{case}");
            assert_eq!(slice(&result.text, passage.place), passage.there, "{case}");
            assert_eq!(replace(&result.text, passage.place, &passage.here), here, "{case}");
        }
    }

    // CFR-FR-GLYD: a conflict in one place, and changes of both sides around it.
    #[test]
    fn the_rest_of_the_text_joins_around_a_conflict() {
        let here = "# T2\n\nA1\n\nB\n\nC\n";
        let there = "# T\n\nA2\n\nB\n\nC\n\nD\n";
        let result = join(BEFORE, here, there);
        assert_eq!(result.text, "# T2\n\nA2\n\nB\n\nC\n\nD\n");
        assert_eq!(slice(&result.text, result.passages[0].place), "A2\n");
    }

    // CFR-FR-IERM, CFR-FR-QECI: the passage is found again after other edits.
    #[test]
    fn a_passage_is_found_in_a_text_that_changed() {
        let then = "# T\n\nA2\n\nB\n";
        let place = Span { start: 2, len: 1 };
        for (case, now, found) in [
            ("no change", then, "A2\n"),
            ("lines added above", "# T\n\nnew\n\nA2\n\nB\n", "A2\n"),
            ("lines removed above", "A2\n\nB\n", "A2\n"),
            ("changed below", "# T\n\nA2\n\nB3\n", "A2\n"),
            ("the passage changed", "# T\n\nA9\n\nB\n", "A9\n"),
            ("the passage is gone", "# T\n\n\nB\n", ""),
        ] {
            let at = find(then, place, now);
            assert_eq!(slice(now, at), found, "{case}");
        }
        assert_eq!(replace("a\nb\n", Span { start: 0, len: 1 }, "x"), "x\nb\n");
    }

    // CFR-FR-GLYD: Git joins fewer texts than this module, and where it joins one the
    // result is the same. A change of one side alone is always the result.
    #[test]
    fn the_join_agrees_with_git_where_git_has_an_answer() {
        let mut seed = 7_u32;
        let mut next = |below: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) % below
        };
        let mut agreed = 0;
        for _ in 0..1500 {
            let before: Vec<String> = (0..next(9)).map(|_| format!("{}\n", next(5))).collect();
            let mut side = || {
                let mut lines = before.clone();
                for _ in 0..next(4) {
                    let at = next(lines.len() as u32 + 1) as usize;
                    match next(3) {
                        0 => lines.insert(at, format!("{}\n", next(5) + 5)),
                        1 if at < lines.len() => drop(lines.remove(at)),
                        _ if at < lines.len() => lines[at] = format!("{}\n", next(5) + 5),
                        _ => {}
                    }
                }
                lines.concat() + "end\n"
            };
            let (here, there) = (side(), side());
            // Git gives no text for an empty result, so each text has a last line.
            let before = before.concat() + "end\n";
            assert_eq!(join(&before, &here, &before).text, here, "{before:?}");
            assert_eq!(join(&before, &before, &there).text, there, "{before:?}");
            assert_eq!(join(&before, &here, &here).text, here, "{before:?}");
            let joined = join(&before, &here, &there);
            let mut inputs = [&before, &here, &there].map(|text| {
                let mut input = git2::MergeFileInput::new();
                input.content(text.as_bytes());
                input
            });
            let [a, o, t] = &mut inputs;
            let git = git2::merge_file(a, o, t, None).unwrap();
            if git.is_automergeable() {
                agreed += 1;
                let text = String::from_utf8(git.content().to_vec()).unwrap();
                assert_eq!(joined.passages, [], "{before:?} {here:?} {there:?}");
                assert_eq!(joined.text, text, "{before:?} {here:?} {there:?}");
            }
        }
        assert!(agreed > 100, "{agreed}");
    }
}
