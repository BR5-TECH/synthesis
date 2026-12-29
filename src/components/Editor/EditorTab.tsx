/**
 * The Editor as a tab of the main viewport. While its column shows the
 * Dashboard conversation (`DDS-task-discussion.md` DDS-FR-BYRP), a question
 * about an edit or about a step of a diagram goes to that conversation
 * (`PCR-prompt-change-review.md` PCR-FR-LKWR), and opens no thread.
 */
import { useMemo } from "react";

import { useDefaultAgentName } from "../../state/defaultAgentName";
import { useEditorView } from "../../state/editorViews";
import { editorImageHost } from "../documentImages";
import { focusConversationComposer } from "../Dashboard/talk/focusComposer";
import { subjectRoutes } from "../Dashboard/side/subjectRoutes";
import { Editor } from "./index";
import type { EditorHunkHost } from "./hunkHost";
import type { EditorProps } from "./props";

export function EditorTab(props: EditorProps) {
  const path = props.artifactId ?? "";
  const view = useEditorView(path);
  const agentName = useDefaultAgentName();
  const hunkHost = useMemo<EditorHunkHost | undefined>(
    () => (view === "project" ? { ...subjectRoutes(path, focusConversationComposer), agentName } : undefined),
    [view, path, agentName],
  );
  // EDT-FR-OFQM: the images of a project file.
  const imageHost = useMemo(() => (path ? editorImageHost(path) : undefined), [path]);
  return <Editor imageHost={imageHost} {...props} hunkHost={hunkHost} />;
}
