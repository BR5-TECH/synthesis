/** EDR-FR-TOHN: the name of the file without its folder and its extension. */
export function defaultStreamName(fileName: string): string {
  const dot = fileName.lastIndexOf(".");
  return dot > 0 ? fileName.slice(0, dot) : fileName;
}
