## Intent

The HLD is a free-text document. People write it and change it step by step, with the help of agents. Synthesis must capture the intent that the HLD states and connect it to the tickets of the project, with no upkeep for the user. Business features in the HLD have no IDs, visible or hidden. Technical requirements can have IDs that the author writes. Synthesis must not force a document format or a process on the user.

This replaces the stable feature IDs of the HLD (HLD FA-1, FA-9, FA-23).

Terms:

- **Business feature**: a part of the HLD that states a value for the user, for example a titled list item. It has a title and no ID.
- **Requirement**: a statement of what the system must do or be, for example in EARS form. It can have an ID, for example `TF-6.2`. It stands in the HLD or in a feature.
- **HLD part**: a business feature, a requirement, or a section of the HLD.
- **Feature**: a feature ticket in the tracker of the project.
- **Link**: a line in the text of a ticket that names the HLD parts that the ticket delivers. It names a requirement by its ID, and each other part by its title or heading. Example: `From the HLD: Causal debugging above waveforms: TF-6.2, TF-6.10, TF-6.12`.

## User stories

- As an author, I write the HLD in my own form, so that the document stays readable for people.
- As an author, I ask an agent to map a release, a milestone, a feature, or an HLD section, so that I can work on one part at a time.
- As an author, I confirm or correct the proposed links in one batch, so that I can trust the mapping.
- As an author, I write a ticket link into the HLD when I want to, so that readers can see it.
- As an author, I see which HLD parts have no ticket and which linked parts changed, so that I know what to plan next.
- As an author of a project that uses HLD feature IDs, I convert it one time, so that I do not map again.
- As an author, I ask for EARS requirements and Gherkin scenarios in a feature, so that specifications can point to them.

## Requirements

### HLD

- Synthesis needs no ID, marker, heading form, or list form in the HLD. No mapping action writes to the HLD.
- Synthesis recognizes the requirement IDs that the author writes, in the form that the author uses. It never requires them and never adds them on its own. A requirement ID does not make a requirement a feature.
- When one requirement ID stands on two requirements in the HLD, Synthesis tells the author.
- A ticket link that the user writes in the HLD counts as a confirmed link. Agents do not propose such links for mapping.

### Mapping

- The agent can find HLD parts in HLD text of any form. An HLD part can link to several tickets, and a ticket to several HLD parts.
- The link stands in the ticket, in words that a person can read without Synthesis. Synthesis keeps no separate map of links. A ticket with no link of its own has the link of its parent feature.
- The agent writes the link when it proposes a feature. For tickets that exist, the author asks in a conversation and gives any scope. The agent shows the proposed links of that scope as one batch. The author accepts, rejects, or corrects them. There is no fixed order of work.
- The agent writes no link to a ticket before the author confirms it. A link that a person writes in a ticket or in the HLD needs no separate confirmation.
- The author can state that an HLD part needs no ticket, or put it on the shelf. This is possible for one part and for a whole section. Synthesis does not report it as a gap again.
- Synthesis keeps only what no ticket can hold: these decisions of the author, and the result of the last check with the HLD version that it used. They are shared with the team through the Synthesis branch.
- A link stays correct when a requirement or a section moves in the HLD. When the text of a linked part changed, Synthesis shows the part and its tickets as changed.
- When a link or a decision names an ID, title, or heading that is not in the HLD any more, Synthesis shows this. When the author asks, the agent finds the new place and proposes the new link. A link is never dropped or changed without the author.
- The mapping does not depend on GitHub only. Jira or Linear can be added later with no change to the HLD.

### Functions that used HLD IDs

- The gap reminder, "changed since planned", the trace from the HLD to runs and pull requests, the HLD outline, Reconcile, the drift check, the component filter, and the onboarding of an existing project stay. They use the links in the tickets in place of the HLD feature IDs.
- The HLD outline shows the headings of the HLD, with the same rules as the Table of Contents. It shows no tickets and no states.
- A requirement with an ID that no ticket names shows as a gap at once. For HLD text with no requirement IDs, the gaps come from the last check of the agent.
- When the author asks for a check, for any scope, the agent reads that part of the HLD and its tickets. It reports intent that has no ticket, requirements that the tickets deliver only in part, and tickets that disagree with the HLD.
- An agent that works on a ticket gets the text of its linked HLD parts.
- When the HLD changed after the last check, Synthesis shows which sections changed. A new check runs only when the author asks.
- A gap never blocks or stops work.

### Features, requirements, and specifications

- The agent offers to write a feature with user stories, Gherkin scenarios, and EARS requirements. Where the HLD holds the requirements, the feature names their IDs and does not copy their text. The agent adds a requirement to the feature only for detail that the HLD does not state. Each requirement that the agent adds has an ID that is unique in the project and is never used again. The form is never mandatory, and a ticket in any form works as before.
- A specification references, in its own text, the IDs of the requirements that it states, from the HLD or from the feature. Where they have no IDs, it references the feature.
- Specifications have no `HLD:` line. Synthesis keeps no link between an HLD part and a specification.

### Conversion

- A project that uses HLD feature IDs can convert. The conversion shows which IDs it takes as feature IDs and which as requirement IDs, and the author can correct this. Requirement IDs stay as they are.
- Each known link between an HLD feature and a ticket becomes a link in the text of the ticket, with the title of the HLD feature. A specification that named an HLD feature references the tickets of that feature, where tickets exist. An HLD feature that a specification named, but that has no ticket, becomes an HLD part that needs no ticket. The conversion lists these parts, and the author can reject each one. A rejected part shows as a gap.
- The author confirms the conversion before it changes the HLD, the tickets, or the specifications.
- After the conversion, the HLD, the tickets, and the specifications hold no HLD feature ID and no hidden ID marker. References between HLD parts use names in plain words.
- When a part can not be converted, the conversion reports it and keeps its ID. It loses no link.
- The conversion runs only when the author asks for it. Until then, Synthesis changes nothing in the HLD, the tickets, or the specifications of the project. It keeps the known links between HLD features and tickets, so that a later conversion can use them.

### Quality

- The display of the links, the gaps, and the changed HLD parts needs no model call and no new check.
- Without a connection to the tracker, the user can still see the links as Synthesis last read them.
- Without a delivery plan, the agent says that links to tickets need one.

## Out of scope

- Support for Jira and Linear.
- A dedicated view to review links.
- EARS requirements for tickets that exist, unless the author asks.
- Changes to the HLD of this project, and the conversion of this project: its HLD, its tickets, and the `HLD:` lines of its specifications. The author does this with the agent after this task is implemented. Until then, the HLD of this project can disagree with this prompt, and this prompt applies.

## Expected deliverables

- Synthesis has the new behaviour, with the conversion as a function that the author can start.
- The specifications and the built-in agent skills state the new behaviour.

Definition of done:

- In a project with a free-text HLD with no IDs, the author asks to map one section. The agent proposes links, the author confirms them, the tickets hold them, and the HLD file does not change.
- In an HLD with titled business features and numbered technical requirements, a ticket names a business feature by its title and requirements by their IDs. No requirement counts as a feature.
- After a move of a linked requirement, its link stays. After a change of its text, the requirement and its tickets show as changed. After its ID is removed, the link shows as naming a missing part.
- A requirement with an ID and no ticket shows in the gaps with no model call. An HLD part marked as needing no ticket does not.
- In an HLD with no requirement IDs, a check that the author asks for reports the intent that has no ticket.
- A ticket link that the user writes in the HLD shows as a confirmed link.
- The HLD outline shows the same headings as the Table of Contents.
- The HLD of this project is unchanged, and this project is not converted.
- A project with HLD feature IDs that is not converted opens with no change to its files or tickets, and its known links are kept.
- A test project with HLD feature IDs is converted: each link between an HLD feature and a ticket that existed before exists after, no feature ID stays, unless the conversion reported it, and each requirement ID stays.
- A feature that the agent writes names the requirement IDs of the HLD, or has EARS requirements with IDs of its own, and a specification points to them. A ticket with free text can still be approved and built.