# View image tool

**Spec code:** `VIM`
**HLD:** DR-3, KN-1

## Intent
The tool an agent reaches for when a document that it reads has a picture, and the answer depends on what the picture shows. A read tool gives the text of a document and a list of its images, and this tool shows one of them to the model as image input. The agent asks for the pictures that it needs, because each picture stays in the exchange and goes to the model again on each later call of the turn. The tool opens an image only through a document that the agent can read and that refers to it, so it gives no way to other files. Out of scope: an image with a web address, an image inside a PDF or a DOCX, and changing any image.

## Functional requirements
1. **VIM-FR-PPVO** The tool exists as a `rig` portable tool named `view_image` and conforms to `TLC-tool-conventions.md` in full. Its description and its parameter schema are the fixed texts of the contract surface.
2. **VIM-FR-DAQZ** `document` names the text that holds the image: a project-relative path on the terms of `read_file` (per `RFT-read-file-tool.md` RFT-FR-KVTB), the id of a reference document (per `GDT-get-document-tool.md` GDT-FR-FZHF), or the id of a task (per `RDT-read-task-tool.md` RDT-FR-03). A document that such a tool refuses is refused here with the same refusal.
3. **VIM-FR-AZWK** `image` is a destination as the text has it, or the id of an embedded image with or without the text around it (per `../core/DIM-document-images.md` DIM-FR-TSCK). An image that is no image of the text as it is now is the retryable not-in-the-document refusal.
4. **VIM-FR-HVMI** An image of a task resolves on the terms of `../core/DAS-task-assets.md` DAS-FR-22. Each other image is visible or not on the terms of `../core/DIM-document-images.md` DIM-FR-JDRV. An image that is not visible is refused, and the refusal gives the reason of DIM-FR-RCDQ.
5. **VIM-FR-BOWR** A successful call returns the data of the contract surface and gives the image to the loop, which shows it to the model after the results of the round (per `../ai/CVL-conversation-loop.md` CVL-FR-ONOG).
6. **VIM-FR-JJOB** Where the model of the turn does not accept images, each call is the not-retryable no-image-input refusal, and no file is read.
7. **VIM-FR-FSWQ** One turn shows at most 10 images through this tool. A later call is the not-retryable limit refusal.
   - *Why:* Each image goes to the model again on each later call of the turn.
8. **VIM-FR-QCRX** Each call logs on the terms of TLC-FR-14: the tool, the media type, and the number of bytes, or the reason of the refusal. No record holds the document, the destination, the alt text, or a part of the image.

## Contract surface
One tool. `../ai/CVL-conversation-loop.md` attaches it (CVL-FR-08). It has no Tauri command, event, or frontend reach.

### The description
> See one image of a document. A document that you read can have images, and the list after its text names them. Use this when what an image shows matters for your answer. Give the document, and the image as the list names it. The image comes to you in the next message. It stays in the conversation for the rest of this turn, so ask only for the images that you need. This tool cannot load an image from a web address, and it cannot open an image that no document refers to.

### Arguments
```
ViewImageArgs {
  document:  string,   // required
  image:     string    // required
}
```

- `document` — *"The document that has the image: the path that you gave to read_file, the id that you gave to get_document, or the id that you gave to read_task."*
- `image` — *"The image as the document or its list of images names it. For example: 'images/login.png' or 'image-3fa9c1d2'."*

### Output
Data (per TLC-FR-08): `{ shown: true, media_type: string, bytes: integer }`.

### Refusals
- **the refusals of the document** — those of `read_file`, `get_document`, or `read_task` for the same argument.
- **blank argument** — kind `InvalidArgs`, retryable: *"Give the document and the image. Both must have a value."*
- **not in the document** — kind `NotFound`, retryable: *"That document has no such image. Read the document again and give the image as its list of images names it."*
- **not visible** — kind `Other`, not retryable: *"That image cannot be shown:"* and the reason.
- **no image input** — kind `Other`, not retryable: *"The model of this turn does not accept images, so no image can be shown. Work from the text, and say that you did not see the image."*
- **limit** — kind `Other`, not retryable: *"This turn has shown 10 images, which is the most. Work with what you have seen."*

## Non-functional requirements
- A call costs one read of the document and one read of the image.
- Nothing in this tool needs network access.
