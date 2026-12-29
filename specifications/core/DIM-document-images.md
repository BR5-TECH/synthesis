# Document images

**Spec code:** `DIM`
**HLD:** DR-3, KN-1

## Intent
A Markdown document of a project can show a picture in two ways: it names an image file of the project by a relative path, or it holds the bytes of the picture in the text as a `data:` address. This module reads both for the two readers that need them. The author sees the pictures in the Editor, in the Document tab, and in a report. An agent gets each picture as image input, because the characters of an encoded picture show a model nothing and fill its context. Where an agent reads a text, this module takes the encoded bytes out and says which pictures the text has. Out of scope: the images of a task prompt, which `DAS-task-assets.md` stores and reads; the pictures of an export (`DXP-document-export.md`); images inside a PDF or a DOCX; and each image with a web address, which nothing here requests.

## Functional requirements
1. **DIM-FR-IIQW** `read_document_image(document, destination)` returns the media type and the bytes, as base64, of the image file that `destination` names. `document` is the path of the Markdown document that holds the reference, relative to the project or absolute. With `document` null, the destination is relative to the project root.
2. **DIM-FR-HAYG** A destination resolves from the folder of its document. Its percent escapes are decoded, and its query and its fragment are not a part of the path. The path is in the active worktree, and for a document of the synthesis root it is in that root.
3. **DIM-FR-VMHD** A destination that is empty, an absolute path, or an address with a scheme, a path that leaves the project, and a document outside the project give `image_outside_project`. Nothing is read for them.
4. **DIM-FR-VXBP** An image file is a regular file of at most the size of a comment attachment (per `CMS-comments-storage.md` CMS-FR-47), read through `FSA-filesystem-access.md`. A path that names no file, or that goes through a symbolic link, gives `image_not_found`. A larger file gives `image_too_large`.
5. **DIM-FR-LDTL** The media type comes from the first bytes of the file and never from its name. The types are PNG, JPEG, GIF, WebP, BMP, and AVIF. Another file gives `image_not_supported`, and none of its bytes leave this module.
   - *Why:* A document can name any file of the project, and a file that is no picture must not reach a view or a model through an image reference.
6. **DIM-FR-VLXU** With no open project the command gives `no_project_open`. It writes nothing, emits no event, and makes no network request. A refusal is one `DEBUG` record with the code alone.
7. **DIM-FR-QFDV** An **embedded image** is a `data:` address of an image type whose base64 text has 256 characters or more, anywhere in a text. Its **id** is the first eight hexadecimal digits of the SHA-256 of that base64 text.
8. **DIM-FR-TSCK** The **reduced text** of a text has `[image-<id>-left-out]` in the place of the base64 text of each embedded image. Every other character stays, and each line keeps its number. The reduced text of a reduced text is the same text.
9. **DIM-FR-QWQX** The **images of a text** are the image references that a Markdown renderer finds in it, in their order, on the terms of `DAS-task-assets.md` DAS-FR-06. Two references to one destination are one image.
10. **DIM-FR-JDRV** An image of a text is **visible** to an agent when its bytes are PNG, JPEG, GIF, or WebP, and it is an embedded image or resolves on the terms of DIM-FR-HAYG to DIM-FR-LDTL.
11. **DIM-FR-RCDQ** An image that is not visible has one reason: `web address, not loaded`, `outside the project`, `no such file`, `too large`, or `not a supported image type`.
12. **DIM-FR-SBUW** The **image list** of a text is a block of lines: one line for each image, with its destination or its id, its alt text, and its media type and size or its reason. It names at most 50 images and gives the count of the others. A text with no image has no list.
13. **DIM-FR-DXSM** The last line of the image list tells the agent to use `view_image` to see one. Where the model of the turn does not accept images, it says so in place of that.

## Contract surface
The UI consumers are `../ui/EDT-editor.md`, `../ui/DTV-document-text-viewer.md`, and `../ui/SDV-surface-document-view.md`. The other operations have no UI consumer: `AGC-agent-conversations.md` and the read tools use them through the Rust API of the module.

### Tauri commands
- `"read document image (document, destination)"` → `read_document_image(document: string | null, destination: string)` → `{ mediaType: string, data: string }`. No side effect.

### Refusals
The refusals are the codes `no_project_open`, `image_outside_project`, `image_not_found`, `image_too_large`, and `image_not_supported`.

### Image list
The image list has this form:

```
[Images in this text: 3.
1. docs/login.png "Login flow" (image/png, 84 KB)
2. image-3fa9c1d2 (image/jpeg, 210 KB)
3. https://example.com/a.png "Logo": web address, not loaded
Use view_image to see one of them.]
```

## Non-functional requirements
- One image is read for one call of the command, and only when the surface shows it.
- An image list reads each file that it names one time. It keeps no bytes.
- Nothing here needs network access.
