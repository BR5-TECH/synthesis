/**
 * The restricted proof viewer (`MGD-merge-decision.md` MGD-FR-FCUO,
 * `GRU-graduation-runs.md` GRU-FR-GEAT): the proof of delivery of a run in a
 * frame that runs no script, loads no remote resource, and submits no form.
 *
 * The page is agent output (`POD-proof-of-delivery.md`). The frame has an
 * empty `sandbox`, so no script runs and no form submits. A content security
 * policy in the page head allows only inline styles and data images, so no
 * network load starts. Each link opens a new browsing context, which the
 * sandbox refuses, so a link does not navigate the frame.
 */

/** The policy of the page: inline styles and inlined images alone. */
export const PROOF_CSP =
  "default-src 'none'; img-src data:; style-src 'unsafe-inline'; font-src data:; form-action 'none'";

const GUARD = `<meta http-equiv="Content-Security-Policy" content="${PROOF_CSP}"><base target="_blank">`;

/** The page with the guard first in its head. */
export function restrictedProofDocument(html: string): string {
  const head = /<head[^>]*>/i.exec(html);
  if (head) {
    const at = head.index + head[0].length;
    return html.slice(0, at) + GUARD + html.slice(at);
  }
  const root = /<html[^>]*>/i.exec(html);
  if (root) {
    const at = root.index + root[0].length;
    return `${html.slice(0, at)}<head>${GUARD}</head>${html.slice(at)}`;
  }
  return `<head>${GUARD}</head>${html}`;
}

/** The size of a page in words: bytes, KB, or MB. */
export function proofSize(bytes: number): string {
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  if (bytes >= 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${bytes} bytes`;
}

/**
 * MGD-FR-VNKF: the address of the link that a click in the page activates, or
 * null where the click is on no link. The click never navigates the frame.
 */
export function linkOfClick(event: Pick<MouseEvent, "target" | "preventDefault">): string | null {
  const target = event.target as { closest?: (selector: string) => Element | null } | null;
  const anchor = target?.closest?.("a[href]") ?? null;
  if (!anchor) return null;
  event.preventDefault();
  return anchor.getAttribute("href");
}

/** MGD-FR-VNKF: a link to the web, which the system browser can open. */
export function isWebLink(href: string): boolean {
  return /^https?:\/\/./i.test(href);
}

export function ProofViewer({
  html,
  title,
  onLink,
}: {
  html: string;
  title: string;
  /**
   * MGD-FR-VNKF: a link of the page was activated. Where it is given, the
   * frame shares the origin of the window so the window can read the click;
   * the page still runs no script and loads nothing from the network.
   */
  onLink?: (href: string) => void;
}) {
  const attach = (frame: HTMLIFrameElement | null) => {
    const doc = frame?.contentDocument;
    if (!doc || !onLink) return;
    doc.addEventListener("click", (event) => {
      const href = linkOfClick(event);
      if (href !== null) onLink(href);
    });
  };
  return (
    <div className="proof-viewer" data-testid="proof-viewer">
      <p className="proof-viewer__note">This page is agent output. Scripts and network loads are off.</p>
      <iframe
        className="proof-viewer__frame"
        title={title}
        sandbox={onLink ? "allow-same-origin" : ""}
        referrerPolicy="no-referrer"
        srcDoc={restrictedProofDocument(html)}
        onLoad={(e) => attach(e.currentTarget)}
        data-testid="proof-viewer-frame"
      />
    </div>
  );
}
