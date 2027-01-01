# HLD conversion

**Spec code:** `HLC`
**HLD:** FA-1, FA-9

## Intent
A project that uses HLD feature IDs converts one time to the links of `HLI-hld-index.md`, so that the author does not map again. The conversion shows what it takes as a feature ID and what as a requirement ID, the author corrects it and confirms, and only then does it change the HLD, the tickets, and the specifications. It loses no link. Until the author starts it, Synthesis changes nothing in the project, and the old links keep their meaning (HLI-FR-HVRC). Out of scope: a conversion that the application starts on its own.

## Functional requirements
1. **HLC-FR-RKXV** The conversion runs only when the author asks for it. `preview_hld_conversion(choices)` computes the whole conversion and writes nothing.
2. **HLC-FR-WJMA** The preview lists each ID of the HLD files and of the old link lines that names a part, with its path, its title, and the kind that the conversion takes it as: **feature** or **requirement**. An ID is a feature ID where its part is a business feature or a heading, and it stands in a hidden ID comment alone, a link of the plan or an `HLD:` line of a specification names it, or the text of the part states no `shall` and no `must`. Each other ID is a requirement ID. `choices` of the author give the kind of an ID in place of this rule.
3. **HLC-FR-DQTE** A requirement ID stays as it is, in each file and in each ticket. A requirement ID that stands in a hidden ID comment alone becomes a visible ID at the start of its part.
4. **HLC-FR-NVPB** Each feature ID gets the **name** that replaces it: the title of its part, or `<title of the section> > <title>` where the title is not unique (HLI-FR-QYDF).
4. **HLC-FR-TFGS** A feature ID that the conversion cannot replace stays, and the preview reports it with its reason: `no_title`, or `name_taken` where no name is unique.
5. **HLC-FR-LHCY** In each ticket of the plan, each link to a feature becomes a link line `From the HLD: <name>`, an old link line is replaced, and each other place in the text of the ticket that holds the ID holds the name.
6. **HLC-FR-AZQM** In each specification, the `HLD:` line is removed. A line `**Requirements:**` takes its place with the requirement IDs of the line, and a line `**Tickets:**` with the references of the tickets of its features, where there are some. A line `**HLD:**` stays only for the IDs of the line that are unconverted or unknown. Each other place in the specification that holds a feature ID holds the name.
6. **HLC-FR-VMDK** A feature that a specification names and that has no ticket is listed in `no_ticket` of the preview. The apply records for it the decision `no_ticket` (HLI-FR-LWSD). Where the author rejects it, the apply records the decision `gap`, so it shows as a gap.
7. **HLC-FR-BXWR** In each HLD file, each feature ID at the start of a part is removed, and each other place that holds a feature ID holds the name. Each hidden ID comment is removed, also one beside a visible ID, except the comment of an ID that the conversion reports as unconverted. An ID is replaced only where it stands as a whole token. Text in a fenced code block is changed too.
8. **HLC-FR-YSNH** `apply_hld_conversion(choices, rejected, basis)` changes the project. It refuses with `conversion_changed`, and writes nothing, where `basis` is not the basis of the preview that it computes now. It runs the main branch write check of `GTC-git.md` GTC-FR-JWOL before it writes.
8. **HLC-FR-CGTA** The apply writes the tickets first, then the specifications, then the HLD files. A ticket or a specification that cannot be written is reported, and each feature ID that it holds stays in the HLD, so no link is lost. `unconverted` of the result holds each such ID with the reason `not_written`.
9. **HLC-FR-JEWO** The apply moves each shelf entry, each decision, and each stored hash from a feature ID to its name. An approval and a review that were current for an item stay current: the apply records the new scope fingerprint and the new part hashes for them.
10. **HLC-FR-QHUZ** Each operation logs its outcome with counts, and each refusal, through `LGC-logging.md`. No record holds a title or text.

## Contract surface
### Tauri commands
- `"preview hld conversion (choices)"` → `preview_hld_conversion(choices)` → `HldConversion`. Invoked by `../ui/HCD-hld-conversion-dialog.md`.
- `"apply hld conversion (choices, rejected, basis)"` → `apply_hld_conversion(choices, rejected, basis)` → `HldConversionResult`. Errors `conversion_changed`, `hld_not_written`. Invoked by `../ui/HCD-hld-conversion-dialog.md`.

```
choices: { id, kind }[]        // kind: "feature" | "requirement"
rejected: id[]                 // of no_ticket

HldConversion {
  basis,                                   // a hash of what the preview read
  ids: { id, kind, path, title, name }[],
  tickets: { item_id, name, before, after }[],     // before, after: the link entries
  specifications: path[],
  hld_files: path[],
  no_ticket: { id, name, specifications }[],
  unconverted: { id, reason }[]
}

HldConversionResult {
  tickets, specifications, hld_files,      // the counts of what was written
  failures: { target, reason }[],
  unconverted: { id, reason }[]
}
```

The module reads and writes the plan through `DSR-delivery-source.md` and the edits of `GDP-github-delivery-plan.md`, and the files through `FSA-filesystem-access.md`.

## Non-functional requirements
- A preview of a project with several hundred IDs and specifications answers in a few seconds.
