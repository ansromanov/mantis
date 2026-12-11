<p align="center">
  <img src="media/logo.png" alt="mantis logo" width="160">
</p>

# mantis

**An instant terminal code browser.**

**Linux / macOS:**
```sh
curl -fsSL https://raw.githubusercontent.com/ansromanov/mantis/main/install.sh | sh
```

**Windows (PowerShell):**
```powershell
irm https://raw.githubusercontent.com/ansromanov/mantis/main/install.ps1 | iex
```

Homebrew, AUR and source builds: [all install options](#install). Pre-1.0 ([status and limits](#status-and-known-limits)).

`mantis` is a fast, lightweight tree viewer for reading code in your terminal:
syntax highlighting, fuzzy search, and code folding in one small binary. No
config required. Built with
[ratatui](https://ratatui.rs).

<p align="center">
  <img src="media/intro.png" alt="mantis" width="800">
</p>

<p align="center">
  <a href="https://ansromanov.github.io/mantis/demo.html">▶ Watch the 40-second demo</a>
  · or <code>asciinema play media/demo.cast</code>
</p>

## Install

| Platform | Command |
| --- | --- |
| **Linux / macOS** | `curl -fsSL https://raw.githubusercontent.com/ansromanov/mantis/main/install.sh \| sh` |
| **Windows (PowerShell)** | `irm https://raw.githubusercontent.com/ansromanov/mantis/main/install.ps1 \| iex` |
| **Homebrew** (macOS / Linux) | `brew tap ansromanov/mantis https://github.com/ansromanov/mantis && brew install mantis` |
| **Arch Linux (AUR)** | `yay -S mantis-bin` (or `paru -S mantis-bin`) |
| **From source** | `cargo install --git https://github.com/ansromanov/mantis` |
| **Manual download** | binaries + `SHA256SUMS` on the [releases page](https://github.com/ansromanov/mantis/releases) |

The install scripts need no Rust toolchain: they download the prebuilt binary for
your platform, verify its checksum and put it on your `PATH`. Details, env
overrides and checksum verification: [installation docs](https://ansromanov.github.io/mantis/installation.html).

> Don't use `cargo install mantis` — that crates.io name is an unrelated placeholder.

## Quick start (5 minutes)

```sh
mantis                 # open the current directory (or: mantis path/to/dir, mantis file.md)
```

1. **Move:** `↑`/`↓` (or `j`/`k`), `Enter` or `→` opens a file / expands a folder, `Tab`
   switches between the tree and the file view. The mouse works too.
2. **Find a file:** `Ctrl+T` (by name) — type to filter, `Enter` to open.
3. **Search contents:** `Ctrl+F` across the tree; `/` inside the open file.
4. **Git:** inside a repository, `Ctrl+D` shows only changed files with diffs,
   `Ctrl+b` toggles blame, `c` shows file history.
5. **Discover everything else:** `Ctrl+P` is a fuzzy command palette listing every
   action with its key; `F1` or `?` is the help screen. `Ctrl+e` opens the file in `$EDITOR`.
6. **Quit:** `Ctrl+c` or `q`.

The longer walkthrough is the [Quick Start guide](https://ansromanov.github.io/mantis/quickstart.html).

## Why mantis?

`mantis` does one job: **move through a codebase and read it, fast**. It opens in
milliseconds, needs zero config, and stays out of your way. It is *not* an editor —
when you want to change something, press `Ctrl+e` to jump into your `$EDITOR`.

| | **mantis** | **Vim / Neovim** | **VS Code** | **Zed** | **Sublime Text** |
| --- | --- | --- | --- | --- | --- |
| Interface | Terminal (TUI) | Terminal (TUI) | GUI (Electron) | GUI (native/GPU) | GUI (native) |
| Footprint | Single ~MB binary | Light core | Hundreds of MB + RAM | Native app (tens of MB) | Native app (tens of MB) |
| Setup to be useful | **Zero** — just run `mantis` | Hours of config & plugins | Install + extensions + indexing | Minimal | Minimal |
| Starts in | Milliseconds | Fast (slower with a big config) | Seconds | Fast | Fast |
| Fuzzy + full-text search | Built in | Plugins (fzf/telescope) | Built in | Built in | Built in |
| Syntax highlighting | Built in | Built in | Built in | Built in | Built in |
| Price | Free / OSS | Free / OSS | Free | Free / OSS | Paid (free eval) |

mantis is the only row that's a read-only viewer — that's the whole pitch. Where the
editors edit, mantis just gets you in, around, and back out fast, in any terminal.

### What mantis is *not*

Be clear about the trade-offs before you install:

- **Not an editor.** No insert mode, no buffers, no saving — it reads, it doesn't
  write. Editing means handing the file to `$EDITOR`.
- **No LSP / IntelliSense.** No autocomplete, go-to-definition, or refactoring. It
  highlights syntax and shows a lightweight symbol outline (Rust) and `ruff`
  diagnostics (Python); it doesn't understand your code beyond that.
- **No integrated terminal, debugger, or task runner.** It's a viewer, not an IDE.
- **Fewer batteries.** A deliberately small feature set — less out-of-the-box than VS Code.
- **Terminal-bound.** A TUI in your terminal, not a GUI; icons need a Nerd Font.

If you want a fast, throwaway way to **explore a repo, read a file, or skim a
project** without launching a heavyweight editor, that's exactly the gap `mantis`
fills.

## Features

**Navigation**
- Tree navigation by keyboard or mouse, respecting `.gitignore`
- Breadcrumb path bar; change root, go up a directory, double-click to descend
- Project tabs / workspaces, bookmarks, recent files (`Ctrl+O`), right-click context menus
- Code folding (`Space`) — language-aware regions, ready on the first frame
  (Rust, Go, Python, JS/TS, CSS, shell, HCL, SQL, YAML, TOML/INI, JSON, templates)

**Search**
- Fuzzy file-name search (`Ctrl+T`) — fzf-style, as you type
- Full-text content search (`Ctrl+F`) across the tree
- In-file search (`/`), go-to-line (`Ctrl+G`), symbol outline (`@`, Rust)

**Viewing & rendering**
- Syntax highlighting for a wide range of languages
- **Built-in markdown rendering** — headings, lists, tables, code blocks; `m` toggles raw
- JSON pretty-print and path queries, CSV/TSV tables, JSON Lines
- Python diagnostics via [`ruff`](https://docs.astral.sh/ruff/) (if installed) and
  Kubernetes manifest facts in the status bar
- Word wrap, line numbers, and a status bar (line, language, scroll, encoding)

**Git**
- Status-colored tree, working-tree diffs (unified or side-by-side), file history,
  per-line and full-file blame, worktree switcher, and a git mode that scopes
  everything to changed files (`Ctrl+D`)

**Productivity**
- Command palette (`Ctrl+P`) — fuzzy-find every action with its keybinding
- Open in your `$EDITOR` (`Ctrl+e`) and drop back into `mantis` when you're done
- Auto-reload on disk change; session persistence (expanded dirs, open file,
  scroll) restored on restart, cached outside the repo
- Pager mode: `git diff | mantis --language diff`

**Customization**
- Live theme switching — built-in presets, fully recolorable
- Remappable keybindings and configurable layout via a simple TOML file
- Nerd Font file-type icons (optional), full mouse support

## Usage

```sh
mantis                          # view the current directory
mantis path/to/dir              # view a specific directory
mantis file.md                  # open a file directly
mantis --completions bash       # generate bash completions
mantis --print-man-page         # print the man page (mantis.1)
mantis --language rust < file   # highlight piped stdin as rust
mantis --update                 # self-update to the latest release
```

Press `F1` for in-app help (or `?`), and `Ctrl+c` to quit. For the full keybinding
list and every action name, see the
[Usage & Keybindings guide](https://ansromanov.github.io/mantis/usage.html) — or
press `Ctrl+P` in-app to fuzzy-find any action with its binding.

Shell completions for **bash**, **zsh**, **fish**, and **PowerShell** are generated
automatically by the install script and Homebrew formula. Alternatively:
```sh
mantis --completions bash > /etc/bash_completion.d/mantis
mantis --completions zsh > /usr/local/share/zsh/site-functions/_mantis
man mantis    # view the man page
```

## Status and known limits

mantis is **0.x**: expect rough edges and occasional breaking changes to keybindings
or `mantis.toml` between minor releases (see the [release digests](https://ansromanov.github.io/mantis/releases.html)
and [roadmap](https://ansromanov.github.io/mantis/roadmap.html)). Known limits:

- A viewer, not an editor, and no LSP (see *What mantis is not* above).
- Symbol outline only for Rust; code folding covers the languages listed under Features.
- Git features shell out to the `git` CLI, so `git` must be on your `PATH`.
- Icons need a Nerd Font; a 24-bit-color terminal is recommended.
- Tested mainly on Linux and macOS; Windows is supported but less exercised.
- Packages exist for Homebrew and the AUR only; Debian/Ubuntu and winget are open issues.

Found a problem? [Open an issue](https://github.com/ansromanov/mantis/issues/new/choose).

## Documentation

- [Usage & Keybindings](https://ansromanov.github.io/mantis/usage.html) — every key and action
- [Configuration](https://ansromanov.github.io/mantis/configuration.html) — `mantis.toml` options and `[keys]`
- [Themes](https://ansromanov.github.io/mantis/themes.html) — presets and every recolorable role
- [Installation](https://ansromanov.github.io/mantis/installation.html) · [Quick Start](https://ansromanov.github.io/mantis/quickstart.html) · [Git features](https://ansromanov.github.io/mantis/git.html) · [Roadmap](https://ansromanov.github.io/mantis/roadmap.html)
- Annotated config reference with every default: [`mantis.toml`](mantis.toml)

See [`example.md`](example.md) for a document that exercises the built-in markdown
renderer (press `m` to toggle raw/rendered).

## Development

```sh
just build     # debug build
just run .     # run against the current directory
just test      # run the test suite
just clippy    # lint
```

## Contributing

Contributions are welcome — issues labelled [good first issue](https://github.com/ansromanov/mantis/labels/good%20first%20issue) are a good start. See [CONTRIBUTING.md](CONTRIBUTING.md) for how to build,
test, and submit a pull request, plus the branch/commit conventions and what CI
checks. Project conventions in depth live in [AGENTS.md](AGENTS.md).

## Related projects

- [chappe](https://github.com/ansromanov/chappe) — coordination chat for AI agents.
- [lineworker](https://github.com/ansromanov/lineworker) — keeps pull requests moving, never merges.

## License

[MIT](LICENSE) © Andrei Romanov. Releases up to v0.30.0 remain available under GPL-3.0-or-later; later versions are MIT.
