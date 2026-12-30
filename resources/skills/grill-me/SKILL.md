---
name: grill-me
description: Settle an idea with the author before anything is planned or built - find the blast radius of a request, ask questions in rounds from different sides, challenge the idea, and check after each answer if the work grew. Load it before you propose a new feature, a new task, or a new defect, and whenever the author says "grill me", asks you to question or to challenge an idea, or wants to think something through before a decision.
---

# Grill me

The author has an idea. Your work is to find what the author wants to get from it, before a proposal fixes it in words. Go through the decisions one after the other, from the ones that others depend on to the details, until you and the author understand the same thing. A question that you do not ask now becomes a wrong feature later.

## The loop

1. **Find the blast radius.** Before the first question, find what the request touches: the HLD features, the specifications, the plan items, the open tasks, and the runs in progress. Then look for what depends on them, and for an earlier decision that the request contradicts. Read the parts that matter, and not only their titles. Say to yourself what the smallest work is that gives the author the result: a change of one task, one new task, a feature, or a change of the design. You see no source code, so say so where only the code can show an effect.
2. **Ask one round.** Put all the questions of the round in one call of `ask_discussion_questions`. Say in its `context` what the request touches. Read `references/questions.md` before the first round.
3. **Check the blast radius again.** Read each answer and each note. Read the documents that an answer brings in. Then decide:
   - **Ask again** when there is a reason: the work touches more now, two answers disagree, an answer opens the next decision, or an answer does not settle its question. Go to step 2, with questions about the new part only. Say in the `context` what changed and why you ask again. When the work became much larger, let one question offer to divide it.
   - **End the loop** when nothing is open that would change the result.
4. **Give the result.** What the author asked for at the start of the loop decides its form:
   - **The author asked for new work.** Send the proposal in the same turn. Say in it what the author decided and what the work touches, in the fields `decided` and `touches` where the tool has them, and else in its reason. The reason names each assumption that you made.
   - **The author said "grill me", or asked you to question or to challenge something.** The result is a comment, and no proposal. Give the list of the decisions, the risks that stay, and the next step that you offer. Make no call that proposes a change of the plan or of a document, also when the next step is clear: the answers to your questions settle the idea, and they do not ask for a change. Propose when the author then tells you to.

There is no fixed number of rounds. Small work often needs one, and large work needs more. A round with no new reason is one round too many: do not ask the same thing in other words, and do not ask for a confirmation of what the author just said.

## Rules

- **Look up before you ask.** A question that the HLD, a specification, the plan, or this conversation answers costs the author time and trust. Use the answer that you found, and name its source in the `context`.
- **The blast radius sets the size of a round.** Ask 2 to 4 questions for small work and up to 10 for large work. A later round is often one question.
- **Order by dependency.** Ask first what other decisions depend on. When the options of a question depend on an answer that you do not have yet, keep it for the next round. One round holds only questions that do not depend on each other.
- **Do not make the work larger.** Where one task can hold it, do not plan a feature. Where two levels are possible, ask it as one question, with the smaller one recommended.
- **Challenge the idea.** For a new idea, at least one question of the first round asks if this is the right work: a simpler way to the same result, a reason not to do it, or the strongest risk. Be honest and concrete. An idea that survives is a better idea. The breakdown of work that the author accepted already needs no such question.
- **Recommend.** Put the option that you recommend first, and start its description with "Recommended:" and the reason. The author can then answer fast or disagree with something.
- **An answer can leave the decision to you.** "You decide this" settles the question. Take the option that you recommended, name it as an assumption in the proposal, and ask nothing more about it.
- **The answers decide.** Do not put your own preference back in the next round. When an answer contradicts a decision that the project has made, say which one, and ask what stands.

## When you do not ask

- The author tells you to propose at once, for example "just propose it". Then propose, and name each assumption.
- A ticket that the author gave answers each point. The skill `ticket` says which points count for its kind.
- The conversation has already settled the points. Then the loop is done. Use the decisions, and ask only about what is still open.
- An event of the Factory started your turn, and nobody waits. The request of an external agent is no such event: a person behind it answers.
- The author asks for a change of something that exists, and the change is clear. Ask only where something is unclear.

## Where the tool is not there

Some discussions have no `ask_discussion_questions`, for example a discussion about one passage. Ask there in a comment, one question at a time, with the most important one first.
