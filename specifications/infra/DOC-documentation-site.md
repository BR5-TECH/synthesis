# Documentation site

**Spec code:** `DOC`
**HLD:** none

## Intent
The public documentation of Synthesis for the people who use it. It explains how to install the application, how to set it up, how to work with it, and where to look something up. It is a static website that GitHub Pages serves, and its source is in this repository, so a change of the application and the change of its documentation are one pull request. Labels and settings come from the application where that is possible, and checks fail the build where a page has a fault that a program can find. Out of scope: documentation for contributors, which is `CLAUDE.md`, the specifications, and `docs/HLD.md`; documentation for more than one version; translations; and a help surface inside the application.

## Functional requirements
1. **DOC-FR-QWHN** The site is a Node project of its own in `website/`, with its own `package.json`, `pnpm-lock.yaml`, and `pnpm-workspace.yaml`. An install at the repository root does not install it, and its install does not change the root project.
2. **DOC-FR-LTVA** The site is made with Astro Starlight. Its output is static HTML in `website/dist/`, with a search index that needs no server.
3. **DOC-FR-BZKE** The site works below the base path `/synthesis`. Each link, picture, and script of a page names that base path.
4. **DOC-FR-RMXD** The site loads no font, script, style, or picture from another host.
5. **DOC-FR-GJPS** `docs/` holds `docs/HLD.md` and no other file. Text for users is in `website/`.
6. **DOC-FR-YCUF** Each page has a purpose of one kind: it teaches a first use, it gives the steps to a goal, it explains an idea, or it is a reference. It is in one section of the navigation.
7. **DOC-FR-HDWO** The text of a page uses the words of `../core/PVC-product-vocabulary.md` for each concept and the exact label of each control. It holds no requirement ID, no specification code, and no internal name.
8. **DOC-FR-NVEB** The frontmatter of each page has a `title`, a `description`, and `specs`, the list of the specification codes that the page explains. The site does not show `specs`. A page that rests on no specification has an empty list.
9. **DOC-FR-IKZR** The page check fails for a page that holds a requirement ID, that has no `specs` or no `description`, that names a code that no specification declares, or that is in no section of the navigation. It names the file and the fault.
10. **DOC-FR-AFOT** The build fails when a link of a page or of a component names a page that does not exist, and when a link of a page names a heading that does not exist.
10. **DOC-FR-RNKH** The old address of a page that moved leads to the new address of the page. The checks fail when the new address has no page.
    - *Why:* people keep links to the public site.
11. **DOC-FR-SUGC** The settings page shows each topic, section, and setting of `src/settingsCatalog.ts`, in that order, with its label, its note, its scope, and the condition that shows it. It reads that file when the site is built. A field above the settings shows only those that hold the words of the reader.
    - *Why:* The Settings window shows the same labels from the same file, so the page cannot name a setting in another way.
12. **DOC-FR-PLMX** A setting with no note in the catalog has its text in one file of the site. The build fails for a setting that has neither, and for a text whose setting does not exist or has a note.
13. **DOC-FR-WETK** A screenshot is a picture of the user interface that one script takes from the harness of the `engineer` skill, in the light theme and in the dark theme. The site shows the picture of its own theme. The pictures are in the repository, and no build and no pipeline takes them.
14. **DOC-FR-DRJV** The build fails when a page names a screenshot that is not present in both themes. The name of each screenshot is in the list of the script.
15. **DOC-FR-XAQB** A screenshot holds sample data only: no name, address, or repository of a real person or company.
16. **DOC-FR-CMYH** The affected-pages command takes a base revision. It lists each page whose `specs` name a specification that changed since that revision, and each changed specification that no page names. It changes nothing, and what it finds is not a failure. It fails only for a revision that Git does not know, and names that revision.
17. **DOC-FR-ZOFI** The skill `documentarian` in `.claude/skills/` tells an agent how to keep the site correct: find the affected pages, read the behavior in the specifications and in the user interface, change the text, take the screenshots again, and run the checks.
18. **DOC-FR-TKNG** The site is published by the workflow of `CIP-ci-pipeline.md` CIP-FR-PGWB, from the state of `main`. No branch holds its output.

## Contract surface
```text
website/                       the project of the site
website/src/content/docs/      one .mdx file for each page
website/src/data/              the text of each setting that has no note
website/src/assets/shots/      <name>-light.webp and <name>-dark.webp
website/scripts/               the page check, the affected pages, the screenshots

pnpm check                     the page check, the tests of the site,    website/
                               then the type check
pnpm build                     the static site with the link check,      website/
                               then the check of the built site
pnpm affected <revision>       the affected pages                       website/
pnpm shots [name …]            take the screenshots again               website/

https://br5-tech.github.io/synthesis/     the published site
```

The site registers no Tauri command, exposes no operation, and is reachable from no running code path of the application.

## Non-functional requirements
- A page works at a width of 360 pixels and with a keyboard alone. Text has a contrast of at least 4.5:1 in both themes.
- The colors and the type of the site are those of `src/styles/colors_and_type.css`.
- The build needs Node.js and pnpm, and neither a Rust toolchain nor a browser.
