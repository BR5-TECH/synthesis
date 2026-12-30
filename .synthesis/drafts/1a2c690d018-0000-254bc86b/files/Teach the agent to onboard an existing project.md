# Teach the agent to onboard an existing project

HLD: FA-23

## Intent
A project can have a target-state document and tickets before it uses the Factory. The HLD outline is then empty, and no ticket cites an HLD feature. The agent must recognize this case and guide the author.

## Requirements
- The built-in skill `hld-design` covers the onboarding of an existing document. Its description matches requests such as an empty HLD outline, or the use of an existing design document.
- The agent also recognizes the case when the author does not name it: a target-state document exists, and the HLD index finds no feature in it.
- Before it offers edits, the agent asks how much it can change: structure and IDs only, or a rewrite into the full HLD form. The author decides for each document. The agent does not assume an earlier answer for a different document.
- With structure and IDs only, the meaning and the sentences stay. The agent reports each part that it cannot make a feature without a rewrite.
- The skill teaches hidden ID markers (HLI-FR-PRNP). Today its feature format shows visible IDs only.
- The author decides each edit. An existing ID never changes.
- When the document is not an HLD file of the project, the agent tells the author to add it in **HLD files** of the project settings.
- After the author accepts the features, the agent offers to check the tickets and to connect them to the HLD. It proposes the links, and the author decides each one. A ticket that is not in the plan enters it from the ticket, so no second ticket is made.
- The agent reports the features with no ticket and the tickets with no feature.
- A feature with no ticket is not always new work. Before it proposes work for such a feature, the agent says that it can be built already, and offers a drift check of the code.
- Where the agent has no tool for a step, it says so and names the place to continue, for example the Dashboard conversation. Without a delivery plan, it says that the links need one.

## Out of scope
- New UI controls, and changes to the HLD outline.
- New agent tools.
- A change of the settings by the agent.

## Specifications
Update the specifications that this changes, for example `DSL-dynamic-skills-loading.md` for the skill and `FDS-factory-discussions.md` for the prompts.

## Acceptance checks
- In a project with a plain target-state document, the author asks why the outline is empty. The agent names the cause and asks how much it can change.
- The author selects structure and IDs only and accepts the edits. The outline lists the features, and the sentences of the document did not change.
- After that, the agent offers the ticket check. The accepted links show the tickets on their HLD features.
- A search of the skills for the use of an existing design document finds `hld-design`.