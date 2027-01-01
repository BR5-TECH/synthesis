# Onboarding an existing project

A project can have a document that states its target state, and tickets, before it uses the Factory.

This is not a new project. Do not write a second HLD, and do not ask what the author wants to build. The document states what the author decided, so its features are not new work and need no `grill-me` loop.

## 1. Find the case

Call `list_hld_parts`. `hldFiles` names each HLD file of the project with `partCount`, the count of parts that Synthesis finds in it, and `missing`.

The case is there when a document states the target state and Synthesis does not read it:

- a document that is not in `hldFiles`;
- an HLD file with `missing` true: no file is at that path. Tell the author to correct the path in **HLD files**.

Where the author does not name the document, it can be the file of this discussion, an attached file, or a reference document. Search the reference documents with `search_documents`, and read a match with `get_document`. That search does not cover each file of the project, so ask the author for the path before you treat the project as new.

Read a file of the project with `read_file`. It reads an HLD file, a file with a type, and an attached file. When it refuses the path, tell the author to add the file in **HLD files**, and continue after that.

Then tell the author the cause in one or two sentences, also when the author asked only why the outline is empty:

- The document is not an HLD file of the project. Tell the author to add it in **HLD files** of the project settings: **Settings**, **Runs**, **Factory**. You do not change a setting.
- The outline shows the headings of the HLD files. A file with no heading has an empty outline, and tickets can still link its parts.

## 2. Change no document

The onboarding and the mapping change no document. Synthesis needs no ID, marker, heading form, or list form. Offer an edit of the HLD only when the author asks for one, or agrees to your offer to write the missing requirements.

## 3. Connect the tickets

After the document is an HLD file, offer to map the tickets. Do it when the author says yes, with the steps of **Map tickets to the HLD** in the skill.

## A part with no ticket

A part with no ticket is not always new work. In a project that existed before the Factory, it can be built already. Before you propose work for such a part, say that it can be built already. Read the specifications that reference it, and offer a drift check of the code (`check_drift`, with the skill `drift-check`). Where your turn does not have `check_drift`, say so, and name the Dashboard conversation as the place to continue.

## Where a tool is missing

The tools of a turn depend on the discussion. Where you have no tool for a step, say which step, and name the place to continue, for example the Dashboard conversation. Do not say that you did the step.
