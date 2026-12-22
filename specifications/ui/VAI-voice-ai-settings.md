# Voice AI settings

**Spec code:** `VAI`
**HLD:** VO-3

## Intent
Voice AI is the section of the Settings window where the author chooses the speech provider, the Push-to-Talk key, how VAD hears them, and the microphone and speaker that voice uses. A person who wants to talk with an agent must tell Synthesis which service turns speech into text and text into speech. That service is separate from the AI that answers. So the section has its own keys, and it is not a third level of `AII-ai-integrations.md`. Verification tells the author what a server can do, because two servers with the same address format can offer very different routes. A test sound and a microphone level let the author check the devices with no provider, so a device fault and a provider fault look different. Out of scope: voice activity detection on a server or a provider, an OS-wide hotkey, and the voice of an agent, which the persona editor holds (`AGT-agents.md` AGT-FR-DIVM).

## Functional requirements

### The section

1. **VAI-FR-CEJC** The Global group of the Settings window holds a **Voice AI** section (`GLS-global-settings.md` GLS-FR-03). It populates from "list voice ai integrations" when it opens.
2. **VAI-FR-IDIV** The section has one tab per provider, in this order: OpenAI, OpenRouter, Custom. Each tab configures its provider independently.
3. **VAI-FR-UJNQ** A tab holds a base URL field, a key field, an STT model field, a TTS model field, a default voice control (VAI-FR-KWSN on Custom, a field on the other tabs), a speech speed control, and a speaking style field.
4. **VAI-FR-QARI** Each action applies at once, so the section has no dirty state (`GLS-global-settings.md` GLS-FR-10).
5. **VAI-FR-KWOT** Before any provider is verified, the section states that voice mode needs a verified provider.
6. **VAI-FR-BSDN** While the section is open, a `voice-ai-changed` event refreshes each tab that has no candidate edit.

### Keys and verification

7. **VAI-FR-LLAE** The key field is never filled. It shows the masked hint as its placeholder, and an empty field verifies with the stored key.
8. **VAI-FR-ZYEZ** On Custom, the key field is optional, and it says so.
9. **VAI-FR-MJCA** A Verify action calls "verify voice ai integration" with the values of the tab. The action is disabled while the call runs.
10. **VAI-FR-JSNS** The tab states that verification sends short real requests and that a provider can charge for them.
11. **VAI-FR-MFGW** While Custom verification runs, the tab states that it waits for the server, which can load a model first.
12. **VAI-FR-TOLC** Editing the base URL, key, STT model, or TTS model returns the tab to the unverified state and calls no operation.
13. **VAI-FR-HJHX** The status line shows the time of the last verification or the typed failure, in a message for each code of `../core/VOP-voice-ai-providers.md` VOP-FR-DBDI.
14. **VAI-FR-OFNT** After verification, the tab shows one line for the detected capabilities: live or turn-based transcription with its rate, or file transcription, and the speech route.
15. **VAI-FR-LWCD** Where the server refused a model on its Realtime route (`../core/VOP-voice-ai-providers.md` VOP-FR-AVXY), the tab shows the server's message.
16. **VAI-FR-GZOH** An Activate action calls "set active voice ai integration". It is enabled only while the tab is verified.
17. **VAI-FR-AWEA** A Clear action calls "clear voice ai integration".

### Routes and models

18. **VAI-FR-HQCG** The transcription and speech selectors offer only the routes in the detected capabilities. A change calls "set voice ai routes" at once.
19. **VAI-FR-OLNG** Before verification, the route selectors are disabled and state that verification finds the routes.
20. **VAI-FR-PKZY** When the selected transcription route is not live, the tab states that the text appears after recording ends.
21. **VAI-FR-WNVT** The STT and TTS model fields accept free text and suggest the result of "list voice ai models". A failed list leaves them as plain fields.
22. **VAI-FR-ZEZK** The Custom base URL field shows `http://localhost:8080` as its placeholder.
23. **VAI-FR-EEMC** On Custom, an empty TTS model is valid, and the tab states that spoken replies stay off.
24. **VAI-FR-NIWH** When the speech route is a `llamacpp` Realtime route, the tab states that agent voices have no effect on it and that the `/tts` route takes a voice.
25. **VAI-FR-OJBE** The default voice field calls "set voice ai default voice" when it loses focus with a changed value. It offers the provider's voices where a list exists.
25. **VAI-FR-KWSN** On Custom, the default voice control is two selectors. **Voice** offers `Server default`, `Female`, `Male`, and `Other name…`. `Other name…` shows a text field for the name. **Voice language** offers `None` and these languages: `american-english`, `arabic`, `british-english`, `chinese`, `danish`, `dutch`, `english`, `finnish`, `french`, `german`, `greek`, `hebrew`, `italian`, `japanese`, `korean`, `polish`, `portuguese`, `spanish`, `swedish`, `turkish`. It is disabled for `Server default` and for `Other name…`. A change of a selector calls "set voice ai default voice" at once, and the name field calls it when it loses focus with a changed value.
    - *Why:* The speech route of a local server such as Ollama with LFM3-Audio takes a voice as a sex and an optional language, and it gives no list of voices. A free-text field hides that.
25. **VAI-FR-PMDX** The voice name of the two selectors is `""` for `Server default`, `female` or `male` with the language `None`, and `<sex>-<language>` with a language, for example `female-polish`. A stored name of that form shows in the two selectors. Each other non-empty stored name shows as `Other name…` with the name in its field.
25. **VAI-FR-USDR** The speech speed control offers 50% to 200% in steps of 10%, and 100% is the default. A change calls "set voice ai speech options" at once. The speaking style field takes free text of at most 200 characters, and it calls the same operation when it loses focus with a changed value.
25. **VAI-FR-EIHC** After verification, when `speech_speed` is not `server`, the tab states: `This server cannot change speed. Playback changes speed and pitch.` When `speech_instructions` is false, it states: `This server does not support a speaking style.`

### Test

25. **VAI-FR-HTVQ** A tab holds a **Hold to test** control below the speaking style field, with the line `Hold, speak, and release. You hear what you said in the voice of this tab.` The control is enabled when the saved record of the tab is verified and the tab holds no unsaved candidate edit (VAI-FR-BSDN). Otherwise it is disabled and states `Verify this provider first.` The test uses the provider of the tab, also when another provider is active (`../core/VOP-voice-ai-providers.md` VOP-FR-TPXA), with the saved default voice, speed, and speaking style of the tab.
    - *Why:* An author hears a voice and checks the microphone before voice mode starts, and compares two providers before one becomes active.
25. **VAI-FR-ZCMB** A press opens the microphone and starts a capture through "start voice capture" with the provider of the tab. Audio goes out through "append voice capture", and a release finishes the capture through "finish voice capture". The control states `Listening…`, then `Transcribing…`. Then the tab shows the transcript and states `Speaking…` while "speak voice segment" speaks the transcript with the provider of the tab. An empty transcript states `Nothing was heard. Hold the control while you speak.` and nothing is spoken.
25. **VAI-FR-NWRL** A hold of the test ends as a hold of voice mode does (`VOM-voice-mode.md` VOM-FR-FZJY): on a release anywhere in the window, on a lost pointer capture, on the release of Space or Enter, and when the control is disabled or goes away. A hold ends after 15 seconds. A release before the capture opens discards the capture, and no capture stays open. A move to another tab and the close of the window cancel the capture and the speech through "cancel voice capture" and "cancel voice speech", and close the microphone.
25. **VAI-FR-YBQE** A new press stops a test that still speaks. A failure shows its message (VAI-FR-HJHX), and the microphone closes.
25. **VAI-FR-SKOF** The test posts no comment, reaches no agent, and translates nothing. The transcript goes when the tab changes. A log record of the test holds the provider, counts, and codes, and no text.

### Push-to-Talk

26. **VAI-FR-HVNJ** The section holds a Push-to-Talk behaviour control, labelled as applying to Push-to-Talk only, with two values: **Hold** and **Toggle**. The default is Hold. It saves through `patchAppPreferences`.
27. **VAI-FR-RASA** The section holds a hotkey capture control, labelled as applying to Push-to-Talk only. The default hotkey is `Ctrl+Shift+Space`. A control to restore the default is present.
28. **VAI-FR-FRJY** A captured hotkey holds at least one modifier, or it is a function key. The control refuses each other chord with an inline message.
29. **VAI-FR-BGBL** The control refuses a chord the application already binds, on Ctrl or Cmd: Z, Shift+Z, X, C, V, A, S, F, R, Q, J, K, Backslash, Enter; and Alt+Up, Alt+Down. It names the reason inline.
30. **VAI-FR-WOCD** With Hold behaviour, the control refuses a chord that holds Cmd. Choosing Hold while the stored chord holds Cmd restores the default hotkey and states this inline.
    - *Why:* macOS does not report `keyup` of a key released while Cmd is held, so a held recording never ends.
31. **VAI-FR-AVBR** A change of behaviour or hotkey reaches the main window through the app-preferences change event, with no restart. A change of a VAD setting reaches an open session from its next utterance, with no restart. A change of a device or of echo cancellation reaches the main window through the same event (`VOM-voice-mode.md` VOM-FR-OGFM).

### VAD

32. **VAI-FR-MHHE** The section holds a **Silence timeout** control. Its range is 0.5 s to 5 s, in steps of 0.1 s. The default is 1.5 s.
33. **VAI-FR-ACFG** The section holds a **Sensitivity** control with three levels: Low, Medium, and High. The default is Medium.
34. **VAI-FR-NWOW** Both controls save through `patchAppPreferences`, and they apply at once.
35. **VAI-FR-MZZU** Both controls state that they apply to VAD only.
36. **VAI-FR-WVEV** A stored Silence timeout out of range shows clamped to the range.

### Spoken language

37. **VAI-FR-RGPV** The section holds a **Spoken language** control with `Auto`, the languages of the table by English name (`../core/VOP-voice-ai-providers.md` VOP-FR-IRZC), and `Other…`. `Other…` shows a text field of at most 40 characters. The control saves `voice_spoken_language` through `patchAppPreferences`.
38. **VAI-FR-JPZK** The control states: `Your speech is translated into the language of the document before it posts.` With a spoken language set, it also states: `Agents speak to you in this language.`

### Audio devices

39. **VAI-FR-WNCL** The section holds an **Audio devices** group with a Microphone selector, a Test microphone control, a Speaker selector, a Play test sound control, and an Echo cancellation toggle. The group applies to voice mode and to Hold to test, and it needs no verified provider.
40. **VAI-FR-XADO** The Microphone selector offers `System default` and each audio input of `enumerateDevices`, by label. A change saves `voice_input_device` through `patchAppPreferences` at once. The list reads again on `devicechange`. A saved device that is not present shows selected as `<label> (not connected)`.
41. **VAI-FR-XOOE** When the device list gives no labels, the group shows an **Allow microphone access** action. It opens the microphone one time, closes it, and reads the list again.
    - *Why:* the WebView gives device labels only after the microphone is allowed.
42. **VAI-FR-ZIFX** The Test microphone control is a toggle. While it is on, it opens the selected microphone with the saved echo cancellation and shows a live level meter. It turns off on a second press, on a change of the microphone, and when the section closes, and then the microphone closes.
43. **VAI-FR-YTLU** Where the WebView has `AudioContext.setSinkId`, the Speaker selector offers `System default` and each audio output, by label, and a change saves `voice_output_device` at once. Otherwise it shows `System default`, disabled, with the line `Voice plays through the system output. Change it in the system sound settings.`
44. **VAI-FR-BPUR** **Play test sound** plays a tone of about 1 second through the playback of voice mode and the selected speaker (`VOM-voice-mode.md` VOM-FR-KKNN). It calls no provider. It states `Playing…` while the tone plays, and a failure states `The test sound could not play. See the log for details.`
45. **VAI-FR-KXFA** The Echo cancellation toggle saves `voice_echo_cancellation` through `patchAppPreferences` at once, and it is on by default. It states `Turn off when you use headphones and the agent's voice is too quiet. With speakers, the agent can hear itself.`
46. **VAI-FR-NLYF** Hold to test uses the saved microphone, the saved speaker, and the saved echo cancellation (`VOM-voice-mode.md` VOM-FR-EQQV, VOM-FR-KKNN, VOM-FR-OGFM). The test and Play test sound log as voice mode playback does (`VOM-voice-mode.md` VOM-FR-EPBL).

## Wireframes

```
Voice AI
[ OpenAI ] [ OpenRouter ] [ Custom ]

Base URL   [ http://localhost:8080                ]
Key        [ •••• (optional)                      ]
STT model  [ voxtral-mini-4b-realtime          v  ]
TTS model  [ lfm3-audio                        v  ]
Voice      [                                      ]
Speed      [ 100% v ]
Style      [ Calm, slow, warm                     ]
[ Hold to test ]  Hold, speak, and release. You hear what you said in the voice of this tab.
                  "Hello, can you hear me?"  Speaking…
Verification sends short real requests. A provider can charge for them.
[ Verify ]  [ Activate ]  [ Clear ]
Verified 14:02. Live transcription, 16 kHz. Speech: Realtime.
Transcription [ Realtime v ]   Speech [ Realtime v ]

Push-to-Talk
Behaviour  ( ) Hold  ( ) Toggle
Hotkey     [ Ctrl+Shift+Space ]  [ Restore default ]

VAD
Silence timeout  ---o-------  1.5 s
Sensitivity      ( ) Low  ( ) Medium  ( ) High

Audio devices
Microphone  [ MacBook Pro Microphone          v ]  [ Test microphone ]  |||||||....
Speaker     [ System default                  v ]  [ Play test sound ]
Echo cancellation  [x]  Turn off when you use headphones and the agent's voice is too quiet.
```

## UI contract boundary
- **Owned by the UI**: the tabs, candidate field values, the unverified state after an edit, hotkey capture and its refusals, and all messages.
- **Delegated to backend (abstract)**: "list voice ai integrations", "verify voice ai integration", "set voice ai routes", "set voice ai default voice", "set voice ai speech options", "set active voice ai integration", "clear voice ai integration", "list voice ai models", "list voice ai voices", "start voice capture", "append voice capture", "finish voice capture", "cancel voice capture", "speak voice segment", "cancel voice speech", each owned by `../core/VOP-voice-ai-providers.md`; "save app preferences", owned by `../core/GSS-global-settings-storage.md`.

## Non-functional requirements
- Each control has an accessible name, and each is operable from the keyboard.
- The hotkey capture control takes keys only while it has focus, and Escape leaves it unchanged.
- No key reaches the webview after the call that submits it.
