## Intent

Make the Dashboard chat agree with discussions, and let its agent create work. Three problems: **Stop** and **Retry** are text buttons, the Dashboard composer differs from the discussion composer, and the Dashboard agent cannot create plan items or tasks. User: the author of a project.

## User journey

- As an author, while an agent works, I press a Stop icon in the Dashboard chat or in a discussion, and the agent stops.
- As an author, when an agent reply fails, I press a Retry icon in the Dashboard chat or in a discussion, and the agent answers again.
- As an author, I write in the Dashboard chat with the same composer as in a discussion, so that I learn one behaviour.
- As an author, I ask the Dashboard agent to plan work. It proposes plan items and their tasks, I accept them in the Dashboard chat, and they are created.
- As an author, I ask the Dashboard agent for a task that needs no plan item. It proposes the task with its name and full prompt, I accept it, and the task is in the project.

## Requirements

### Stop and Retry icons

- The control that stops an agent turn and the control that retries a failed agent reply are icon buttons, with no visible text. This applies to the Dashboard chat and to each surface that shows a discussion.
- Each icon button has a tooltip and an accessible name that says `Stop` or `Retry`, works by keyboard, and shows its focus.
- The two controls look and behave the same on all these surfaces. When they show and what they do does not change. A failed reply stays clearly different from a delivered reply and from a pending reply.
- This replaces the present rule that Retry is a labelled text control (`CMT-comments.md`).
- Other Stop and Retry controls, for example for voice mode, are out of scope.

### Composer

- The Dashboard chat uses the discussion composer: the same layout, style, keys, growth from one to five lines and then scroll, attachments, and mention picker. Attach is before the text, and the microphone and Send are after it, on the same line. The control that discards the written text is available on the same terms as in a discussion.
- This replaces the Dashboard rule that puts the controls in a row under the text (`DSH-FR-NSQF`).
- The Dashboard keeps its own texts and features: the placeholders, the subject chip, the note that the author can write while the agent works, and voice mode.
- This applies to each place that shows the composer of the Dashboard conversation, also the small agent window.

### Tools of the Dashboard agent

- The Dashboard agent has each tool that the specifications give to a discussion turn for plan work, the plan read and plan proposal tools included (`CVL-FR-HDQY`, `CVL-FR-RWQB`). Today it does not have them. This is a defect.
- This is true for each model and each agent runtime that can answer in the Dashboard chat.
- The Dashboard agent can propose plan items, tasks of new or existing plan items, and standalone tasks with no plan item. A standalone task is also possible in a project with no delivery plan.
- Each item is a proposal that the author accepts or rejects in the Dashboard chat. Nothing is created before the author accepts.
- When the delivery plan is not available, the agent says so and gives the reason.

## Expected deliverables

- Stop and Retry are icon buttons in the Dashboard chat and in discussions.
- The Dashboard chat and the small agent window use the discussion composer.
- The Dashboard agent can propose plan items, their tasks, and standalone tasks.
- Definition of done:
  - Each user journey above works as written.
  - No surface with a discussion shows Stop or Retry of an agent reply as text.
  - A message of more than five lines in the Dashboard composer scrolls, and Ctrl+Enter or Cmd+Enter sends it.
  - In a project with a delivery plan, the author gets a new feature with a task from the Dashboard chat only.
  - In a project with no delivery plan, the author gets a standalone task from the Dashboard chat only.
  - The specifications state the new behaviour.