# OKF exchange

**Spec code:** `OKF`
**HLD:** KN-7

## Intent
The export of the memory of an agent to a file, and the import of one, in the Open Knowledge Format (OKF) 0.3. OKF is an open format for knowledge that agents write: Markdown files, each with a block of YAML that says what the text is, who wrote it, who checked it, and what it rests on. With it the author can keep a copy of the memory, read it in any editor, take it to another computer, and take short facts from another tool. The memory stays in its own store, and this module only translates. Out of scope: a bundle that Synthesis keeps up to date in the repository, attested computations, `log.md`, links between entries, and OKF bundles in the Documents collection.

## Functional requirements

### Export
1. **OKF-FR-VLFU** `export_agent_memory(owner, scope, include_inactive, destination)` writes one `.zip` file with one OKF **bundle**: the active entries of one scope of one owner, and with `include_inactive` the superseded and the retired ones. Only a command of the author exports.
2. **OKF-FR-STEP** An export holds no erased text, no episode, no dream, no event, and no entry that was taken back.
3. **OKF-FR-PFJW** The root `index.md` has `okf_version: "0.3"`, a title, and a description in its frontmatter. Its body lists the entries, in one section for each kind, each with its title, a link, and the first sentence of its body.
4. **OKF-FR-RISS** Each entry is one **concept**, in a folder of its kind. The file name is made from the title and the last 8 characters of the id, in lowercase ASCII letters, digits, and hyphens. Two entries never get one name.
5. **OKF-FR-TJQB** The file is written in one atomic step that replaces an existing file, on the computer of the author (per `RNC-remote-connection.md` RNC-FR-FILE). A failure leaves no part of it.

### Fields
6. **OKF-FR-QQGC** `type` is the kind with a capital letter, or the type of the file that the entry was imported from. `title`, `tags`, and the body are the ones of the entry. `description` is the first sentence of the body.
7. **OKF-FR-BDEY** `generated` holds the writer in `by` and its instant in `at`. `verified` holds each check in the same form. A writer that is not recorded is written as `unknown:not-recorded`.
8. **OKF-FR-IQCV** An actor is written as `human:<id>` for a person, `agent:<id>` for an agent, and `process:synthesis` for the application. The keys `x-synthesis-name` and `x-synthesis-model` beside it hold the name and the model, and `x-synthesis-claimed` marks an actor that came from an earlier file.
9. **OKF-FR-QKUC** Each of the people of an entry is one item of `sources`: the person in `author`, the comment or the decision in `resource`, and the instant in `last_modified`.
10. **OKF-FR-RVTS** Each source of an entry is one item of `sources`. A web page has its address in `resource`. Each other source has a `synthesis:` address with its kind and its reference, and its fingerprint in `x-synthesis-fingerprint`.
11. **OKF-FR-QDZR** An active entry has `status: stable`. Another one has `status: deprecated`, and `superseded_by` where the entry that replaced it is in the bundle. `stale_after` is the check date, or the end date where there is no check date.
12. **OKF-FR-SALT** The keys `x-synthesis-id`, `x-synthesis-scope`, `x-synthesis-pinned`, `x-synthesis-created-at`, `x-synthesis-expires-at`, and `x-synthesis-discussion` hold what OKF has no key for.
13. **OKF-FR-PWLO** A key of an imported file that this module does not know is kept with the entry, up to 4,000 characters for one entry, and is written again by an export. The preview says where keys were left out.

### Reading a bundle
14. **OKF-FR-DDDR** The module reads a `.zip` file or a folder. The bundle root is the top folder, or the one folder in it where it holds nothing else.
15. **OKF-FR-ETIW** A concept is a `.md` file with a `type`. `index.md`, `log.md`, each other file, and each name that starts with a dot are no concepts, and they cause no failure.
16. **OKF-FR-LMYH** A bundle with another `okf_version` or with none is read as well as possible. An unknown key, a missing optional key, an empty value, one value in place of a list, and a broken link are no failure.
17. **OKF-FR-PLNK** The module follows no symbolic link and reads nothing outside the bundle. It refuses a bundle with an entry path that is absolute or leaves the root with `bundle_unsafe`, and changes nothing.
18. **OKF-FR-JGGJ** A bundle has at most 1,000 concepts and 32 MB in unpacked form, a file at most 256 KB, and a frontmatter at most 16 KB. A bundle over its limits is refused with `bundle_too_large`. A file over its own limits is skipped with its reason. The count is made while the file is unpacked.
19. **OKF-FR-ZRJF** A frontmatter that is no YAML mapping, that has a tag of its own, or that an alias makes larger than 64 KB, makes its file skipped with the reason `unreadable`.

### From a concept to an entry
20. **OKF-FR-GSJP** A `type` that is a kind of the memory gives that kind, in upper or lower case. Each other type gives a `fact`, and the entry keeps the type for the next export.
21. **OKF-FR-SDZX** A concept with no title gets one from its file name. The body is the text after the frontmatter. A heading at its start that repeats the title is removed.
22. **OKF-FR-DMPN** Only a concept with the status `stable` or `draft`, or with none, can be imported. Each other one is skipped with the reason `not_current`.
23. **OKF-FR-LTDA** `generated.by` gives the writer, `verified` gives the checks, and each `sources` item with a `human:` author gives one of the people. Each other form of an actor is kept with its text as the id. An import makes each of them claimed (per `MEM-agent-memory.md` MEM-FR-RNVR).
24. **OKF-FR-ZPON** An instant with no time zone, or one that can not be read, is absent. An instant after the present is read as the present. A concept with no `generated.at` gets the instant of the import.
    - *Why:* the newer text wins in a match, so a false date must not win for ever.
25. **OKF-FR-FURE** `stale_after` gives the check date, except where it is equal to `x-synthesis-expires-at`, which gives the end date. A `stale_after` that can not be read gives the instant of the import as the check date.
26. **OKF-FR-WOQJ** A `sources` item with an `http` or `https` address gives a web page, and one with a `synthesis:` address gives that source with its fingerprint. The first 5 are used. Each other item, and an item with more than an entry can hold, is kept as an unknown key.

### Import
27. **OKF-FR-QFAG** `preview_agent_memory_import(owner, scope, path)` reads the bundle, changes nothing, and gives each concept with its outcome (per `MEM-agent-memory.md` MEM-FR-GPIU), its people, and a digest of the bundle.
28. **OKF-FR-FKNG** `import_agent_memory(owner, scope, path, digest, selected)` imports the selected concepts, each named by its path and the outcome that the person saw. Where the bundle no longer has that digest, it refuses with `bundle_changed` and changes nothing.
29. **OKF-FR-ACNV** The preview marks a `preference` and a `practice` as a **rule**. A concept is a rule by its type alone, whoever the file names.
30. **OKF-FR-MZKB** `undo_agent_memory_import(owner, scope, import_id)` calls `undo_import` of `MEM-agent-memory.md` (MEM-FR-IQFF).
31. **OKF-FR-ANOV** While the setting `enabled` is off, the author can export and import. Where the application has no memory store, or can not read it, each operation refuses with the error of `MEM-agent-memory.md`.
32. **OKF-FR-XVPN** Each operation logs its outcome, its duration, and its counts through `LGC-logging.md`. No record holds a path, a title, a text, a name, or an id of a person.

## Contract surface

### Tauri commands
- `"export agent memory"` → `export_agent_memory(owner, scope, include_inactive, destination)` → `{ path, count }`. Invoked by `../ui/MMU-memory-ui.md`.
- `"preview agent memory import"` → `preview_agent_memory_import(owner, scope, path)` → `ImportPreview`. Invoked by `../ui/MMU-memory-ui.md`.
- `"import agent memory"` → `import_agent_memory(owner, scope, path, digest, selected)` → `{ import_id, added, updated, left_out }`. Invoked by `../ui/MMU-memory-ui.md`.
- `"undo agent memory import"` → `undo_agent_memory_import(owner, scope, import_id)` → `{ undone, stayed }`. Invoked by `../ui/MMU-memory-ui.md`.

An import and its undo emit `"agent memory changed"` of `MEM-agent-memory.md` one time.

```
ImportPreview {
  title, okf_version,          // string | null
  digest,
  concepts: {
    path,                      // in the bundle; `selected` of the import is a list of { path, outcome }
    title, body, kind, type,
    outcome, reason,           // of `MEM-agent-memory.md`; also "unreadable" | "too_large" | "not_current"
    similar_to,                // titles of entries
    rule,                      // bool (OKF-FR-ACNV)
    people, writer,            // claimed actors
    keys_left_out              // bool (OKF-FR-PWLO)
  }[]
}
```

Errors are typed: `bundle_unreadable`, `bundle_empty`, `bundle_unsafe`, `bundle_too_large`, `bundle_changed`, `invalid_destination`, `write_failed`, and the errors of `MEM-agent-memory.md`.

## Non-functional requirements
- An exported bundle passes the validator of the OKF project with no error and no warning.
- An export, an import into an empty memory, and a second export give the same active entries, with the same people, writers, and checks, each one marked as claimed.
- The rules of the memory know nothing of OKF. A new version of the format changes this module alone.
