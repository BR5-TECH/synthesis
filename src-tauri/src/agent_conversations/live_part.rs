//! The two parts of an input (AGC-FR-FRAZ), and the marks at their ends
//! (CVL-FR-39, CVL-FR-XBGQ, CVL-FR-TUBB).
//!
//! The **durable part** ends with `current_comment`. The next turn of the same
//! conversation presents it again, byte for byte. The **live part** follows it and
//! holds what each turn reads anew: the state of the discussion, the state of the
//! Factory, the topics, and the memory. A replay never holds it.

use super::turn_memory::{TAG_MEMORY, TAG_RECENT_WORK, TAG_TOPICS};
use super::*;

/// AGC-FR-FRAZ: the place of a section in the live part.
fn rank(tag: &str) -> u8 {
    match tag {
        TAG_DISCUSSION_STATE => 1,
        factory_context::TAG_FACTORY_CONTEXT | project_context::TAG_PROJECT_CONTEXT => 2,
        TAG_TOPICS => 3,
        TAG_MEMORY => 4,
        TAG_RECENT_WORK => 5,
        _ => 6,
    }
}

/// How many sections of `input` are its durable part. An input with no current
/// comment, as an estimate has, ends its durable part with the history.
pub(super) fn durable_sections(input: &[InputSection]) -> usize {
    let at = |tag: &str| input.iter().position(|s| s.tag == tag).map(|at| at + 1);
    at(TAG_CURRENT_COMMENT).or_else(|| at(TAG_DISCUSSION_HISTORY)).unwrap_or(input.len())
}

/// AGC-FR-FRAZ: put `section` in the live part of `input`, in its order. A section
/// of the same tag is replaced.
pub(super) fn place_live(input: &mut Vec<InputSection>, section: InputSection) {
    let from = durable_sections(input);
    if let Some(held) = input[from..].iter_mut().find(|s| s.tag == section.tag) {
        *held = section;
        return;
    }
    let own = rank(&section.tag);
    let after = input[from..].iter().take_while(|s| rank(&s.tag) <= own).count();
    input.insert(from + after, section);
}

/// One place where a message is split, as the text of its block up to there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Cut {
    pub at: String,
    /// Whether a cache mark stands there. A split with no mark keeps the blocks of
    /// a message the same as in the turn that wrote them.
    pub marked: bool,
}

/// The cuts of the user messages of one call, in the order of the messages.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct CacheMarks(pub Vec<Vec<Cut>>);

/// The text parts of the message of `sections`, with the renderer of the input.
fn text_parts(sections: &[InputSection], with_images: bool) -> Vec<String> {
    let message = match with_images.then(|| multimodal_message_of(sections)).flatten() {
        Some(message) => message,
        None => return vec![render_sections(sections)],
    };
    let rig::completion::Message::User { content } = message else { return Vec::new() };
    let text = |part: rig::completion::message::UserContent| match part {
        rig::completion::message::UserContent::Text(text) => Some(text.text),
        _ => None,
    };
    content.into_iter().filter_map(text).collect()
}

/// How the client of a call holds the text of a message with pictures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BlockText {
    /// Each text part is a block.
    Apart,
    /// The text parts are one text, with a line break between them.
    Joined,
}

/// The message that holds the durable part of `request` alone.
pub(super) fn durable_message(
    request: &AgentRequest,
    with_images: bool,
) -> rig::completion::Message {
    let durable = &request.input[..durable_sections(&request.input)];
    with_images
        .then(|| multimodal_message_of(durable))
        .flatten()
        .unwrap_or_else(|| rig::completion::Message::user(render_sections(durable)))
}

pub(super) fn holds_image(message: Option<&rig::completion::Message>) -> bool {
    use rig::completion::message::UserContent;
    matches!(message, Some(rig::completion::Message::User { content })
        if content.iter().any(|part| matches!(part, UserContent::Image(_))))
}

/// CVL-FR-39, CVL-FR-XBGQ: the cuts of the call that presents `exchange` for
/// `request`. The first message is split after the sections before the history, the
/// last replayed opening is marked at its end, and the input at the end of its
/// durable part.
pub(super) fn cache_marks(
    request: &AgentRequest,
    exchange: &[rig::completion::Message],
    blocks: BlockText,
) -> CacheMarks {
    let end = |sections: &[InputSection], with_images: bool| {
        let parts = text_parts(sections, with_images);
        match blocks {
            BlockText::Apart => parts.last().cloned().unwrap_or_default(),
            BlockText::Joined => parts.join("\n"),
        }
    };
    let head = request.stable_head_sections;
    let replays = request.replay.len();
    let mut out = Vec::new();
    for (index, block) in request.replay.iter().enumerate() {
        let images = input_has_images(&block.opening) && holds_image(exchange.first());
        let mut cuts = Vec::new();
        if index == 0 && head > 0 && head < block.opening.len() {
            cuts.push(Cut { at: end(&block.opening[..head], images), marked: false });
        }
        if index + 1 == replays {
            cuts.push(Cut { at: end(&block.opening, images), marked: true });
        }
        if !cuts.is_empty() {
            out.push(cuts);
        }
    }
    let images = holds_image(exchange.get(opening_of(request)));
    let durable = durable_sections(&request.input);
    let mut cuts = Vec::new();
    if replays == 0 && head > 0 && head < durable {
        cuts.push(Cut { at: end(&request.input[..head], images), marked: true });
    }
    if durable > 0 {
        cuts.push(Cut { at: end(&request.input[..durable], images), marked: true });
    }
    out.push(cuts);
    out.iter_mut().for_each(|cuts| cuts.retain(|cut| !cut.at.is_empty()));
    out.retain(|cuts| !cuts.is_empty());
    CacheMarks(out)
}

/// Split `text` at the cuts that it opens with, and take them from `cuts`. The
/// parts together are `text`, and no part is empty.
pub(super) fn split_at_cuts(text: &str, cuts: &mut Vec<Cut>) -> Vec<(String, bool)> {
    let mut here: Vec<Cut> = Vec::new();
    cuts.retain(|cut| {
        let holds = text.starts_with(&cut.at);
        if holds {
            here.push(cut.clone());
        }
        !holds
    });
    here.sort_by_key(|cut| cut.at.len());
    let mut parts = Vec::new();
    let mut from = 0;
    for cut in here {
        if cut.at.len() > from {
            parts.push((text[from..cut.at.len()].to_string(), cut.marked));
            from = cut.at.len();
        }
    }
    if from < text.len() {
        parts.push((text[from..].to_string(), false));
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tagged(tag: &str) -> InputSection {
        InputSection { tag: tag.into(), body: format!("body of {tag}"), ..Default::default() }
    }

    fn input(tags: &[&str]) -> Vec<InputSection> {
        tags.iter().map(|tag| tagged(tag)).collect()
    }

    // AGC-FR-FRAZ: the sections of the live part have one order, whatever the order
    // in which they arrive, and a section of the same tag is replaced.
    #[test]
    fn the_live_part_has_one_order() {
        let mut sections = input(&["artifact", TAG_DISCUSSION_HISTORY, TAG_CURRENT_COMMENT]);
        for tag in [TAG_RECENT_WORK, "meta_brief", TAG_TOPICS, "factory_context", TAG_MEMORY] {
            place_live(&mut sections, tagged(tag));
        }
        place_live(&mut sections, tagged(TAG_DISCUSSION_STATE));
        place_live(&mut sections, InputSection { body: "new".into(), ..tagged(TAG_MEMORY) });
        let tags: Vec<&str> = sections.iter().map(|s| s.tag.as_str()).collect();
        let live = ["discussion_state", "factory_context", "topics", "memory", "recent_work"];
        assert_eq!(tags[..3], ["artifact", TAG_DISCUSSION_HISTORY, TAG_CURRENT_COMMENT]);
        assert_eq!(tags[3..8], live);
        assert_eq!(tags[8..], ["meta_brief"]);
        assert_eq!(sections[6].body, "new");
        assert_eq!(durable_sections(&sections), 3);
    }

    fn block(tags: &[&str]) -> ReplayBlock {
        ReplayBlock { opening: input(tags), ..Default::default() }
    }

    // CVL-FR-39, CVL-FR-XBGQ: the marks of a first turn, of a second one, and of a
    // third one. With the prompt and the moving end there are never more than four.
    #[test]
    fn a_call_is_marked_at_the_end_of_its_durable_parts() {
        let first = ["artifact", TAG_DISCUSSION_HISTORY, TAG_CURRENT_COMMENT];
        let next = [TAG_DISCUSSION_HISTORY, TAG_CURRENT_COMMENT];
        let live = [TAG_DISCUSSION_HISTORY, TAG_CURRENT_COMMENT, TAG_MEMORY];
        let whole = [&first[..], &[TAG_MEMORY]].concat();
        let render = |tags: &[&str]| render_sections(&input(tags));
        let cut = |tags: &[&str], marked: bool| Cut { at: render(tags), marked };
        let rows = [
            (vec![], whole.as_slice(), vec![vec![cut(&first[..1], true), cut(&first, true)]]),
            (
                vec![block(&first)],
                live.as_slice(),
                vec![vec![cut(&first[..1], false), cut(&first, true)], vec![cut(&next, true)]],
            ),
            (
                vec![block(&first), block(&next)],
                live.as_slice(),
                vec![vec![cut(&first[..1], false)], vec![cut(&next, true)], vec![cut(&next, true)]],
            ),
        ];
        for (replay, tags, expected) in rows {
            let request = AgentRequest {
                input: input(tags),
                replay,
                stable_head_sections: 1,
                ..Default::default()
            };
            let exchange = opening_exchange(&request, false);
            for blocks in [BlockText::Apart, BlockText::Joined] {
                let marks = cache_marks(&request, &exchange, blocks);
                assert_eq!(marks.0, expected);
                let marked = marks.0.iter().flatten().filter(|cut| cut.marked).count();
                assert!(marked <= 2, "{marked}");
            }
        }
    }

    // CVL-FR-39: the parts of a split text are the text, and none is empty.
    #[test]
    fn a_split_text_stays_the_same_text() {
        let cut = |at: &str, marked| Cut { at: at.into(), marked };
        let mut cuts = vec![cut("one two", true), cut("one", false), cut("other", true)];
        let parts = split_at_cuts("one two three", &mut cuts);
        let expected = [("one", false), (" two", true), (" three", false)];
        assert_eq!(parts, expected.map(|(text, marked)| (text.to_string(), marked)));
        assert_eq!(cuts, vec![cut("other", true)], "a cut of another text stays");
        assert_eq!(split_at_cuts("one", &mut vec![cut("one", true)]), [("one".to_string(), true)]);
        assert_eq!(split_at_cuts("x", &mut Vec::new()), [("x".to_string(), false)]);
    }
}
