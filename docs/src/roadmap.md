# Roadmap

> Last updated: 2026-12-11 (current release: v0.30.0). Living document — open
> [issues](https://github.com/ansromanov/mantis/issues) and
> [milestones](https://github.com/ansromanov/mantis/milestones) are the source of
> truth for status; this page explains the *why* and the sequencing. What already
> shipped is in the [release digests](releases.md).

## Positioning: the reading tool for the AI era

mantis's pitch has always been *a fast way to read code without launching an
editor*. The opportunity in front of it: **in agent-driven development, humans
write less and read more.** Every coding-agent session produces diffs someone
must review, logs someone must check, YAML someone must sanity-check. Editors
are optimized for writing; mantis can own the *reading and reviewing* half of
the loop — for humans **and** for the agents themselves.

**Vision:** *mantis is the review cockpit for humans working with AI agents,
and the fastest repo-reading surface for the agents themselves.*

### Personas

1. **Backend engineer** — reads unfamiliar services, reviews PRs and agent
   diffs, jumps between code and JSON/YAML fixtures.
2. **DevOps / SRE** — lives over SSH; reads k8s manifests, Terraform, `.env`s,
   and logs; needs instant startup on remote boxes.
3. **AI engineer / agent operator** — runs coding agents; wants to watch what
   the agent changes in real time, feed context into prompts, and give agents
   tools they can call.

### Non-goals (the moat)

Every feature below stays **read-only and zero-config by default**. mantis will
not grow: editing, LSP/IntelliSense, an embedded terminal, a debugger, or a
scripting or plugin runtime. When a feature needs to *write*, it hands off (to
`$EDITOR`, to the clipboard, to stdout).

---

## The four pillars

### 1. Agent review cockpit
*Epic: [#469](https://github.com/ansromanov/mantis/issues/469)*

The highest-leverage new surface. The primitives already exist (file watcher,
git status/diff, side-by-side rendering) — this pillar composes them:

- **Prompt-ready copy** — copy selection/file as a fenced markdown block with
  language and `path:line` header; the format every agent prompt wants.
- **Diff-first startup** — `mantis --diff [base]` opens straight into git mode
  against `HEAD`, a branch, or a range (`main...`).
- **Watch mode / review dashboard** — `mantis --review`: a changed-files panel
  that refreshes while the agent edits; hunk-walking across files; per-file
  "seen" marks.
- **Session summary** — on quit, a plain-text list of files/hunks reviewed.
- **Agents view** ([#989](https://github.com/ansromanov/mantis/issues/989)) —
  which coding agent (Claude Code, Codex, opencode, Aider, ...) works or worked
  in which worktree, what it was asked, whether it is still active, and one
  review of everything it changed against the base branch.

### 2. Machine interface
*Epic: [#470](https://github.com/ansromanov/mantis/issues/470)*

Make mantis useful to the agents themselves. mantis is already a library crate;
expose it without the TUI:

- **Headless JSON CLI** — `mantis cat --range … --json`, `mantis search --json`,
  `mantis tree --json`, `mantis blame --json`.
- **MCP server** — `mantis mcp` exposing file-slice, search, diff, blame, and
  tree tools to any MCP-capable client.
- **Remote-control socket** — `mantis --listen <socket>` so an external agent
  can drive a running viewer ("show the user this diff").

### 3. DevOps reader
*Epic: [#471](https://github.com/ansromanov/mantis/issues/471)*

mantis's home turf is the terminal over SSH; teach it operational data, not
just code:

- **Log follow mode** (tail-style) with level/timestamp colorizing and a
  filter bar; **JSONL** rendering for structured logs.
- **JSON path breadcrumb** and a jq-style query bar.
- **CSV/TSV table view** ([#71](https://github.com/ansromanov/mantis/issues/71)).
- **Secret masking** for `.env`/credential-shaped files with a reveal toggle.
- **Remote browsing over SSH**
  ([#359](https://github.com/ansromanov/mantis/issues/359)) — sequenced after
  log mode; it multiplies everything else in this pillar.

### 4. Reading UX polish
*Epic: [#472](https://github.com/ansromanov/mantis/issues/472)*

Content search upgrades — scope filters, query history, result export — are
tracked in [#988](https://github.com/ansromanov/mantis/issues/988).

Continuous ergonomics investment: theme live preview, scrollable help,
onboarding hints, regex/case search toggles, sticky scroll, bookmarks, a
context menu, a jump-back navigation stack, line wrap, search result counts.

This pillar is where the overlay count keeps growing (about, blame, and now
help all render scrollable popups; bookmarks and the context menu add more).
Each new scrollable overlay is a prompt to check whether the ad hoc
`xxx_scroll` field + inline key/mouse match introduced for help should
graduate into a shared `ScrollState`-style helper (see AGENTS.md →
Consistency & performance) rather than being copied a third time.

### 5. Language & format intelligence
*Epic: [#602](https://github.com/ansromanov/mantis/issues/602) (absorbing #482 & #485)*

Everything here is built into the binary (the former plugin system was removed
in 0.24; there is no extension protocol to maintain). Language smarts live in
shared core detectors (`fold_detectors`) that run on the loader thread, so
results are present on the first painted frame:

- **Code folding** across core languages (Rust, Go, Python, Shell, JSON, YAML, Terraform/HCL shipped; TypeScript/JS, INI/Systemd, SQL, PowerShell, Templates next).
- **Symbol outline / go-to-symbol** fuzzy picker (regex-based heuristics in core).
- **Scope context in the breadcrumb**, which also feeds sticky scroll
  ([#199](https://github.com/ansromanov/mantis/issues/199)).
- **Per-language statusbar facts** (Kubernetes manifest facts shipped; other language fact summaries next).

### 6. File-type coverage
*Epic: [#602](https://github.com/ansromanov/mantis/issues/602)*

- **Syntax packs** (`.sublime-syntax`, embedded in the binary): TOML, TypeScript/TSX, Dockerfile, Nginx, Justfile, Terraform, Go templates bundled, on top of syntect's defaults (C, C++, C#, Go, Python, JS, Shell, Makefile, YAML, XML, Lua, SQL, ...).
- **Rich viewers** (built in): Markdown, JSON/JSONL, CSV/TSV and images shipped; SQLite/DB views planned.

#### Next, from the maintainer's own projects

Ordered by what the active projects use (Rust, C++ audio plugins with JUCE and
CMake, a Qt/QML desktop app, Rust TUIs for Windows tooling, Python and Go
services, Terraform, Helm, shell dotfiles):

| Priority | File types | Gap today | Work |
|---|---|---|---|
| 1 | C / C++ (`.c .h .cpp .hpp .cc .inl`), C# (`.cs`), Java, Kotlin | highlighted, but **no folding** | add to the brace fold detector; symbol outline patterns for classes, functions, namespaces |
| 1 | CMake (`CMakeLists.txt`, `.cmake`) | no highlighting, no folding | syntax pack; fold `if/endif`, `function/endfunction`, `macro/endmacro`, `foreach/endforeach` |
| 1 | QML (`.qml`), Qt project files (`.qrc .ui` as XML, `.pro .pri`) | QML has neither; Qt XML files not mapped | QML syntax pack + brace folding; map `.qrc`/`.ui`/`.ts` (Qt Linguist) to XML |
| 2 | INI-family highlighting (`.ini .cfg .conf .desktop .service .timer`) | folded, but **not highlighted** | small INI syntax pack shared by all of them |
| 2 | PowerShell (`.ps1 .psm1 .psd1`) | none | syntax pack (already planned) + brace folding |
| 2 | JUCE / Apple metadata (`.jucer`, `.plist`, `.entitlements`) | not mapped | map to XML; show bundle id / version as status-bar facts |
| 2 | Helm (`templates/*.yaml` with `{{ }}`, `values.yaml`, `Chart.yaml`) | Go-template syntax exists but YAML-with-templates is detected as plain YAML | detect chart templates by path and use the template syntax |
| 3 | Lua, Swift, Objective-C++ (`.mm`), GLSL/HLSL shaders | Lua/ObjC highlighted, no folding; Swift and shaders none | brace folding for the highlighted ones; Swift and GLSL syntax packs |
| 3 | Protobuf (`.proto`), `.editorconfig`, `.gitattributes`, `.env.*` variants | none / partial | small syntax packs or mappings |
| 3 | Audio-adjacent data: `.vstpreset`/`.fxp` (binary, show a hex/info view), REAPER project `.rpp` (text, nested `<...>` blocks) | none | `.rpp` folding by `<`/`>` blocks; binary presets get the existing binary-file view with a size/format line |

Every row stays inside the non-goals: built into the binary, zero config, no
runtime plugin loading.

---

## Engineering principles

Every change — feature, fix, refactor — is planned before it's coded, not
improvised diff-by-diff. Two questions guide that planning, in order:

1. **Does this shape already exist somewhere in the app?** (an overlay, a
   picker, a scroll offset, a clamp). If yes, reuse or extend it instead of
   writing a parallel copy.
2. **Will this shape recur?** If a second consumer is foreseeable (the next
   overlay, the next picker), design the shared primitive now so the second
   consumer extends it instead of duplicating it. If not, keep it local —
   this is not license to abstract on the first use case.

`AGENTS.md` → "Consistency & performance" is the enforced version of this
for Rust code; this section states the intent behind that rule so it stays
legible as the codebase (and this roadmap) grows.

---

## Now / Next / Later

Built from open issues; mantis is 0.x, so order and scope can change.

### Now — v0.31, git review and search

Making git mode a real review surface (pillar 1) and content search sharper (pillar 4):

- [#992](https://github.com/ansromanov/mantis/issues/992) per-file "seen" marks for reviewing changes in git mode
- [#994](https://github.com/ansromanov/mantis/issues/994) step through older/newer revisions and diff two revisions of a file
- [#995](https://github.com/ansromanov/mantis/issues/995) show staged renames as renames
- [#993](https://github.com/ansromanov/mantis/issues/993) load file history in the background and page it
- [#988](https://github.com/ansromanov/mantis/issues/988) scope filters, query history and result export for content search

### Next — v0.32, sharing, bookmarks and install

- [#999](https://github.com/ansromanov/mantis/issues/999) copy a permalink to the current line on the git remote (GitHub first, Gitea second)
- [#998](https://github.com/ansromanov/mantis/issues/998) bookmarks: line marks, delete from the picker, missing files
- [#565](https://github.com/ansromanov/mantis/issues/565) uninstall story (`install.sh --uninstall`) — a good first issue
- [#211](https://github.com/ansromanov/mantis/issues/211) APT package / PPA, [#213](https://github.com/ansromanov/mantis/issues/213) winget / MSI

### Later — no issue yet, direction only

- Machine interface: headless JSON CLI, then an MCP server (pillar 2)
- Log follow mode, secret masking, SSH remote browsing (pillar 3)
- File-type coverage table above: C/C++ folding, CMake, QML, INI, PowerShell, Helm
- SQLite / database views
- 1.0 only when the keymap, help and config surface are stable (the release workflow refuses 1.0 without a `STABLE` file)

Security advisories from the dependency audit (currently
[#1013](https://github.com/ansromanov/mantis/issues/1013) and
[#1014](https://github.com/ansromanov/mantis/issues/1014)) are handled outside this order.

Earlier plans (0.13–0.16 and the pillar epics) are closed; see the
[release digests](releases.md) for what shipped.

## North-star metrics

- Time-to-first-render stays **under 50 ms** — every feature is gated on this.
- Weekly installs (Homebrew / install script).
- Share of sessions using git/diff mode — are we becoming the review tool?
- MCP tool-call volume, once shipped.
