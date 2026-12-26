/**
 * The full reading of a spoken comment (`VOM-voice-mode.md` VOM-FR-VKVC,
 * VOM-FR-OXWR, VOM-FR-AQRM). Its phrases are in `./fullReading.test.ts`.
 */
import { describe, expect, it, vi } from "vitest";

const { api, audio, mic } = await vi.hoisted(() => import("../test/voiceVadMocks"));

vi.mock("../api", () => api);
vi.mock("../logging", () => ({ logDebug: vi.fn(), logInfo: vi.fn(), logWarn: vi.fn() }));
vi.mock("./playback", () => audio);
vi.mock("./capture", async (original) => ({
  ...(await original<typeof import("./capture")>()),
  openMicrophone: mic.open,
}));

import { getVoiceState } from "../state/voiceSession";
import {
  KEY,
  bench,
  change,
  comment,
  discussion,
  handle,
  openSession,
  settle,
  useVadBench,
} from "../test/voiceVadKit";
import {
  noteActivity,
  noteChunk,
  noteDiscussionChanged,
  readFullComment,
  setResponseMode,
  stopSpeech,
} from "./voiceController";
import { registerQuestionBlock } from "./voiceQuestions";

useVadBench();

const OFFER = "Two changes. Shall I read them?";
const TEXT = "First, the title. Then, the scope.";
const long = (id: string, spoken = OFFER) => ({
  ...comment(id),
  body: `<spoken>${spoken}</spoken>\n\n${TEXT}`,
});
const spoken = () => api.speakVoiceSegment.mock.calls.map((call) => (call as unknown[])[1]);

/** Voice mode with a reply that spoke its spoken part. */
async function replied(reply = long("r1")) {
  await openSession(handle({ targets: () => ["arch"] }));
  setResponseMode("voice");
  noteDiscussionChanged(discussion([reply]));
  await settle();
}

/** One whole utterance, whose chunks come while the author speaks. */
async function say(...chunks: string[]) {
  api.finishVoiceCapture.mockResolvedValueOnce(chunks.join(" "));
  noteActivity(change("speech_start"));
  noteActivity(change("speech_confirmed", { captureId: "c1", live: true }));
  chunks.forEach((text, index) => {
    noteChunk({ captureId: "c1", index, state: "chunk_end", text: null, code: null });
    noteChunk({ captureId: "c1", index, state: "chunk_transcript", text, code: null });
  });
  noteActivity(change("speech_end", { captureId: "c1" }));
  await settle();
}

describe("Read all of it", () => {
  it("VOM-FR-VKVC, VOM-FR-AQRM: speaks the whole text one time, and posts nothing", async () => {
    await replied();
    expect(getVoiceState().fullReading).toBe(true);
    readFullComment();
    await settle();
    expect(getVoiceState()).toMatchObject({ fullReading: false, playing: true });
    readFullComment();
    await settle();
    expect(spoken()).toEqual([OFFER, TEXT]);
    expect(bench.composer.post).not.toHaveBeenCalled();
  });

  it("VOM-FR-VKVC: a comment with no other text offers nothing, and the next message ends an offer", async () => {
    await replied(comment("r1"));
    expect(getVoiceState().fullReading).toBe(false);
    noteDiscussionChanged(discussion([comment("r1"), long("r2")]));
    await settle();
    expect(getVoiceState().fullReading).toBe(true);
    noteDiscussionChanged(discussion([comment("r1"), long("r2"), comment("h1", "human", "Ok.")]));
    expect(getVoiceState().fullReading).toBe(false);
  });

  it.each([
    ["Stop", () => stopSpeech()],
    ["response mode Text", () => setResponseMode("text")],
  ])("VOM-FR-AQRM: %s stops a full reading", async (_name, act) => {
    await replied();
    readFullComment();
    await settle();
    expect(spoken()).toEqual([OFFER, TEXT]);
    expect(getVoiceState().playing).toBe(true);
    act();
    expect(getVoiceState().playing).toBe(false);
  });
});

describe("a spoken yes to an offer", () => {
  it.each([[["Yes."]], [["Yes.", "Read all of it."]]])(
    "VOM-FR-OXWR: %j reads the comment, and it posts nothing and starts no turn",
    async (chunks) => {
      await replied();
      await say(...chunks);
      expect(spoken()).toEqual([OFFER, TEXT]);
      expect(bench.composer.post).not.toHaveBeenCalled();
      expect(api.dispatchSpeechTurn).not.toHaveBeenCalled();
    },
  );

  it("VOM-FR-OXWR: an utterance that goes on is a message, and its speech turn gets every word", async () => {
    await replied();
    await say("Yes.", "Change the title.");
    expect(bench.composer.post).toHaveBeenCalledWith("Yes. Change the title.");
    expect(api.dispatchSpeechTurn).toHaveBeenCalledWith(
      expect.objectContaining({ text: "Yes. Change the title." }),
    );
    expect(spoken()).toEqual([OFFER]);
  });

  it("VOM-FR-AQRM: while a question set stands, a yes answers it and reads nothing", async () => {
    await replied();
    const answer = vi.fn();
    const unregister = registerQuestionBlock(KEY, {
      setId: "q1",
      showing: () => ({ position: 1, text: "Which?", options: [] }),
      answer,
    });
    await say("Yes.");
    unregister();
    expect(answer).toHaveBeenCalledWith(1, "Yes.");
    expect(spoken()).toEqual([OFFER]);
  });

  it("VOM-FR-OXWR, VOM-FR-AQRM: a yes to another question, or after the reading, is a message", async () => {
    await replied(long("r1", "Shall I apply both?"));
    await say("Yes.");
    expect(bench.composer.post).toHaveBeenCalledTimes(1);

    noteDiscussionChanged(discussion([long("r1"), long("r2")]));
    await settle();
    readFullComment();
    await settle();
    await say("Yes.");
    expect(bench.composer.post).toHaveBeenCalledTimes(2);
  });
});
