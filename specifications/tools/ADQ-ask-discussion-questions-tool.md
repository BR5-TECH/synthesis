# Ask discussion questions tool

**Spec code:** `ADQ`
**HLD:** DR-5

## Intent
The tool a discussion agent reaches for when several things are unsettled at once. A discussion is where material is decided rather than corrected, and an agent that has read a task usually finds two or three open points instead of one; asking them one at a time costs the author one round trip each and costs the agent the answers it needed together. This tool puts the whole set at once. One call records a **pending question set** against the discussion — an ordered list of up to ten questions, each carrying two or three proposed options, and each option a short **label** with a **description** of its pros, cons, and impact — and ends the agent's turn there. The set can also carry a **context**: a short text for all the questions, such as what a request touches, which the author reads with them. The set is not a comment: it is a durable record the author answers in a block above the discussion's composer, question by question, choosing one option for each or answering in their own words, and adding a note to a chosen option where they want one. Only when the author submits does the conversation gain lines, and it gains them as prose: one agent-authored question comment and one human-authored answer comment for each question, in the order the questions were asked. The label is what the author picks and what the conversation reads; the description is extra context for the decision, kept beside the question comment and never in the text a later agent turn reads. The set is persisted per discussion and survives an application restart, because the agent turn that asked does not — an author who closed the application mid-decision comes back to the questions rather than to nothing. Out of scope: an **open** question with no proposed options, which is `AUC-ask-user-comment-tool.md`'s and stays available; asking anything outside a discussion, since this tool is offered to discussion turns alone and to no anchored comment thread and no graduation turn; the graduation escalation, which is `ESU-escalate-to-user-tool.md`'s separate contract against a run and is unchanged by any of this; rendering the block, paging it, and collecting the answers, all of which are `../ui/DQA-discussion-question-answering.md`'s; delivering the answers, which is a fresh later turn the discussion's own routing dispatches; and waiting for the author, since the call returns as soon as the set is recorded and holds no timer, watcher, or open request.

## Contract surface
One tool, conforming to `TLC-tool-conventions.md` in full. It is attached to a **discussion** turn alone by `../ai/CVL-conversation-loop.md` (CVL-FR-08), and has no Tauri command, event, or frontend reach of its own. The durable record it creates and the operations that read, submit, and delete it are `../core/CMS-comments-storage.md`'s (CMS-FR-QLDW, CMS-FR-TXRB, CMS-FR-JWVH).

### The tool
`ask_discussion_questions` — a `rig` portable tool. It is **constructed per turn** (per TLC-FR-15), its constructor taking the discussion the turn belongs to and the agent participant that turn answers as, so the discussion it can record against is fixed before the model composes a single argument.

### The description
The fixed text the model reads (per TLC-FR-05):

> Put several questions to the author at once, when more than one thing about this discussion is unsettled and you can propose the likely answers to each. Ask up to ten, each with two or three options the author picks between. Give each option a short label of at most 7 words and 50 characters, and a description of at most 300 characters that says its pros, cons, and impact, so the author can decide. Where the author needs a fact for all the questions, for example what a request touches, or what the last answers changed, give it in `context`. Reach for it instead of guessing and instead of answering every reading in turn. Your questions are recorded against this discussion and your turn ends there — this call brings you no answer back, and you will be asked again later with every question and the author's chosen answers in front of you. Ask everything you are stuck on here: anything else you asked for in the same message is not carried out. Use it only where you can propose options; for one open question with no options to offer, use `ask_user_comment` instead. While a set already waits for the author's answers, do not call it: reply to the author's comment with a comment, and the set that waits stays. Write no `<spoken>` tag in any of these texts: a voice reads the question itself. It records against the discussion you were asked in and nowhere else, and it changes no file of the project.

### Arguments
```
AskDiscussionQuestionsArgs {
  context?: string,      // at most 2 KiB; one text for all the questions
  questions: [           // required; 1 to 10, in the order they are to be answered
    {
      question: string,  // required; one thing asked
      options: [         // required; 2 to 3 proposed answers, in order
        {
          label:       string, // required; at most 7 words and 50 characters
          description: string  // required; at most 300 characters
        }
      ]
    }
  ]
}
```

Their descriptions in the parameter schema (per TLC-FR-06):

- `context` — *"What the author must know for all the questions, at most 2 KiB of Markdown: what the request touches, with the names of the specifications and the plan items, or what the last answers changed and why you ask again. The author reads it above the questions. Leave it out when the questions say enough."*
- `questions` — *"Everything about this discussion you are stuck on, between one and ten entries, in the order you want them answered. Ask them all here: your turn ends on this call, so a thing you leave out is a thing you cannot ask about later."*
- `questions[].question` — *"One question, written as you would put it to a colleague. Ask one thing; a question with three parts comes back with one answer to whichever part they read last."*
- `questions[].options` — *"Two or three answers the author picks between. Every question needs them. Where you have none to propose, do not use this tool: ask that one question with `ask_user_comment` instead."*
- `questions[].options[].label` — *"The answer in a few words, at most 7 words and 50 characters. The author picks it, and the conversation records it. Put the detail in the description."*
- `questions[].options[].description` — *"What choosing this answer means, at most 300 characters: its pros, cons, trade-offs, and impact. It helps the author decide. Every option needs one."*

### Output
Data (per TLC-FR-08): `{ recorded: true }`. The turn ends on the call that recorded (per `../ai/CVL-conversation-loop.md` CVL-FR-15), so no further model call reads this value.

### The pending question set
The durable record one successful call creates. It is keyed by the discussion's own thread id, holds one set per discussion, and is what the author answers:

```
PendingQuestionSet {
  set_id,                  // opaque, unique within the project; the idempotency
                           //   identity of the submission transaction (ADQ-FR-YQTB)
  thread_id,               // the discussion this set belongs to; the record's key
  asked_by: Participant,   // the asking agent's full participant snapshot, agent kind
  asked_at,                // RFC 3339 UTC
  context?,                // the text for all the questions; absent where the
                           //   agent gave none (ADQ-FR-EXXW)
  questions: [
    {
      position,            // 1-based, stable, ascending; assigned by the application
      text,
      options: [ { position, value, description? } ]
                           // 2 to 3, 1-based, stable, ascending; value is the
                           //   label; description is absent on a set recorded
                           //   without one (ADQ-FR-RTDD)
    }
  ]
}
```

It carries **no** agent-turn id, no model exchange, no selected option, no note, and no presentation state. The participant snapshot is what the generated question comments are stamped with, after an application restart as before one (ADQ-FR-PZWD).

### The submitted answers
What the author sends back, one entry per recorded question, in the recorded order:

```
QuestionAnswer {
  question_position,       // the recorded position of the question this answers
  option_position?,        // the recorded position of the option chosen
  option_value?,           // that option's recorded value
  own_answer?,             // the author's own words, where no option was chosen
  note?                    // the author's addition to a chosen option, absent where none
}
```

### The comments a submission appends
Two comments per question, in the recorded question order, question first (ADQ-FR-MRSK). The **question** comment is agent-authored and carries the recorded question text, then the recorded label of each option as an ordered numbered Markdown list:

```
Should the ontology live in one spec or two?

1. One spec
2. Paired specs
```

The first question comment of a set with a context starts with that context, and then a blank line and the question text (ADQ-FR-YDMD):

```
This changes one rule of the ontology specification. No open task touches it.

Should the ontology live in one spec or two?

1. One spec
2. Paired specs
```

The question comment also carries the structured field `option_descriptions` (per `../core/CMS-comments-storage.md` CMS-FR-QAHZ): the recorded description of each option, in the recorded option order. The field is empty where the recorded question has an option with no description. It is not part of the body.

The **answer** comment is human-authored and carries one line, and a second paragraph where the note is non-blank:

```
**Selected option:** Paired specs

**Note:** keep the flow diagram in the ui one.
```

An answer the author wrote in their own words carries the other opening line and no note:

```
**Own answer:** three — one per layer and one for the join
```

Nothing else is added to either body: no closing line, no routing tag, no identifier, no description, and no machine-readable marker.

### Refusals
- **no open project** — the shared refusal of `TLC-tool-conventions.md`: kind `NotFound`, not retryable.
- **already pending** — kind `PermissionDenied`, **not** retryable: *"This discussion already has a question set waiting on the author, so nothing was recorded. Reply to the author's comment with a comment, with what you already have; asking again will not succeed."*
- **no questions** — kind `InvalidArgs`, retryable: names that between one and ten questions are accepted and how many were supplied.
- **too many questions** — kind `InvalidArgs`, retryable, on the same terms.
- **blank question** — kind `InvalidArgs`, retryable: names which question's text was blank and what it is for.
- **wrong number of options** — kind `InvalidArgs`, retryable: names which question carried how many, and that two or three are accepted.
- **blank option** — kind `InvalidArgs`, retryable: names which question's option label was blank.
- **blank description** — kind `InvalidArgs`, retryable: names which question has an option whose description is blank or missing, and that every option needs one.
- **label too many words** — kind `InvalidArgs`, retryable: names which question has an option label of more than 7 words, and that the detail goes in the description.
- **too long** — kind `InvalidArgs`, retryable: names which value exceeded which limit — a context above 2 KiB, a question above 2 KiB, a label above 50 characters, or a description above 300 characters.
- **conversation resolved** — kind `PermissionDenied`, not retryable: *"This conversation is resolved and takes no further contribution, so nothing was recorded and no answer is coming."*
- **could not record** — kind `Other`, retryable: *"The questions could not be recorded against this discussion."*

### Side effects
Declared in full (per TLC-FR-17). One successful call creates **exactly one** `PendingQuestionSet` for the discussion the turn belongs to, through `../core/CMS-comments-storage.md`'s reservation path (CMS-FR-QLDW). It **appends no comment**. Nothing else changes anywhere: no file of the project is created, modified, or deleted, no comment log gains a line, and no other store is mutated. A refused call records nothing.

## Functional requirements
 1. **ADQ-FR-KZNV** The tool exists as a `rig` portable tool named `ask_discussion_questions` and conforms to `TLC-tool-conventions.md` in full — its name, description, parameter schema, output shape, refusal shape, and logging are that spec's rules applied to this tool. It declares a side effect under TLC-FR-17, and that side effect is the contract surface's and nothing beyond it.
 2. **ADQ-FR-WBQL** Its `description()` returns the fixed text of the contract surface, compiled into the binary, and its `parameters()` returns the JSON Schema for the documented arguments with the documented parameter descriptions (per TLC-FR-05). Neither varies by discussion, by agent, or by project.
 3. **ADQ-FR-HTGC** The tool records against the discussion of the turn that holds it and accepts no argument naming a conversation, a thread, a target, or a participant. Its constructor binds it to that turn's origin and agent participant (per TLC-FR-15), so no argument a model composes can reach a conversation it was not asked in, and an instance outlives no turn.
 4. **ADQ-FR-LFDX** The tool is offered to turns on a discussion with no fragment target alone — an artifact, task, or note target (per `../ai/CVL-conversation-loop.md` CVL-FR-08). No turn on a fragment-targeted discussion and no graduation turn is attached it (per `TLC-tool-conventions.md` TLC-FR-24). Only this tool and the recording of a plan update (`../core/OPU-openspec-plan-updates.md` OPU-FR-VXVO) reserve a set.
 5. **ADQ-FR-PVXK** `questions` is required and holds 1 to 10 entries. Each entry's `question` is non-blank once trimmed, and its `options` holds 2 or 3 entries, each with a `label` and a `description` non-blank once trimmed. Any other count, blank text, or a missing description is a retryable `InvalidArgs` refusal naming the question at fault.
 5. **ADQ-FR-EXXW** `context` is optional Markdown text for all the questions of the set. The set holds it trimmed. A blank or an absent `context` leaves the set with none, and refuses nothing. Its topic tag is taken out as the tag of a question is (per `../core/TPL-conversation-topics.md` TPL-FR-WSFI).
 5. **ADQ-FR-UGZQ** The tool takes every complete `<spoken>` tag, with its text, out of the `context`, each `question`, each `label`, and each `description` before it checks and records them. A value that holds nothing outside its tag keeps the text of the tag (per `../ui/CMT-comments.md` CMT-FR-XWVW). A tag inside code stays. The tag refuses nothing.
    - *Why:* The rule that each comment has a spoken part makes some models write one here, and the author then reads the tag in the question.
 6. **ADQ-FR-CJRM** Nothing malformed is dropped and salvaged. One bad question, one blank label, or one blank description refuses the **whole** call and records nothing, so the author is never shown a set smaller than the agent meant to ask.
    - *Why:* A silently trimmed set costs a decision taken on less than was meant, where a refused call costs one round.
 7. **ADQ-FR-ZBQH** Every value is bounded by a named limit: `context` 2 KiB, each `question` 2 KiB, each `label` 50 characters, and each `description` 300 characters. A value above its limit is the retryable `InvalidArgs` **too long** refusal naming which limit and, for a value of a question, which question. A character is one Unicode scalar value of the trimmed text.
    - *Why:* The set is persisted and rendered, and the comments it generates travel to a later turn inside an input already bounded (per `../core/AGC-agent-conversations.md` AGC-FR-11).
 7. **ADQ-FR-LGKM** A `label` holds at most 7 words, a word being one run of non-whitespace characters in the trimmed text. A label of more than 7 words is the retryable `InvalidArgs` **label too many words** refusal naming the question.
    - *Why:* The label is what the author scans and what the conversation records, so the detail must go in the description.
8. **ADQ-FR-TWNS** The application assigns each question and each option a **stable position** in the order the model wrote them, ascending from 1, and that position is what every later act names. The text is never an identifier, and the model neither supplies a position nor sees one.
    - *Why:* Two questions may read alike, so an answer matched by text would attach to whichever matched first.
 9. **ADQ-FR-GMDK** A valid call creates **one** `PendingQuestionSet` through `../core/CMS-comments-storage.md`'s `reserve_discussion_question_set` (CMS-FR-QLDW), carrying a fresh `set_id`, the discussion's thread id, the turn's agent participant, the instant it was recorded, and every question in the order given with its own options as given, each option's trimmed label as `value` and trimmed description as `description`. Ten questions are one set. The set also carries the tool list of the turn up to and with this call, this call saved as `done`, and, for a Meta turn, its `advisors` attachment (per `../core/AGC-agent-conversations.md` AGC-FR-YBJC, AGC-FR-VDOO), so the author sees them on the first question once the set is submitted.
10. **ADQ-FR-XKVR** A discussion holds **at most one** pending set, and one call creates at most one. The discussion's pending-set slot is **reserved atomically before the set is created**, so two calls from two agent turns racing on one discussion leave exactly one set whichever arrived first.
11. **ADQ-FR-QNJU** A call made while the discussion already holds a pending set is the **already pending** refusal and records nothing. The standing set is not replaced, merged into, queued behind, or partially added to, and no comment is appended, so the author is never shown two sets about one discussion.
12. **ADQ-FR-RWTP** That refusal is **not retryable** and says so in its message (per TLC-FR-11), no argument the model could compose freeing a slot the author holds.
12. **ADQ-FR-NOVR** The description and the **already pending** refusal tell the agent to reply with a comment while a set waits, and not to record a second set. The standing set stays (per `../ai/CVL-conversation-loop.md` CVL-FR-BHJE).
13. **ADQ-FR-BSYE** A refusal of any kind **does not end the turn** (per `../ai/CVL-conversation-loop.md` CVL-FR-14): the refusal is appended to the exchange like any other tool result and the loop continues, so an agent whose set was refused answers with what it already has. Only a call that actually recorded ends the turn (per CVL-FR-15).
14. **ADQ-FR-DHZK** A successful call **appends no comment**. The pending set is the whole of what the author sees until they submit, and the discussion's log is byte-for-byte what it was.
15. **ADQ-FR-FQPA** The turn ends on the successful call and terminates `awaiting_reply` (per `../ai/CVL-conversation-loop.md` CVL-FR-15, `../core/AGC-agent-conversations.md` AGC-FR-VRHM). Because no comment was appended, that state carries **no ordinary conversation contribution**, and the durable set is the only user-facing question state the turn leaves behind.
16. **ADQ-FR-PZWD** The set is persisted per discussion and **survives an application restart**. A restart restores the context, and the questions in order with their text and their options, labels and descriptions included. It restores **no** selected option, **no** own answer, and **no** note text. It restores no agent turn, no model exchange, and no presentation instance (per `../core/AGC-agent-conversations.md` AGC-FR-ZPKW, `../ui/CVP-conversation-presentation.md` CVP-FR-48).
17. **ADQ-FR-MRSK** An accepted submission appends, in the **recorded question order**, one agent-authored **question** comment and then immediately one human-authored **answer** comment per question, with the bodies of the contract surface. The question comment is stamped with the set's recorded participant snapshot (per `../core/CMS-comments-storage.md` CMS-FR-41) and the answer comment with the acting human identity (CMS-FR-11).
17. **ADQ-FR-YDMD** The body of the first question comment of a set with a context starts with the context, a blank line, and the text of the question. No other comment of the submission carries it, and it is not a comment of its own.
    - *Why:* A later turn reads the bodies alone (ADQ-FR-ZKXL), and it must know what the author read when they answered.
18. **ADQ-FR-RECR** An **answer** comment opens with `**Selected option:**` and the chosen option's recorded value where the author chose one, and with `**Own answer:**` and the author's words where the author wrote their own. A `**Note:**` paragraph follows only a chosen option, and only where the note is non-blank.
    - *Why:* No marker in the body is permitted (ADQ-FR-NUEB), so the opening line is the whole of what tells a reader, and the surface that pairs the comments, which kind of answer this is.
19. **ADQ-FR-NUEB** An option value, an author's own words, and a note are **escaped for Markdown without changing their text**, so a value carrying an asterisk or a backtick reads in the comment exactly as it was written. Neither body carries a description, a routing tag, an identifier, a machine-readable field, or any marker that a tool composed it.
19. **ADQ-FR-QUKU** The **question** comment carries the recorded descriptions in its `option_descriptions` field (per `../core/CMS-comments-storage.md` CMS-FR-QAHZ), one entry per option in the recorded option order, where every recorded option of that question has a description. Otherwise the field is empty. The **answer** comment's field is always empty.
19. **ADQ-FR-ZKXL** A later agent turn reads a question comment's **body alone**. The descriptions stay out of the conversation text that a turn's builder composes (per `../core/AGC-agent-conversations.md` AGC-FR-06), so an agent reads each option by its label.
    - *Why:* The descriptions help the author decide; the conversation records the decision, and the label names it.
20. **ADQ-FR-YQTB** The `set_id` is the **idempotency identity** of the submission. Every comment event it appends carries an identity derived from that `set_id` and the question's position — `<set-id>:<position>-1q` for a question and `<set-id>:<position>-2a` for its answer, the position written as two digits with a leading zero below ten — so a retry derives the same identities and the fold ignores the duplicates (per `../core/CMS-comments-storage.md` CMS-FR-06). The derived identity **sorts into the recorded question order**: the position leads it so that ten questions order as the author was asked them rather than as text, and the rank digit puts each question ahead of its own answer. The fold replays events in `at` order and tie-breaks on this identity (per `../core/CMS-comments-storage.md` CMS-FR-09), and one submission commits at one instant, so this ordering is the whole of what makes the appended pairs read in the order ADQ-FR-MRSK states.
    - *Why:* The pairs are joined for the reader by adjacency alone (per `../ui/DQA-discussion-question-answering.md` DQA-FR-GRUV). An identity that sorted otherwise would separate every question from its answer, and no rendering could put them back together.
21. **ADQ-FR-LVOC** The pending set is deleted **only after** the ordered append is committed (per `../core/CMS-comments-storage.md` CMS-FR-TXRB). A submission that is refused, or whose append does not commit, leaves the set exactly as it stood, so the author retries without re-entering anything (per `../ui/DQA-discussion-question-answering.md` DQA-FR-WKTP).
22. **ADQ-FR-EJHR** A retry after a failure or a restart returns or completes the **same ordered result**. It never appends a subset, never duplicates a comment, never deletes the set before the append commits, and never loses the set.
23. **ADQ-FR-ZXAF** The answers reach the agents as **fresh later turns** and never by resuming the turn that asked, which ended before there was an answer. The asking turn is retired or discarded without being resumed (per `../core/AGC-agent-conversations.md` AGC-FR-TQLC), and the dispatch follows the discussion's ordinary routing once for the whole submission (per `../ui/CTA-comment-agent-turns.md` CTA-FR-PXJB).
24. **ADQ-FR-SCUW** The tool records and returns. It waits for no reply, holds no timer, opens no watcher, and leaves no request outstanding, so TLC-FR-16 holds for it unchanged.
25. **ADQ-FR-VDGT** A discussion whose folded state is **resolved** (per `../core/CMS-comments-storage.md` CMS-FR-17) is the not-retryable `PermissionDenied` refusal and nothing is recorded, a conversation that takes no further contribution taking no further question either.
26. **ADQ-FR-HBLN** A reservation that fails for any other reason is the retryable `Other` refusal, and nothing was recorded: the discussion holds no set and its log is byte-for-byte what it was.
27. **ADQ-FR-KOWX** With no project open the tool produces the shared no-open-project refusal (per TLC-FR-13), there being no discussion to record against.
28. **ADQ-FR-UIYD** The tool holds no state between calls and no state of its own beyond the turn its constructor bound it to (per TLC-FR-15). Two turns hold two instances and neither observes the other's call; what keeps them from both recording is the reservation of ADQ-FR-XKVR rather than anything either instance holds.
29. **ADQ-FR-RMBC** Each call emits under the `ai` and `backend` domains (per TLC-FR-14): an `INFO` record when a set is recorded, naming the tool, the discussion, and the question count, and a `WARN` record when it refuses, naming the tool, the discussion, and the reason.
30. **ADQ-FR-LZHV** **No record carries** a context, a question's text, an option's value, an author's own words, a note, any part of a generated comment body, or any part of the conversation. The question count is the one thing this tool names as loggable beyond the discussion its constructor bound it to.
31. **ADQ-FR-JAQE** The tool reaches no network and touches no credential (per TLC-FR-18): recording a set is a local write, and nothing about a question leaves the machine.
31. **ADQ-FR-RTDD** A `PendingQuestionSet` recorded without descriptions still loads, renders, and is submitted. Its options carry no `description`, and the question comments its submission appends carry an empty `option_descriptions` field.
31. **ADQ-FR-YTOQ** A `PendingQuestionSet` recorded without a context loads, renders, and is submitted on the same terms as any other, and its first question comment starts with the text of the question.
32. **ADQ-FR-OFZM** The pending set is destroyed with the thing the discussion belongs to and by no other route: a deleted task takes its discussions' sets with it (per `../core/CMS-comments-storage.md` CMS-FR-39) and a deleted note takes its own (CMS-FR-64). Nothing collects, expires, or times out a set the author has not answered.
33. **ADQ-FR-CXVH** In a `synthesis` agent group the author sees one pending question set. The synthesis turn deduplicates and ranks the questions that the agents offered, writes one `context` from the contexts of the agents, and records the set in one call. The set holds at most ten questions. The synthesis turn also appends its Synthesis comment (per `../core/AGC-agent-conversations.md` AGC-FR-WZUL), because a recorded set appends no comment of its own.
34. **ADQ-FR-HNAV** For an addressed agent of a `synthesis` group that is not the synthesis turn, a call of the tool returns success, records no pending set, and hands its questions to the group (per `../core/AGC-agent-conversations.md` AGC-FR-DIZM). That agent's turn ends awaiting a reply, as a turn that recorded a set does, and appends no comment.

## Non-functional requirements
- The set costs one small JSON write and one durable read, so a discussion carrying questions costs nothing beside the model call the turn had already made.
- Asking ten questions costs the author one visit rather than ten, which is the whole reason the tool exists: a discussion settled over ten round trips is ten turns of gathering against material that keeps moving.
- Nothing here requires network access, and nothing about a question or an answer leaves the machine except by the route the discussion's own log already takes.
- The description is written so a model reading every tool description in a discussion turn can tell this one from `AUC-ask-user-comment-tool.md`'s on its first sentence: this one asks several things with options, that one asks one thing openly.
- A set the author never answers holds nothing open: the call returned when it recorded, no turn is suspended, and no timer expires it. It costs one file until the discussion's owner goes.
- The tool is constructed per turn rather than once for the application, which costs a pair of values copied into a struct.
