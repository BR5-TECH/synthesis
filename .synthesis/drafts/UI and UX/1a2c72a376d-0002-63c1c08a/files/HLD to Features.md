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
- As an author, I see which passages have no ticket and which linked passages changed, so that I know what to plan next.
- As an author of a project that uses HLD IDs, I convert it one time, so that I do not map again.
- As an author, I ask for EARS requirements and Gherkin scenarios in a feature, so that specifications can point to them.

## Requirements

### HLD

- Synthesis needs no ID, marker, heading form, or list form in the HLD. No mapping action writes to the HLD.
- A ticket link that the user writes in the HLD counts as a confirmed link. Agents do not propose such links for mapping.

### Mapping

- The agent can find passages in HLD text of any form. A passage can link to several tickets, and a ticket to several passages.
- The author asks in a conversation and gives any scope. The agent shows the proposed links of that scope as one batch. The author accepts, rejects, or corrects them. There is no fixed order of work.
- No link counts before the author confirms it. Only the conversion and a link that the user writes in the HLD need no separate confirmation.
- The author can state that a passage needs no ticket, or put it on the shelf. Synthesis does not report it as a gap again.
- Synthesis keeps the links and the decisions of the author. They are shared with the team through the Synthesis branch.
- When the HLD changes, a link stays with its passage, also when the passage moves. When the passage changed, Synthesis marks the link as changed. When Synthesis can not find the passage, it asks the author. It never drops a link and never moves it to different text without a sign.
- The mapping does not depend on GitHub only. Jira or Linear can be added later with no change to the HLD.

### Functions that used HLD IDs

- The gap reminder, "changed since planned", the trace from the HLD to runs and pull requests, the HLD outline, Reconcile, the drift check, the component filter, and the onboarding of an existing project stay. They use the links in place of IDs.
- The HLD outline shows the headings of the HLD, and the linked and unlinked passages under them with their tickets.
- An agent that works on a ticket gets the text of its linked passages.
- When the HLD changed after the last mapping of a part, Synthesis shows that the part can have new passages. A new mapping pass runs only when the author asks.
- A gap never blocks or stops work.

### Features, requirements, and specifications

- The agent offers to write a feature with user stories, Gherkin scenarios, and EARS requirements. Each requirement has an ID that is unique in the project and is never used again. The form is never mandatory, and a ticket in any form works as before.
- A specification references, in its own text, the requirements that it states where they have IDs, and else the feature.
- Specifications have no `HLD:` line and no other link to the HLD. Synthesis keeps no link between a passage and a specification. A specification reaches the HLD only through the features that it references.

### Conversion

- A project that uses HLD IDs can convert. All known links between passages and tickets become confirmed links. A specification that named an HLD feature references the tickets of that feature, where tickets exist. A passage that a specification named, but that has no ticket, becomes a passage that needs no ticket. The conversion lists these passages, and the author can reject each one. A rejected passage shows as a gap.
- The author confirms the conversion before it changes the HLD, the tickets, or the specifications.
- After the conversion, the HLD, the tickets, and the specifications hold no HLD feature ID. References between HLD parts use names in plain words.
- When a part can not be converted, the conversion reports it and keeps its ID. It loses no link.

### Quality

- The display of the links, the gaps, and the changed passages needs no model call and no new mapping pass.
- Without a connection to the tracker, the user can still read the stored links.
- Without a delivery plan, the agent says that links to tickets need one.

## Out of scope

- Support for Jira and Linear.
- A dedicated view to review links.
- EARS requirements for tickets that exist, unless the author asks.

## Expected deliverables

- The HLD of this project holds no feature ID and states the new behaviour.
- This project is converted, and its known links are kept.
- The specifications and the built-in agent skills state the new behaviour.

Definition of done:

- In a project with a free-text HLD with no IDs, the author asks to map one section. The agent proposes links, the author confirms them, and the HLD file does not change.
- After a move of a linked passage, its link stays. After a change of its text, the link shows as changed.
- A passage with no ticket shows in the gaps. A passage marked as needing no ticket does not.
- A ticket link that the user writes in the HLD shows as a confirmed link.
- A project with HLD IDs is converted: each link between a passage and a ticket that existed before exists after, and no ID stays, unless the conversion reported it.
- A feature that the agent writes has EARS requirements with IDs, and a specification points to them. A ticket with free text can still be approved and built.