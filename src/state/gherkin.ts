/**
 * `EDT-editor.md` EDT-FR-QHVR, EDT-FR-GKWT and `MIV-map-issue-view.md`
 * MIV-FR-EDFS: what makes a fence a Gherkin fence, and which kind of keyword a
 * keyword token is.
 *
 * The grammar itself is registered in `syntaxHighlight.ts`. This module only
 * reads its output, so the rich surfaces and the issue view give a scenario the
 * same treatments.
 */
import { fenceLanguage, type TokenRole } from "./syntaxHighlight";

/** The two kinds of Gherkin keyword (EDT-FR-GKWT). */
export type GherkinKeywordKind = "structure" | "step";

/** EDT-FR-QHVR: the fence languages that name the Gherkin grammar. */
const GHERKIN_FENCES: ReadonlySet<string> = new Set(["gherkin", "feature"]);

/**
 * EDT-FR-GKWT: the structure keywords, with the English dialect aliases that the
 * grammar knows. The grammar gives each of them the keyword role.
 */
const STRUCTURE_KEYWORDS: ReadonlySet<string> = new Set([
  "Feature",
  "Rule",
  "Background",
  "Scenario",
  "Example",
  "Scenario Outline",
  "Scenario Template",
  "Examples",
  "Scenarios",
  "Business Need",
  "Ability",
]);

/** EDT-FR-GKWT: the step keywords. */
const STEP_KEYWORDS: ReadonlySet<string> = new Set(["Given", "When", "Then", "And", "But", "*"]);

/**
 * EDT-FR-QHVR: true when a fence info string names the Gherkin grammar. The
 * comparison ignores letter case, as the fence language resolution does.
 */
export function isGherkinFence(info: unknown): boolean {
  if (typeof info !== "string") return false;
  const language = fenceLanguage(info);
  return language !== null && GHERKIN_FENCES.has(language);
}

/**
 * EDT-FR-GKWT: the kind of a token of a Gherkin fence, or null when it is not a
 * keyword. Only a token with the keyword role can be a keyword.
 */
export function gherkinKeywordKind(role: TokenRole, text: string): GherkinKeywordKind | null {
  if (role !== "keyword") return null;
  if (STRUCTURE_KEYWORDS.has(text)) return "structure";
  if (STEP_KEYWORDS.has(text)) return "step";
  return null;
}

/**
 * The class names of one token of a Gherkin fence, on every surface: the token
 * role, and for a keyword (EDT-FR-GKWT) or a comment line (EDT-FR-CMLB) the
 * Gherkin treatment too.
 */
export function gherkinTokenClass(role: TokenRole, text: string): string {
  if (role === "comment") return "hl hl--comment hl--gherkin-comment";
  const kind = gherkinKeywordKind(role, text);
  return kind === null ? `hl hl--${role}` : `hl hl--${role} hl--gherkin-${kind}`;
}
