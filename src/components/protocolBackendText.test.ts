import { describe, expect, it } from "vitest";

import { CARD, a2aBackend, acpBackend } from "../test/protocolBackendFixtures";
import {
  configFromForm,
  connectionEdited,
  connectionFromBackend,
  emptyConnection,
  errorCodeOf,
  formatVerifiedAt,
  suggestedSkill,
} from "./protocolBackendForm";
import { backendSummary, causeWords, protocolErrorMessage, stateLabel } from "./protocolBackendText";

// PAS-FR-DAPW, PAS-FR-RTYG, PAS-FR-SLNQ, PAS-FR-TWHM: the pure rules of the
// backend dialog, and its words.
describe("the words of the protocol backend surfaces", () => {
  it("SET-FR-BUDZ: a summary names the backend, its protocol, and the ACP transport", () => {
    expect(backendSummary(acpBackend())).toBe("Gemini coder · ACP · WebSocket");
    expect(backendSummary(acpBackend({ transport: "acp_http" }))).toBe("Gemini coder · ACP · HTTP");
    expect(backendSummary(acpBackend({ transport: "acp_stdio" }))).toBe("Gemini coder · ACP · Container");
    expect(backendSummary(a2aBackend())).toBe("Acme reviewer · A2A");
  });

  it("PAS-FR-KVMI, PAS-FR-OYCL: each state and each cause in words", () => {
    expect(stateLabel("verified")).toBe("Verified");
    expect(stateLabel("unverified")).toBe("Not verified");
    expect(causeWords("not_verified")).toBe("not verified");
    expect(causeWords("stage_not_bound")).toBe("not bound to this stage");
    expect(causeWords("skill_missing")).toBe("the skill is missing from the card");
    expect(causeWords("streaming_unsupported")).toBe("the agent does not stream");
  });

  it("PAS-FR-DAPW: every typed failure reads in its own words, never as its code", () => {
    const codes = [
      "url_empty",
      "url_invalid",
      "image_empty",
      "command_empty",
      "auth_unsupported",
      "token_malformed",
      "token_missing",
      "wrong_config_kind",
      "unknown_skill",
      "not_an_a2a_agent",
      "protocol_version_unsupported",
      "unreachable",
      "rejected",
      "timed_out",
      "keychain_unavailable",
      "protocol_error",
      "not_found",
      "name_empty",
      "name_taken",
    ];
    const words = codes.map((code) => protocolErrorMessage(code));
    codes.forEach((code, i) => expect(words[i]).not.toContain(code));
    expect(new Set(words).size).toBe(codes.length);
  });

  it("PAS-FR-DAPW: a failure with a detail names the detail the backend chose", () => {
    expect(protocolErrorMessage("image_unavailable:no such image")).toBe(
      "The container could not start: no such image",
    );
    expect(protocolErrorMessage("env_var_invalid:3")).toMatch(/entry 3 is not written as NAME=value/);
    expect(protocolErrorMessage("env_var_reserved:HOME")).toMatch(/^HOME is set by Synthesis/);
    expect(protocolErrorMessage(new Error("timed_out"))).toMatch(/did not answer in time/);
  });

  it("PAS-FR-TWHM: a log field holds the code of a failure and none of its detail", () => {
    expect(errorCodeOf("tls_untrusted:expired:agents.acme.dev")).toBe("tls_untrusted");
    expect(errorCodeOf("image_unavailable:pull access denied for secret/repo")).toBe("image_unavailable");
    expect(errorCodeOf(new Error("unreachable"))).toBe("unreachable");
    expect(errorCodeOf(undefined)).toBe("unknown");
  });
});

describe("the Connection group as data", () => {
  it("PAS-FR-DAPW: an A2A form gives a URL config, and an empty bearer field keeps the stored token", () => {
    const form = connectionFromBackend(a2aBackend());
    expect(form.secret).toBe("");
    expect(configFromForm(form)).toEqual({
      protocol: "a2a",
      transport: "a2a_jsonrpc",
      url: "https://agents.acme.dev",
      auth: { kind: "bearer" },
    });
    expect(configFromForm({ ...form, secret: "tok-1234" }).auth).toEqual({ kind: "bearer", secret: "tok-1234" });
  });

  it("PAS-FR-HSLB: a container sends no auth, and lines become entries", () => {
    const form = {
      ...emptyConnection(),
      protocol: "acp" as const,
      acpTransport: "acp_stdio" as const,
      image: " goose:1 ",
      command: "goose\n\n acp \n",
      envVars: "A=1\n\nB=2",
      authKind: "bearer",
      secret: "kept-out",
    };
    expect(configFromForm(form)).toEqual({
      protocol: "acp",
      transport: "acp_stdio",
      image: "goose:1",
      command: ["goose", "acp"],
      envVars: ["A=1", "B=2"],
      auth: { kind: "none" },
    });
  });

  it("PAS-FR-RTYG: a new backend is always edited; a stored one only where a connection value differs", () => {
    expect(connectionEdited(emptyConnection(), null)).toBe(true);
    const stored = acpBackend();
    const form = connectionFromBackend(stored);
    expect(connectionEdited(form, stored)).toBe(false);
    // The name is no connection value: it changes through the settings.
    expect(connectionEdited({ ...form, name: "Other" }, stored)).toBe(false);
    expect(connectionEdited({ ...form, url: `${form.url} ` }, stored)).toBe(false);
    expect(connectionEdited({ ...form, url: "wss://other" }, stored)).toBe(true);
    expect(connectionEdited({ ...form, acpTransport: "acp_http" }, stored)).toBe(true);
    expect(connectionEdited({ ...form, authKind: "bearer" }, stored)).toBe(true);
    expect(connectionEdited({ ...form, secret: "x" }, stored)).toBe(true);
    const box = acpBackend({ transport: "acp_stdio", url: null, image: "goose:1", command: ["goose"], envVars: ["A=1"] });
    const boxForm = connectionFromBackend(box);
    expect(connectionEdited({ ...boxForm, command: "goose\n" }, box)).toBe(false);
    expect(connectionEdited({ ...boxForm, envVars: "A=2" }, box)).toBe(true);
  });

  it("PAS-FR-SLNQ: a suggestion is the first skill with a tag that names the stage, in any case", () => {
    expect(suggestedSkill(CARD, "review")?.id).toBe("review-change");
    expect(suggestedSkill(CARD, "work")).toBeNull();
    const coding = {
      ...CARD,
      skills: [...CARD.skills, { ...CARD.skills[0], id: "code", name: "Code", tags: ["CODING"] }],
    };
    expect(suggestedSkill(coding, "work")?.id).toBe("code");
    expect(suggestedSkill(null, "work")).toBeNull();
  });

  it("PAS-FR-DAPW: the verification time reads as a local date and minute, and a bad one reads as nothing", () => {
    expect(formatVerifiedAt("2026-12-18T14:02:00")).toBe("2026-12-18 14:02");
    expect(formatVerifiedAt("not a time")).toBeNull();
    expect(formatVerifiedAt(null)).toBeNull();
  });
});
