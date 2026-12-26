/**
 * CTA-FR-RNUX: a comment that the author sent with **Comment only**.
 *
 * The composer marks the text for the time of its post, and each dispatch asks
 * here before it starts a turn. The mark travels beside the text, as the
 * transcript of a spoken comment does (`voice/spokenOriginal`), so no post
 * function of an owner surface needs an argument for it.
 */
const marked: string[] = [];

/** Mark `body` until the returned function is called. */
export function markCommentOnly(body: string): () => void {
  marked.push(body);
  return () => {
    const at = marked.indexOf(body);
    if (at !== -1) marked.splice(at, 1);
  };
}

/** Whether the comment `body`, which is being posted now, asks for no answer. */
export function isCommentOnly(body: string): boolean {
  return marked.includes(body);
}

/** CMS-FR-EAJZ: what a post adds to its command. */
export function commentOnlyArgs(body: string): { noAnswer?: true } {
  return isCommentOnly(body) ? { noAnswer: true } : {};
}
