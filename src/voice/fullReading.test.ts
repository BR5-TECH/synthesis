import { describe, expect, it } from "vitest";

import { endsWithReadOffer, fullReadingOf, OFFER_WORDS, takesReadOffer } from "./fullReading";
import { FILLER_PHRASES } from "./voiceFillerPhrases";

describe("the full reading of a comment", () => {
  it("VOM-FR-OXWR: each language of the fillers has its phrases", () => {
    expect(Object.keys(OFFER_WORDS)).toEqual(Object.keys(FILLER_PHRASES));
  });

  it.each([
    ["yes", true],
    ["Yes, please.", true],
    ["Read all of it!", true],
    ["Да, прочитай всё.", true],
    ["Oui, s'il te plaît.", true],
    ["はい、読んでください。", true],
    ["네, 읽어 주세요.", true],
    // Another utterance is a message.
    ["Yes, but change the title", false],
    ["Read the spec of the search", false],
    ["no", false],
    ["", false],
  ])("VOM-FR-OXWR: %j takes the offer: %s", (utterance, takes) => {
    expect(takesReadOffer(utterance)).toBe(takes);
  });

  it.each([
    ["The spec needs two changes. Do you want me to read them?", true],
    ["Готово. Прочитать всё?", true],
    ["Fertig. Soll ich alles vorlesen?", true],
    ["準備できました。全部読みましょうか？", true],
    ["Do you want me to apply both?", false],
    ["Is the README ready?", false],
    ["Should I leave it as it is?", false],
    ["¿Quieres que lo lea todo?", true],
    ["I read it. Do you agree?", false],
    ["I can read it to you.", false],
  ])("VOM-FR-OXWR: %j ends with an offer to read: %s", (spoken, offers) => {
    expect(endsWithReadOffer(spoken)).toBe(offers);
  });

  it.each([
    ["the text beside the tag", "<spoken>Two changes.</spoken>\n\n- **One**\n- Two", "One\nTwo"],
    ["the tag alone", "<spoken>Done.</spoken>", null],
    ["the same words again", "<spoken>Done.</spoken>\nDone", null],
  ])("VOM-FR-VKVC: a full reading speaks %s", (_name, body, expected) => {
    expect(fullReadingOf(body)).toBe(expected);
  });
});
