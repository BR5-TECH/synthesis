# How to write a page

## The reader

A developer who uses Git and an editor each day. They know a branch, a pull request, and a terminal. They do not know Synthesis, its words, or how it is built. They read on a second screen while they work, and they skip.

## The kinds of page

Each page is of one kind. A page that mixes them is hard to use, because a person who follows steps does not want to read an explanation, and a person who wants to understand does not want to follow steps.

| Kind | Sections | It answers | Shape |
| --- | --- | --- | --- |
| First use | Start | "Show me how it works" | One path with a real example, from the start to a result that the reader sees. No options |
| How-to | Set up, Daily work, Work on other computers, Extend | "How do I do this?" | A title that is a goal. Steps. What the reader sees after them. What to do when it does not work |
| Idea | Key concepts, the first page of a large area | "What is this, and when do I use it?" | Short parts, each about one idea. A table or a picture when things are compared |
| Reference | Reference | "What is the exact value?" | Tables. Complete, in a fixed order, with no story |

## The shape of a how-to page

1. **The description** (in the frontmatter, shown below the title): what the reader can do after this page, in one or two sentences.
2. **What you need**, only when something must be there first.
3. **The main way**, as numbered steps. Two to seven steps. One action for each step, and the result when it is not clear.
4. **Other ways and options**, each with its own heading that a reader finds in the outline.
5. **If it does not work**: the faults that a reader really meets, each as the text or the state that they see, then what to do.

Put what most readers need first. A limit or an exception goes where the reader meets it, not at the start.

## The text

The project uses Simplified Technical English (ASD-STE100). What matters most:

- **Short sentences.** At most 20 words in a step, 25 in a description. One idea for each sentence.
- **You and the active voice.** "Synthesis starts a container", not "A container is started".
- **An instruction starts with the verb.** "Select **Implement**." With a condition, the condition comes first: "To stop the run, select **Pause**."
- **One word for one thing**, always the word on the screen. The user interface has the last word on names: a *task*, an *implementation run*, a *work stream*, *Gerald*, a *package*, the *Factory*. A *task* is one job for an agent, with its text: never "change", "change request", or "draft" for it. For another kind of task, write "work", "job", or "steps". Never "graduation", "artifact ID", "seam", or another internal word.
- **Select** for a click on anything. **Enter** for typing. **Turn on** and **turn off** for a switch.
- **No sales words and no filler**: not "easily", "simply", "powerful", "seamless", "just", "note that".
- **No history.** Not "now", "new", "no longer", "previously". The page describes the application of today.
- **No promise.** Not "will support", "soon", "planned". A limit is a fact: "Synthesis runs on one computer at a time."
- Sentence case in titles and headings. A heading of a how-to is a verb phrase: "Give a run more time".

Labels are **bold** and exactly as on the screen, with a comma between the steps of a path: **Settings**, **Runs**, **Isolation**. Paths, commands, file names, and what the reader types are `code`. Keys are `<kbd>⌘ Enter</kbd>`; give macOS first and then Linux and Windows: `<kbd>⌘ Enter</kbd>, or <kbd>Ctrl Enter</kbd> on Linux and Windows`.

Do not explain why a feature exists unless the reason helps the reader to decide something. Do not describe how it is built.

### Examples

| Not this | This |
| --- | --- |
| The graduation engine will then spin up an ephemeral container. | Synthesis starts a container for each turn. |
| Users can easily leverage the powerful Discussion panel to collaborate with agents. | Write a comment in **Discussion**. Gerald answers. |
| Note that it is important that Docker is running before you proceed. | **What you need**: Docker, and it runs. |
| If an error is encountered, the run may be restarted. | If the run stops with **Failed**, read the reason in its log. Then select **Restart**. |

## The frontmatter

```mdx
---
title: Discuss a task
description: Talk to an agent until the text of the task says what you want. The agent proposes edits, and only you accept them.
specs: [DDS, CMT, DCR, DQA]
---
```

`specs` has the codes of the specifications that the page explains, user interface first. It is never shown. The text of the page holds no specification code and no requirement ID.

## Components

```mdx
import { Aside, Steps, Tabs, TabItem } from "@astrojs/starlight/components";
import Shot from "../../../components/Shot.astro";
```

- `<Steps>` around a numbered list, for the steps of a how-to.
- `<Tabs syncKey="os">` with `<TabItem label="macOS">`, `"Linux"`, and `"Windows"`, when the steps differ for each system.
- `<Aside>` for something that the reader must not miss. `<Aside type="caution">` where work or money can be lost. At most two on a page, or nobody reads them. Give it a title that says the point: `<Aside title="Agents only propose">`.
- `<Shot name="task" alt="…" caption="…" />` for a screenshot. `width={480}` for a small one. Use a picture when the reader must find something on a full screen, or must recognize a state. A picture of a simple form helps nobody. The `alt` text says what the picture shows, and the page is complete without the picture.
- A Markdown table when at least three things share the same facts.

## Links

A link names the page with the base path and a slash at the end: `[AI providers](/synthesis/setup/ai-providers/)`, or a heading of it: `/synthesis/setup/ai-providers/#use-your-own-server`. The text of the link is the title of the page or the goal, never "here". The build fails for a link that leads nowhere.

Link at the point where the reader needs the other page. Do not collect links at the end: the site shows the next page itself.
