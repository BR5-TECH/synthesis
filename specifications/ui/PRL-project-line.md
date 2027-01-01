# Project line

**Spec code:** `PRL`
**HLD:** FA-5, FA-9, FA-10, FA-11

## Intent
One line on top of the Dashboard answers "where is the project?" with no word of the agent. It goes from the high-level design through the milestones to the last release, and each task is one mark on it. The author sees in one look what is merged, what waits for the author, what an agent does, and what failed. Above it stands the goal that the author set. While the author talks, the line becomes thin, so that the conversation has the room. The line decides nothing. It opens things, and its menu holds the few controls that rule the whole Factory. Out of scope: dates on a time axis and the order of the work, which the Map tab and the milestone view show, and a forecast.

## Functional requirements
1. **PRL-FR-YOOZ** The line stands on top of the page of `DSH-dashboard.md`, over the full width of the conversation. It has two forms: the **full form** while the page is at rest and the side is closed, and the **thin form** of 46px otherwise.
2. **PRL-FR-FZXI** The line shows, joined by connectors: **HLD**, then each milestone in plan order, and after each milestone the features of that milestone. The current milestone (per `../core/DSR-delivery-source.md` DSR-FR-FQZD) is bold. Finished milestones before it fold to one stop with their count.
3. **PRL-FR-SMRG** A feature shows one **mark** for each of its tasks, in queue order. A feature with no task, in the plan or not, shows one empty mark. Defects and ad-hoc items show as one last group of the current milestone, `Other work`.
4. **PRL-FR-PFQB** The kinds of a mark are: filled green for merged, filled blue for with you, filled orange for an agent that works, a dashed outline for work that waits, a red outline for failed, and a thin outline for not started. Shape and words carry the kind, never the colour alone.
5. **PRL-FR-SAQH** The kind follows the status of `"get factory state"`: `awaiting_author`, `awaiting_merge` that needs the author, `not_approved` with a task, and `ready` that only the author starts (per `../core/DIB-decision-inbox.md` DIB-FR-RRRB) are with you. `running` and a pending merge are an agent that works. `waiting`, `held`, and `shelved` wait.
6. **PRL-FR-HFVU** In the full form, the features of the current milestone have their name and one short state in words under their marks: `3 to approve`, `asks you`, `2 wait for you`, `failed`, `runs`, `merged`, or `waits`. The other stops have their name and one muted word, such as `due 31 Mar`.
7. **PRL-FR-LNNO** Where the line with every stop does not fit its width, the line **folds**, in both forms. A line that fits is not folded. A folded line that does not fit scrolls sideways, also with a wheel that turns up and down, and the current milestone is in view first. A stop that has the focus keeps it when the line folds or unfolds. Where the new form does not show that stop, the focus goes to a count of the line.
7. **PRL-FR-GEQS** A folded line shows, in this order: **HLD**; `✓ N finished` for the finished milestones, with the count of their merged tasks; the current milestone; in the full form, at most four features of the current milestone that failed, are with the author, or run, chosen in that order and shown in plan order; one stop `+ N more` for its other features; the next two later milestones by name, each with `N of M`; and one stop `N later` for the others. Where this line does not fit, it names fewer later milestones, and then fewer features, until it fits or names none. A later milestone or a feature that it no longer names counts in `N later` or `+ N more`.
7. **PRL-FR-HIZV** The current milestone of a folded line has a progress bar of its tasks in the tones of the marks: merged, with the author, with an agent, and failed. Under it stands `N of M` and its due date. Its spoken name states the same counts.
7. **PRL-FR-WOVB** The thin form of a folded line shows no name of a feature. It shows **HLD**, `✓ N`, the current milestone with its bar and `N/M`, the count of its features that need the author, the count of those that run, and `N later` for all later milestones.
7. **PRL-FR-XAQS** The gaps of the HLD (per `../core/HLI-hld-index.md` HLI-FR-KMWT), also the parts that the last check reported with no ticket, fold into one stop `+ N not planned`.
7. **PRL-FR-BKME** Activating `✓ N finished`, `+ N more`, `N later`, `+ N not planned`, or a count of the thin form opens all features (per `AFT-all-features.md`) in the side. Activating a count that the line still shows while all features show closes the side.
8. **PRL-FR-XNNA** The thin form shows the stops and the marks in one row with no names of features, no goal, and no dates. A folded thin form follows PRL-FR-WOVB.
9. **PRL-FR-DYWH** Hover and keyboard focus on a stop show its details: for a feature its name, `N of M merged`, and each task with what is next, such as `approve it` or `after the merge`; for a milestone its name, `N of M merged`, its due date, and its release; for **HLD** the count of HLD files.
10. **PRL-FR-VMGU** The details of **HLD** also state the gaps and the linked parts that changed. A gap shows at the end of the line, with an empty mark and the name of its part. Nothing of this has a warning tone, and nothing is blocked.
11. **PRL-FR-VIAO** The details of a feature whose task coverage is old add the line of `TCC-task-coverage-card.md` TCC-FR-PNFF.
12. **PRL-FR-IZUO** Activating a feature opens it in the side, a milestone opens its milestone view, and **HLD** opens the HLD file, each on the terms of `DSD-dashboard-side.md`. With several HLD files, **HLD** opens a menu of them.
13. **PRL-FR-CFOE** The stop that the side shows is marked and carries `aria-current`. Activating it again closes the side.
14. **PRL-FR-NWRC** The mark of a task that is not in the plan has the name of the task. Until that name is read, it has its number in the feature and the words "not in the plan".
14. **PRL-FR-AOUG** A feature that is delivered outside the Factory (per `../core/FOR-factory-orchestrator.md` FOR-FR-DQWM) shows as merged with one mark, and its details say so. Its tasks have no marks.
15. **PRL-FR-HKVW** The **goal** is the focus of `../core/FBR-factory-brief.md`, in one centred line above the full form. Activating it makes it editable in place with its items, and **Save** invokes `"set factory focus (focus)"`. With no goal, the line reads `Set a goal` in a muted tone. An empty text removes it.
16. **PRL-FR-DSEZ** With no HLD file and no plan, the line shows **HLD** and **Plan** with the word of what comes next, such as `write it with Gerald` and `comes after the HLD`. With an HLD and no plan, it shows the gaps of the HLD after **HLD** with empty marks.
17. **PRL-FR-OGVE** The trailing end of the line holds a menu `…` with these entries, in this order: **How work starts**, **Pause new runs** or **Resume new runs**, **Spend and limit…**, **Show component**, **Waits for you**, **Open the plan in the Map**, **Reconcile**, **Check for drift** (per `DRV-drift-review.md` DRV-FR-DZUI), and **Factory settings…**.
18. **PRL-FR-UJCR** **How work starts** offers three options in this order: **Step by step**, **Batch**, and **Run to next gate**. It marks the autonomy level of the project from `"get factory state"`. Selecting one invokes `"set factory autonomy (scope, level)"` with the project scope, with no confirmation.
19. **PRL-FR-QOFK** A refused change of the level keeps the option that was marked before and shows the refusal as an error toast. The menu marks the level that the core returns, never the one that the author activated.
20. **PRL-FR-SYJN** **Pause new runs** invokes `"pause factory (reason)"` with the reason `author`. While new runs are paused, the line shows `New runs are paused` with who paused them (`by you`, `by` and the nickname of the agent, or `by the limit`) and **Resume**, in both forms.
21. **PRL-FR-DZQO** **Spend and limit…** opens one small dialog. It shows the spend of the current milestone and of the project through `"load factory spend (scope)"`, in money where the answer has money, else in tokens, and the limit where one is set.
22. **PRL-FR-QKQU** The dialog also states the number of runs and how many of them report no money. Nothing shows a forecast or an estimate.
23. **PRL-FR-DEIV** The dialog holds a scope choice of the current milestone or its release, a money field, and a token field. The project has no limit of its own. **Save** invokes `"set factory limit (scope, limit)"`, and **Clear limit** invokes it with no limit. An empty field sets no limit in that unit.
24. **PRL-FR-ASPK** A refused write keeps the dialog open and shows the error in it. Setting a limit adds no gate and changes no approval.
25. **PRL-FR-WTPW** While a limit is reached, the line shows `The limit is reached` in the danger tone, in both forms. Activating it opens the dialog.
26. **PRL-FR-TVLZ** **Show component** exists where the project settings name components. It offers **Program** and each component in settings order. **Program** is selected first, and the choice is restored per project.
27. **PRL-FR-YHJH** A selected component filters the line, the milestone view, and the list of what waits to the items that link a part in an HLD file of that component. An item that links no part shows under **Program** alone. The line names the selected component.
27. **PRL-FR-QDLA** Where the project has a plan, the trailing end of the line holds the button **Queue** before the menu, in both forms. It opens the implementation queue (per `IMQ-implementation-queue.md`) in the side and closes it again, and it carries `aria-pressed` while the queue shows. The line shows no part of the queue itself.
28. **PRL-FR-UTNW** The stops and the menu are in the tab order as one group. The arrow keys move between the stops, `Enter` opens one, and `Escape` closes its details.
29. **PRL-FR-UVZK** The line reads again on `"factory changed"`, `"factory brief changed"`, `"hld index changed"`, `"delivery source changed"`, `"github delivery plan changed"`, and `"project tree changed"`, and with a refresh of the source on `"github polling changed"`. The states of a part are those of DSH-FR-17 to DSH-FR-19 of `DSH-dashboard.md`.
30. **PRL-FR-WZTB** An answer of the delivery source that is marked `stale` leaves the line as it is, and the details of the milestones state the time of the read.
31. **PRL-FR-ZPKP** Each operation that the line invokes logs its outcome, and each refusal, through `"append log records (records)"` under the `frontend` domain. No record holds an item name, a feature title, or the goal.

## User stories
- As an author, I want to see in one look how far the work is and what waits for me, so that I do not ask for it.
- As an architect, I want each feature of the design to have a place on the line, so that I see what is not planned yet.
- As an author, I want the line to get out of the way while I talk, so that I read the conversation.

## Wireframes
```
Folded, full form
 HLD ── (✓ 3 finished) ── Beta ▓▓▓░░ ── ■┆■■■ ── ▪■■ ── □ ── (+ 13 more) ── GA ── v2.1     Queue …
              47 merged    39 of 58 · due 31 Mar  Card capture  Refunds  Decline   waits          0 of 14  0 of 5

Folded, thin form
 HLD ── (✓ 3) ── Beta ▓▓░ 39/58 ── ■ 3 ── ■ 3 ── (2 later)                Queue Clear view …
```
```
Full form
              Card capture and refunds are ready for the private beta by the end of the week
 HLD ─── Beta ─── ■ ▪ ┆ ▪ ─── ▪ ▪ ▪ ─── ■ ▪ ─── □ ─── GA ─── ○ ── ○ ── ○ ─── v2.1       …
 6 features  due 31 Mar  Card capture    Refunds   Fraud rules  Decline     due 30 Jun  no date
                         2 wait for you  3 to approve  asks you  failed

Thin form
 HLD ── Beta ── ■▪┆▪ ── ▪▪▪ ── ■▪ ── □ ── GA ── ○ ── ○ ── ○ ── v2.1          Clear view   …
```
- Layout notes: a mark is 9px with a 2px radius, and the marks of one feature have a 4px gap. Connectors are 1px `--border-2`. The line is centred on the conversation. Details use the pop-up of the design system. Small words use the text tones `--accent-text`, `--ok-text`, `--live-text`, and `--warn-text`, and `--danger`, which have a contrast of at least 4.5 on `--bg-canvas` in both themes.

## UI contract boundary
- **Owned by the UI**: the two forms, the order and the folding of the stops, the kind and the words of each mark, the details, the menu, the dialog, the component filter with its kept state, and the refresh on events.
- **Delegated to backend (abstract)**:
  - `"get factory state"`, `"set factory autonomy (scope, level)"`, `"pause factory (reason)"`, `"resume factory"`, `"get factory settings"`, and the event `"factory changed"` — owned by `../core/FOR-factory-orchestrator.md`.
  - `"load factory spend (scope)"` and `"set factory limit (scope, limit)"` — owned by `../core/SPL-spend-and-limits.md`.
  - `"load hld index"`, `"load hld gaps"`, and the event `"hld index changed"` — owned by `../core/HLI-hld-index.md`.
  - `"load delivery milestones (refresh)"` and the event `"delivery source changed"` — owned by `../core/DSR-delivery-source.md`.
  - The event `"github delivery plan changed"` — owned by `../core/GDP-github-delivery-plan.md`.
  - The event `"github polling changed"` — owned by `../core/GPP-github-polling.md`.
  - The event `"project tree changed"` — owned by `../core/ASC-artifact-scanning.md`.
  - `"get factory brief (since)"`, `"set factory focus (focus)"`, and the event `"factory brief changed"` — owned by `../core/FBR-factory-brief.md`.

## Non-functional requirements
- The line holds no timer. It shows what its loaders last returned for the open project.
- The kind of a mark comes from the core status alone, so the line, the milestone view, and the brief never disagree.
