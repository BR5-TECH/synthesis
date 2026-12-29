---
name: proof-of-delivery
description: Write the proof of delivery of finished work - one self-contained HTML page that shows a person who does not read code what changed and how the product behaves now, with pictures of the before and the after. Use it in the proof turn of an implementation run.
---

# Proof of delivery

The proof of delivery shows what a piece of work changed. The reader uses the product and does not read code. After the page, the reader can say to another person: "Before, this happened. Now, that happens."

The pictures carry the page. The text explains the pictures. The reader has a separate view for the changed code, so the page holds none of it.

## Find the story first

Do not start from the changed files. Answer these questions for yourself before you write:

1. Who notices the change, and in which situation?
2. What happened in that situation before? What was bad about it?
3. What happens now?
4. What else is different, also a thing that the reader does not expect?

Then select the 1 to 4 changes that matter to the reader. Each one gets one comparison. Leave the small ones out, or give each one a line in "What you will notice".

## The parts of the page

Put these parts on the page, in this order:

1. **Headline.** One sentence that says what is different now. "New AI models appear by themselves after a restart", not "Proof of delivery: model list refresh".
2. **Summary.** 2 or 3 sentences: the problem before, and what happens now.
3. **Before and after.** The main part. For each selected change: a short title, one sentence that says when this happens in daily use, and the comparison. Before is on the left, now is on the right.
4. **What you will notice.** At most 6 short points: the other effects that a person meets in daily use. Leave out rare cases.
5. **Good to know.** At most 6 short points: what was not done, what nobody tried in real use, what the reader must do or watch, and the result of the review. Give the limits honestly and in plain words. Leave out each point that has no effect for the reader, such as a check that did not run in your environment, or the way you took the pictures.

Write at most 1500 words on the whole page, the labels in the pictures included. A person reads it in 5 to 7 minutes. This is a limit and not a goal: a small change needs a short page. Use the room of a large change to explain its situations and its effects, and not to add technical detail. The headline, the summary, and the first comparison alone tell the reader what changed.

## Select the picture

| What changed | The comparison |
| --- | --- |
| A screen looks different or reacts differently | Screenshots of the same screen in the same situation |
| A process has other steps, or decides differently | Two flowcharts |
| The parties talk in another order, or a new party takes part (a person, the product, a service, another computer) | Two sequence diagrams |
| A rule gives another result in some situations | A table: situation, before, now |
| Something is new, and nothing did the job before | On the left, how a person did the job until now. On the right, the new way |
| No user sees the change (a tool, a check, a cleanup) | One flowchart pair of what is better for the team, and the sentence "You will see no difference when you use the product" |

- A page has at least 1 comparison with pictures. A table alone is not enough, except where the change is only a rule.
- When a change has a screen and a process, show both. The one that explains the whole change in one look comes first.
- Both sides show the same situation with the same example. Keep the equal steps equal, word for word, so that the eye finds the difference.
- The two sides end differently for the reader. Where both end the same, make no comparison: write one line in "What you will notice".
- Mark the difference with a word (`New`, `Changed`, `Gone`), and not only with a colour. Give the mark only to a step that is really different from the other side.
- Use 3 to 7 steps for each flowchart, and at most 4 parties for a sequence diagram. A step says what a person sees or does, or what the product does: "Synthesis asks the provider for its models", not "refresh_models() runs".

## What is not on the page

- No diff, no code, and no text of a specification.
- No file name, no requirement id, no commit id, no name of a function, an event, or a setting key.
- No list of tests and no count of files or lines.
- No sentence about how you made the page, and none about the input that you received.
- No secret, token, password, or real data of a user, also not inside a screenshot.

Write for the reader:

| Do not write | Write |
| --- | --- |
| The highlight is stored as an option id in place of an index | The highlight stays on the option that you selected, also when the list changes |
| A failed refresh keeps `models` and logs one record | With no network, your old list stays |
| Reviewed: ready, 0 findings, 2 advisories open | A second agent reviewed the work and accepted it. It noted one small thing: … |
| The rule applies to the parent issue list and the features list | The same is true for each list with a search field |
| Race between verify and refresh resolved with a revision guard | When you change a key during the update, your change wins |

Use the words that the product shows on its screens. When a technical word is necessary, explain it in the same sentence.

Write only what the change holds. Where nobody tried something, say so.

## Screenshots

Take screenshots when a person can see the change, or its result, on a screen. This includes work in the background: when the product now finds a new entry by itself, show the list without the entry and the list with it, next to the flowchart. Try this properly before you decide that it is not possible: the environment usually has what you need.

**Find how the project shows its screens.** Read the instructions of the project (`CLAUDE.md`, `AGENTS.md`, `README`, the skills in its agent folders) for a development server, a preview, a story book, or a test page with example data. A desktop or mobile application often has such a page for its tests. Search the names of the files for `harness`, `mock`, `fixture`, and `stories`, and read there how to reach a screen: such a page often takes the screen and the example data from its address. Try these in order:

1. The whole screen of the product, with the example data of the project. The reader knows this screen, so it is the best picture.
2. The changed part alone, in a small test page that you write in the temporary folder. It uses the real component and the real styles of the product. Take the picture of the component alone, with no button and no label of your test page in it.

Change the example data to bring a screen to the situation, such as a list with one more entry. This is normal and correct when the change really leads to that state. Show no state that the product cannot reach.

**Find the browser.** The agent images have Playwright and Chromium. `command -v playwright; echo "$PLAYWRIGHT_BROWSERS_PATH"` prints both paths. Do not install another browser. A script reaches it like this:

```js
// <temporary folder>/shot.mjs
import { execSync } from "node:child_process";
const root = execSync("npm root -g").toString().trim();
const { chromium } = await import(`${root}/playwright/index.mjs`);
const browser = await chromium.launch({ headless: true });
const page = await browser.newPage({ viewport: { width: 1200, height: 800 } });
page.setDefaultTimeout(5000); // A wrong selector fails fast.
page.setDefaultNavigationTimeout(60000); // The first load can be slow.
await page.goto("http://localhost:PORT");
// Bring the page to the situation that you show, then:
await page.locator("SELECTOR").screenshot({ path: "now.jpg", type: "jpeg", quality: 80 });
await browser.close();
```

**Take the before picture from the old version.** Make a temporary folder with `mktemp -d`. Put the old version in it: `mkdir "$tmp/before" && git archive <task_base_commit> | tar -x -C "$tmp/before"`. Where the dependencies did not change, make a link to the installed ones, and start the server program directly (`./node_modules/.bin/…`), because a package manager can refuse to run in the copy. Start its server on another port, and run the same script against it. Start each server with `&`, keep its `$!`, and stop it with that number: a `pkill` with a pattern can stop your own shell. A screen that did not exist before has no before picture: show the new screen alone, in a `.pair` with `style="grid-template-columns: 1fr"` and one `.side now`, and say in one sentence what a person did until now. Do not show an unrelated old screen as the before.

**Rules for a screenshot:**

- At most 6 on the page. Both sides have the same size, the same example data, and the same theme. Prefer the light theme.
- Show the part of the screen that changed, with enough around it to know where it is. Cut off empty space. On the page, a picture is about 440 pixels wide next to another one, so take a small part of the screen or a narrow window: its text must be as easy to read as the text of the page.
- Everything in the picture agrees with its caption.
- JPEG, at most 1400 pixels wide.
- Put a caption under each one, and a useful `alt` text in it.
- Always mark the place that changed: draw a frame with the browser before you take the picture (for example `outline: 3px solid #cf222e` for the old state and `#1a7f37` for the new one). You know where to look, and the reader does not. The caption says what the frame shows.

**Put the images in the page with a script.** Never type image data by hand. Write `<img src="shot:now.jpg" alt="…">` in the page. Save this as `inline.py` in the temporary folder, and run `python3 -I inline.py PAGE.html FOLDER_WITH_THE_IMAGES`:

```python
import base64, pathlib, re, sys
page, folder = map(pathlib.Path, sys.argv[1:3])
def inline(m):
    data = base64.b64encode((folder / m.group(1)).read_bytes()).decode()
    return f'src="data:image/jpeg;base64,{data}"'
page.write_text(re.sub(r'src="shot:([^"]+)"', inline, page.read_text()))
```

**When no screenshot is possible**, draw the part of the screen with HTML and CSS, with the real labels of the product. The caption starts with "Drawing, not a screenshot". Never let a drawing look like a screenshot, and never show a screenshot of another state as the before or the after.

## How to build the page

- Start the file with `<!DOCTYPE html>`. Put all styles in one `<style>` element.
- Use no `<script>` element, no `on...` attribute, and no `javascript:` link. Refer to no other file and to no network address. The viewer blocks all of them.
- Do not use a diagram language such as Mermaid: nothing on the page can draw it.

Start from this page and change its content. The flowchart is made of HTML boxes, so a long label wraps and never overlaps.

```html
<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>HEADLINE</title>
<style>
  :root { color-scheme: light; }
  * { box-sizing: border-box; }
  body { margin: 0; background: #fff; color: #1f2328; font: 16px/1.5 system-ui, "Helvetica Neue", Arial, sans-serif; }
  main { max-width: 1040px; margin: 0 auto; padding: 40px 28px 64px; }
  h1 { font-size: 30px; line-height: 1.2; margin: 0 0 12px; max-width: 24em; }
  h2 { font-size: 21px; margin: 44px 0 6px; }
  p, li { max-width: 44em; }
  .lead { font-size: 18px; color: #424a53; }
  .pair { display: grid; grid-template-columns: 1fr 1fr; gap: 20px; margin-top: 16px; }
  .side { border: 1px solid #d0d7de; border-radius: 12px; padding: 16px; min-width: 0; }
  .side > h3 { margin: 0 0 14px; font-size: 13px; letter-spacing: .06em; text-transform: uppercase; color: #57606a; }
  .now { border: 2px solid #1a7f37; }
  .now > h3 { color: #1a7f37; }
  .flow { list-style: none; margin: 0; padding: 0; }
  .flow > li { max-width: none; position: relative; border: 1px solid #afb8c1; border-radius: 8px; background: #f6f8fa; padding: 10px 14px; text-align: center; }
  .flow > li + li { margin-top: 30px; }
  .flow > li + li::before { content: "\2193"; position: absolute; top: -29px; left: 0; right: 0; font-size: 18px; color: #57606a; }
  .flow > li.ask { background: #fff8e1; border-color: #bf8700; }
  .flow > li.good { background: #dafbe1; border-color: #1a7f37; }
  .flow > li.bad { background: #ffebe9; border-color: #cf222e; }
  .flow > li.fork { border: 0; background: none; padding: 0; display: grid; grid-template-columns: 1fr 1fr; gap: 12px; }
  .fork > div { border: 1px solid #afb8c1; border-radius: 8px; background: #f6f8fa; padding: 10px; }
  .fork b { display: block; font-size: 13px; color: #57606a; }
  .tag { display: inline-block; margin-left: 6px; padding: 0 8px; border-radius: 99px; background: #1a7f37; color: #fff; font-size: 12px; font-weight: 600; }
  .tag.gone { background: #cf222e; }
  figure { margin: 0; }
  img, svg { display: block; width: 100%; height: auto; }
  img { border: 1px solid #d0d7de; border-radius: 6px; }
  figcaption { margin-top: 8px; font-size: 14px; color: #57606a; }
  table { border-collapse: collapse; width: 100%; margin-top: 16px; }
  th, td { text-align: left; vertical-align: top; border-bottom: 1px solid #d0d7de; padding: 10px 12px; }
  .note { background: #f6f8fa; border-radius: 12px; padding: 4px 20px; margin-top: 16px; }
  @media (max-width: 680px) { .pair { grid-template-columns: 1fr; } }
</style>
</head>
<body>
<main>
  <h1>HEADLINE</h1>
  <p class="lead">SUMMARY</p>

  <h2>TITLE OF THE CHANGE</h2>
  <p>THE SITUATION, IN ONE SENTENCE.</p>
  <div class="pair">
    <section class="side">
      <h3>Before</h3>
      <ol class="flow">
        <li>You start the product</li>
        <li class="bad">The list is old. The new model is missing</li>
      </ol>
    </section>
    <section class="side now">
      <h3>Now</h3>
      <ol class="flow">
        <li>You start the product</li>
        <li class="ask">Does the provider answer? <span class="tag">New</span></li>
        <li class="fork">
          <div><b>Yes</b>The new model is in the list</div>
          <div><b>No</b>Your old list stays</div>
        </li>
      </ol>
    </section>
  </div>

  <h2>What you will notice</h2>
  <ul><li>…</li></ul>

  <h2>Good to know</h2>
  <div class="note"><ul><li>…</li></ul></div>
</main>
</body>
</html>
```

For a screenshot, put `<figure><img src="shot:now.jpg" alt="…"><figcaption>…</figcaption></figure>` in the `.side`. When two screenshots side by side are too small to read, put the two sides one above the other: add `style="grid-template-columns: 1fr"` to the `.pair`.

A sequence diagram is one inline SVG for each side. Use a fixed grid: one column of 150 for each party, and one row of 50 for each message. Keep each label shorter than about 24 characters, or put it on two lines.

```html
<svg viewBox="0 0 450 230" role="img" aria-label="WHAT THE DIAGRAM SAYS" font-family="system-ui, Helvetica Neue, Arial, sans-serif" font-size="13" text-anchor="middle">
  <defs><marker id="tip-now" viewBox="0 0 8 8" refX="7" refY="4" markerWidth="8" markerHeight="8" orient="auto"><path d="M0 0 8 4 0 8z" fill="#424a53"/></marker></defs>
  <g fill="#f6f8fa" stroke="#afb8c1"><rect x="15" y="4" width="120" height="34" rx="6"/><rect x="165" y="4" width="120" height="34" rx="6"/><rect x="315" y="4" width="120" height="34" rx="6"/></g>
  <g fill="#1f2328" font-weight="600"><text x="75" y="26">You</text><text x="225" y="26">Product</text><text x="375" y="26">Provider</text></g>
  <g stroke="#d0d7de" stroke-dasharray="4 4"><path d="M75 38V226M225 38V226M375 38V226"/></g>
  <g stroke="#424a53" stroke-width="1.5" marker-end="url(#tip-now)"><path d="M75 80H223"/><path d="M225 130H373"/><path d="M375 180H227"/></g>
  <g fill="#1f2328"><text x="150" y="72">Start</text><text x="300" y="122">Which models?</text><text x="300" y="172">The new list</text></g>
</svg>
```

Give each `marker` on the page its own `id`.

## Look at the page before you stop

Take a screenshot of the finished page with the browser, the full page, 1000 pixels wide. Save it outside the working copy, and **open the image and look at it**. Then answer each question, and correct the page until each answer is yes:

1. Can a person who sees only the pictures say what changed?
2. If a person can see the result on a screen, does the page have a screenshot of it?
3. Does each comparison end differently on its two sides? Remove one that does not.
4. Is each step with the mark `New` really absent from the old version?
5. Is the text in each screenshot easy to read, and does each screenshot have a frame at the place that changed?
6. Is each label whole, with no overlap, and does each caption agree with its picture?
7. Does a person who has never seen the code understand each word? Is each point in "Good to know" about the product, and not about your environment or your checks?

Stop each server that you started.
