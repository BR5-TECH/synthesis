/** The folder of the author that holds a task, from the path of the task on the branch. */
export function folderOfTask(path: string): string | null {
  const parts = path.split("/");
  const root = parts.lastIndexOf("drafts");
  const folder = parts.slice(root + 1, -1).join("/");
  return folder === "" ? null : folder;
}
