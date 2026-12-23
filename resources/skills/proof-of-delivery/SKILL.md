---
name: proof-of-delivery
description: Write the proof of delivery of finished work - one self-contained HTML page that tells the author what the work did, with the before and the after of each changed text, so that the author can judge the work without reading the diff first. Use it in the proof turn of an implementation run.
---

# Proof of delivery

The proof of delivery is evidence of what a run delivered. The author reads it before the diff, in the application, from the change itself. The application keeps the page with the change and shares it with the change, so a teammate reads it too. The page is for people only. Thus it must stand alone, be short, and be easy to read.

## The page

Write one HTML page:

- Start the file with `<!DOCTYPE html>`.
- Put all styles in one `<style>` element in the page.
- Load no script. Use no `<script>` element, no `on...` attribute, and no `javascript:` link.
- Refer to no other file and to no network address. Do not link a style sheet, a font, or an image by a path or a URL.
- Inline each image that you show as a `data:` URL.

## Length and pictures

- Write at most 2000 words. A person reads the whole page in 5 to 7 minutes.
- Draw a diagram as inline static SVG, and only where it says what text cannot say as well.
- Add a screenshot only where the work changed the user interface: at most 2, each inlined as a `data:` URL.

## What the page says

Put these sections on the page, in this order:

1. **Title.** One line that says what the work delivers.
2. **What the author asked for.** A short restatement of the request.
3. **What the work did.** A short list of the changes, in words that the author uses. Say what each change gives the user of the project.
4. **Before and after.** For each important change, show the text before the change and the text after it, side by side or one above the other. Show the changed lines with a few lines of context, not whole files. Mark removed text and added text clearly, and do not use colour as the only mark.
5. **How it was checked.** The verdict of the last review and its rationale, the findings, and the decisions that the author made during the work.
6. **What was not done.** Anything that the request asked for and the work does not do, and anything that is not clear. Write "Nothing" where there is nothing.

## Rules

- Write only what the change holds. Do not claim a result that the change does not show.
- Keep it short. The page is a brief, not a copy of the diff.
- Do not put a secret, a token, or a password on the page, also where the change holds one.
- Use plain, simple sentences.
