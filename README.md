# Synthesis

**A desktop application where you plan a change with AI agents, then let a coding agent build it.**

```
Write a change  →  Discuss it with agents  →  Implement it  →  Review and merge
```

You describe what you want in plain words. Agents ask questions and propose edits until the change is clear. Then a coding agent, such as Claude Code, Codex, or Mistral Vibe, does the work in a container on its own Git branch, and a second session reviews it. Synthesis opens a pull request, and you read the result and merge it.

Synthesis does not decide for you, and it does not replace your coding agent. It is one place to plan the work, watch it, and review it. You bring your own AI keys and subscriptions.

> **Early development.** Version 0.1.0, for one person. There are no releases: you build it from source.

## Documentation

**[br5-tech.github.io/synthesis](https://br5-tech.github.io/synthesis/)**

- [Install](https://br5-tech.github.io/synthesis/start/install/): what you need on macOS, Linux, and Windows.
- [Your first change](https://br5-tech.github.io/synthesis/start/first-change/): from an idea to a merge.
- [The Factory](https://br5-tech.github.io/synthesis/plan/factory/): drive a whole product from one design.
- [Troubleshooting](https://br5-tech.github.io/synthesis/reference/troubleshooting/): when something does not work.

## Build from source

You need Git, Node.js, pnpm, and Rust, and the system packages that the [Install](https://br5-tech.github.io/synthesis/start/install/) page names for your operating system.

```bash
git clone https://github.com/BR5-TECH/synthesis.git
cd synthesis
pnpm install
pnpm tauri dev     # start the application
task build         # or make an application bundle, with https://taskfile.dev
```

## Contribute

- [CLAUDE.md](CLAUDE.md): the rules and the commands for people and agents. `task --list` shows each task.
- [specifications/](specifications/): the behavior of each part. A change starts there.
- [docs/HLD.md](docs/HLD.md): the design of the product.
- [website/](website/): the source of the documentation.

## License

[Business Source License 1.1](LICENSE). Use Synthesis to build any software, also commercial software: what you build is yours. You can read, change, and share the source, but you cannot sell Synthesis, or a changed version of it, as a product or a service. Each version becomes Apache License 2.0 four years after it is published. Versions published before this license stay under Apache License 2.0.
