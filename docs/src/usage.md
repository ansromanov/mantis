# Usage & Keybindings

## Basic usage

```sh
mantis                    # view the current directory
mantis path/to/dir        # view a specific directory
mantis file.md            # open a single file directly
mantis --completions bash # generate shell completions (bash, zsh, fish, powershell)
mantis --print-man-page   # print the man page
mantis --language rust < file # force syntax highlighting for piped stdin
mantis --update           # self-update to the latest release
mantis --help             # print help (or -h)
mantis --version          # print version (or -V)
```

Press `?` or `F1` for in-app help, `F10` for the action menu, and `q` to quit.
The menu groups palette actions by area and shows each action's current keybinding.
Set `[ui] menu_bar = true` in `mantis.toml` to keep its row visible for mouse use.

The bottom row shows a few keys for what you are doing right now (the tree, an
open file, a diff, rendered markdown...), plus `F1 help` and `Shift+F10 more…`,
which opens the context menu. Every hint can be clicked, which works exactly
like pressing its key. Turn the row off with `[ui] hints = false`.

## Pager mode

When no `<path>` is given and stdin is piped rather than a terminal, `mantis`
reads stdin instead of walking a directory:

```sh
git diff | mantis          # navigable side-by-side diff
kubectl logs pod | mantis  # highlighted, searchable log output
curl -s https://example.com/file.py | mantis --language python
```

Diff-shaped input (a `diff --git`/`diff --cc` header, an `@@ -` hunk header, or
a `--- `/`+++ ` file-marker pair) renders through the same side-by-side diff
view as git mode, starting in side-by-side layout regardless of the
`[git.diff] side_by_side` setting. Anything else is syntax-highlighted: pass
`--language <name>` (e.g. `--language rust`) to force it, otherwise mantis
sniffs the first line the way `syntect` detects shebangs and mode lines.

The tree pane collapses (there is no path driving the view) and focus starts
in the content pane, but the tree is still there — drag the splitter or
press `Tab` to browse the working directory alongside the piped content.
Keyboard input keeps working normally even though stdin is consumed by the
piped data: mantis reads keys from the controlling terminal (Unix: `/dev/tty`,
Windows: `CONIN$`) instead, the same trick `less` uses. Input is read to EOF
before the UI starts, so very large piped input delays the first frame rather
than streaming incrementally.

## Terminal compatibility

The main panels require at least 80 columns to remain usable. At smaller sizes,
mantis shows a resize message instead of rendering clipped tree and content panes.

### Keyboard enhancement

Every default binding uses plain `Ctrl+letter`, a bare/Shift letter, or a
named key — combinations that work identically on every terminal and OS.
Ctrl+Shift combinations are deliberately not used: kitty reserves
`ctrl+shift` for its own shortcuts (`kitty_mod`), Windows Terminal binds
`Ctrl+Shift+P`/`Ctrl+Shift+F` itself, and legacy terminals (macOS
Terminal.app, plain xterm, many SSH setups) can't even distinguish them from
plain `Ctrl`. Modifier bindings are matched case-insensitively, so CapsLock
or a stray Shift never breaks a shortcut.

On terminals with the kitty keyboard protocol (CSI-u), mantis additionally
matches bindings by physical key position, so shortcuts work on non-Latin
keyboard layouts.

| Terminal | Keyboard enhancement (layout independence) | Full mouse support |
|---|---|---|
| kitty | ✓ Full | ✓ |
| WezTerm | ✓ Full | ✓ |
| Ghostty | ✓ Full | ✓ |
| Alacritty 0.15+ | ✓ Full | ✓ |
| Windows Terminal | ✓ Full | ✓ |
| iTerm2 | ✓ Partial¹ | ✓ |
| macOS Terminal.app | ✗ | ✓ |
| xterm (plain) | ✗ | Partial² |
| Most SSH clients | ✗ | Depends on client |
| tmux (inside any terminal) | ✗ | ✗ |

¹ iTerm2 supports CSI-u (disambiguation + event types) but may not report
alternate keys for all keyboard layouts.

² xterm supports mouse events but the generic mouse protocol (SGR 1006) lacks
drag and release tracking. Enable `xterm-mouse` in tmux or `XTerm*decTerminalID:
> 280` for full SGR mouse.

On terminals without keyboard enhancement, mantis shows a one-time notice and
notes the limitation in the in-app help (`?` → Getting started).

The best terminals for full mantis keyboard support are **kitty, WezTerm,
Ghostty, Alacritty 0.15+**, and **Windows Terminal**.

## Session persistence

`mantis` automatically remembers your workspace state across restarts:
expanded directories, the last open file, scroll position, and git mode.
State is cached outside the project tree (`~/.local/state/mantis/`
or `%APPDATA%\mantis\`) so it survives re-clones and never writes
dotfiles into the repository. Each workspace root gets its own file under
the `sessions/` subdirectory. To reset the session for a directory, quit
and delete its file from the `sessions/` subdirectory in the state directory.

## Tabs

Open more than one project at once: pass multiple paths on the command line
(`mantis dir1 dir2`), or use the command palette's `Open project as new tab`
(type a directory path, `Enter` to open it, `Esc` to cancel; `~` is your home
directory). `New tab in home directory`, in the palette and the Tabs menu,
opens `~` straight away; bind `new_tab_home` in `[keys]` for a key. A `Workspaces`
list appears at the top of the left panel, above the file tree, whenever more
than one tab is open. Each row shows the project name with its git branch and
changed-file count, and the active workspace is highlighted. Click a row to
switch to it, or its `×` to close it; drag a row onto another to reorder. The
list takes at most a third of the panel height and scrolls vertically to keep
the active workspace visible; click the `▴`/`▾` border affordances or use the
mouse wheel on the list to scroll through hidden workspaces.

| Key              | Action                        |
| ---------------- | ------------------------------ |
| `Ctrl+n`         | Open project as new tab        |
| `Ctrl+w`         | Close the current tab          |
| `Ctrl+PageDown`  | Next tab                       |
| `Ctrl+PageUp`    | Previous tab                   |
| `Ctrl+1` … `Ctrl+9` | Select tab 1 … 9             |
| `Ctrl+0`         | Select the last tab             |
| `Ctrl+[` / `Ctrl+]` | Move the current tab left / right |
| `Ctrl+Tab`       | Search open tabs                 |
| `Ctrl+Backspace` | Reopen the last closed tab       |

Tabs can also be reordered by dragging their labels in the strip. Duplicate
root names expand to the shortest unique path suffix, and Git repositories
show their branch and changed-file count, truncating long labels or badges when
the strip is narrow. Reordering
is saved with the workspace manifest; closing a tab saves its per-root session
so reopening it restores that state.

Each tab is fully independent — its own tree, open file, scroll position, and
git mode — using the same per-root [session persistence](#session-persistence)
as a single-root launch. The set of open tabs and which one was active are
also remembered and restored automatically the next time you launch `mantis`
with no path arguments; disable this with `[tabs] restore_on_launch = false`
in `mantis.toml` (see [Configuration](configuration.md)).

The menu row and tree-pane width are workspace chrome, so they stay fixed while
switching between tabs even when projects have different UI settings. The
active tab still supplies the colors and menu actions.

> 💡 **Can't remember a key?** Press `?` or `F1` for the help overlay, or `Ctrl+P`
> to open the command palette and search for an action by name — it shows you
> the shortcut too. New to `mantis`? Start with the [Quick Start](quickstart.md).

The help overlay groups actions using the same categories shown in the command
palette and action menu.

Bindings are editor-style (VS Code / Sublime conventions) and fully remappable
— see [Keybindings](configuration.md#keybindings) for the complete list and
the `tree:`/`content:` scoping syntax. The defaults are the same on every
platform and use `Ctrl` (never a Ctrl/Cmd mix). Letters are case-insensitive:
`c` and `C` do the same thing, and each letter means one action in a panel.
Letters marked (tree) or (content) only work while that panel is focused. Any
action is also reachable from the command palette (`Ctrl+P`).

## Global

These work no matter which panel is focused.

| Key                    | Action                  |
| ---------------------- | ----------------------- |
| `Ctrl+c`, `q`          | Quit (from the main screen; in a popup `q` closes it or types) |
| `F1`, `?`              | Toggle help             |
| `F10`                  | Open the action menu    |
| `Ctrl+P`               | Command palette (fuzzy-find any action) |
| `Tab`                  | Switch panel            |
| `/`                    | Tree filter (tree) / in-file search (content) |
| `Ctrl+T`               | Global fuzzy file-name picker |
| `Ctrl+F`, `f` (tree)   | Content (full-text) search |
| `Ctrl+L`                | Force a full redraw if the terminal frame is corrupted |
| `Ctrl+r`, `F5`, `r` (tree) | Reload tree         |
| `Ctrl+e`, `e` (tree)   | Open current file in `$EDITOR` |
| `y` (tree)             | Copy absolute path to clipboard |
| `u` (tree)             | Copy path relative to tree root to clipboard |
| `y` (content)          | Copy current line (or selection if any) to clipboard |
| `c` (content)          | Copy entire file content to clipboard |
| `[` / `]` (content)    | Jump back / forward through visited locations |
| `.` (tree)             | Toggle hidden files     |
| `c` (tree)             | Git history (commits) of current file |
| `a` (tree)             | Repository commit log   |
| `Ctrl+O`               | Recent files (jump to a recently opened file) |
| `Ctrl+g`               | Go to line              |
| `@` (content)          | Open the symbol outline (Rust files) |
| `!` (content)          | Open diagnostics for the current file (Python files, needs ruff) |
| `Ctrl+b`               | Toggle full-file blame (dedicated pane replacing the tree) |
| `b` (content)          | Toggle single-line blame bar for the active line |
| `t` (tree)             | Theme picker            |
| `Ctrl+D`               | Toggle git mode (changed files + diffs; the pickers above scope to changed files) |
| `d` (tree)             | Toggle flat / tree view in git mode |
| `w` (tree)             | Toggle watching the open file for changes |

## Tree panel

| Key                  | Action                       |
| -------------------- | ---------------------------- |
| `Up`/`k`, `Down`/`j` | Move selection               |
| `Enter`/`Right`/`l`  | Expand directory / open file |
| `Left`/`h`           | Collapse directory / go up   |
| `Backspace`          | Go up one directory (stops at the directory mantis was launched from) |
| `-`/`=`              | Collapse all / expand all    |
| `g`/`Home`, `End`     | Jump to first / last entry  |
| `m`                  | Toggle bookmark (mark) on the open file |
| `b`                  | Open the bookmarks picker    |

Bookmarks are stored per workspace and restored across sessions. Use the
bookmarks picker to fuzzy-filter the pinned files, then press `Enter` to open
one. The default bindings are tree-scoped; you can change them in
`mantis.toml`.

### Jump back and forward

mantis remembers where you were before each jump: opening a file from the
file picker, content search, recent files or bookmarks, go to line, the symbol
outline and the diagnostics list. Press `[` in the content panel to go back to
the previous location (file and line) and `]` to go forward again, like
`Ctrl+O` / `Ctrl+I` in vim or Back / Forward in an editor. Moving the cursor
and previewing files from the tree are not jumps. Each tab keeps its own list
for the session; locations in files that were deleted are skipped. The actions
are `jump_back` / `jump_forward` in the command palette and in `[keys]`.

## Content panel

The content pane has a **line cursor** (visible as a highlighted full-width row). Use `Up`/`Down` to move it, then press `b` to show a single-line blame bar for the highlighted line.

When full-file blame is toggled on (`Ctrl+b`), the tree panel is replaced by a dedicated blame pane listing every line's commit hash, author, date, and subject, kept in sync with the content cursor. Clicking a row in the blame pane jumps the cursor there and opens the single-line blame bar.

| Key            | Action                       |
| -------------- | ----------------------------- |
| `Up`/`k`, `Down`/`j` | Scroll / move line cursor |
| `PageUp`/`PageDown`  | Page up / down         |
| `Ctrl+Home`/`g`, `Ctrl+End` | Jump to top / bottom |
| `Left`/`Right` | Horizontal scroll (when wrap off) |
| `Home`/`0`     | Reset horizontal scroll      |
| `Space`        | Toggle fold at cursor        |
| `Ctrl+g`       | Go to line                   |
| `b`            | Blame the active line        |
| `/`            | In-file search               |
| `n`/`p`        | Next / previous hunk (in a diff) |
| `s` / `v`      | Cycle staged/unstaged / side-by-side diff (in a diff) |
| `m`            | Toggle raw/rendered markdown |
| `z` / `#`      | Toggle word wrap / line numbers |
| `i` / `t`      | Toggle JSON pretty-print (indent) / CSV table view |
| `c`            | Copy the whole file          |
| `[` / `]`      | Jump back / forward          |
| `f`            | Toggle log follow mode       |

Display toggles have content-pane keys too: `z` word wrap, `#` line numbers, `i` JSON
pretty-print and `t` CSV/TSV table view. In a diff, `v` switches side-by-side/unified and
`s` cycles staged/unstaged. Every action is also in the command palette (`Ctrl+P`) with its
current binding, and any key can be changed in `mantis.toml`.

### CSV and TSV table view

`.csv` and `.tsv` files are parsed (supporting RFC 4180 quotes and escaped characters) and rendered as aligned tables with Unicode box-drawing borders and headers. Like JSON pretty-printing, table formatting respects `prettify_size_limit` (files exceeding the limit show as raw text). You can toggle between table view and raw text using the command palette (`Ctrl+P` → "Toggle CSV/TSV table view") or by binding `toggle_table_view` in `mantis.toml`. Wide tables can be scrolled horizontally with `Left`/`Right`.

### Rendered markdown and line numbers

Markdown files (`.md`, `.markdown`) are rendered by a built-in renderer: headings, lists, block quotes, code blocks and tables are styled with the active theme, and the rendered view is already on screen the moment the file opens. Line numbers are hidden in the gutter for the rendered view, because rendered content collapses blank lines, strips code fences and restructures formatting, so rendered-line numbers don't correspond to source-file line numbers.

Press `m` in the content pane (or run "Toggle markdown render" from the command palette) to switch between the raw file and the rendered view. Files larger than 2 MiB are shown raw.

## Git features

### Tree colors

Files and folders in the tree are colored by their git status:

| Color  | Meaning |
| ------ | ------- |
| Green  | New / untracked |
| Yellow | Modified |
| Red    | Deleted |
| Gray   | Ignored |

A directory takes the color of the most significant change inside it.

### Status bar

The status bar shows a git summary when inside a repository:

```
[branch  +ahead -behind  N changed]
```

### Git mode and diff navigation

| Key                 | Action |
| ------------------- | ------ |
| `Ctrl+D`             | Toggle git mode — show only changed files; opening a file shows its diff |
| `d` (tree)           | Toggle flat list / nested tree (git mode only) |
| `n` / `p`            | Jump to next / previous change hunk |
| `s` / `v`            | Cycle staged/unstaged / toggle side-by-side diff |
| `b` (content)        | Blame the current line: hash, author, date, summary |
| `c` (tree)           | File history — pick a commit to view its diff |
| `a` (tree)           | Repository commit log |

## Search

Every "find" opens the same window: the command palette (`Ctrl+P`) in the
matching mode, so it looks and behaves the same however you open it.

- **`Ctrl+T`** — find a file by name (palette `/` mode), from either panel.
- **`Ctrl+F`** (or `f` in the tree) — search file contents (palette `#` mode)
  across all files, or only changed files in git mode. `Tab` switches between
  names and contents; `Ctrl+R`, `Ctrl+A` and `Ctrl+W` toggle regex,
  case-sensitive and whole-word matching.
- **`Ctrl+G`** — go to a line in the open file (palette `:` mode), from either
  panel.
- **`@`** / **`!`** — symbols / diagnostics of the open file (palette `@` / `!`).
- **`/`** — stays local: in the tree it filters names inline; in the content
  panel it opens the in-file search bar.

When a shortcut opens the palette in a mode, `Esc` closes it; when you switch
modes by typing a prefix in `Ctrl+P`, `Esc` (or Backspace on an empty query)
returns to the command list.

Open any search popup and just start typing to filter.
In git mode (`Ctrl+D`), searches are automatically scoped to only the
changed files — the popup title shows "(changed files)" to make this visible.

| Key       | Action                          |
| --------- | ------------------------------- |
| *(type)*  | Filter results                  |
| `Up`/`Down` | Navigate results              |
| `Tab`     | Switch files / content mode     |
| `Enter`   | Open selected result            |
| `Esc`     | Close search                    |
| `Ctrl+A` | Toggle case-sensitive matching (`[Aa]`) |
| `Ctrl+W` | Toggle whole-word matching (`[\b]`) |
| `Ctrl+R` | Toggle regular-expression matching (`[.*]`) |

The toggles apply to content search (`f`) and the in-file search bar (`/`);
the active options are shown as highlighted `[Aa] [\b] [.*]` indicators.

## Command palette

Press `Ctrl+P` to open a searchable list of **every** action, each shown
next to its current keybinding. Type to fuzzy-filter (e.g. "blame", "theme",
"json"), navigate with `Up`/`Down`, and press `Enter` to run the highlighted
command. It's the fastest way to discover what `mantis` can do without
memorizing keys.

Commands that don't apply to the current state (e.g. "Toggle JSON
pretty-print" with no JSON file open, or "Toggle blame" outside a git repo)
are shown dimmed with the reason in place of their description. Selecting
one anyway sets a status-bar message explaining why it didn't run, instead
of silently doing nothing.

### Prefix routing

The palette is also a unified quick-open: type one of these characters as
the **first** character of the query to switch what it searches:

| Prefix | Mode                                        |
|--------|---------------------------------------------|
| (none) | Commands (the default list above)           |
| `>`    | Commands (explicit alias)                   |
| `/`    | File search (fuzzy file names)              |
| `#`    | Content search (grep across files)          |
| `:`    | Go to line (`42`, `+5`, `-3`)               |
| `@`    | Symbols in the open file                    |
| `!`    | Diagnostics in the open file                |

In the file/content modes, `Tab` toggles between the two (just like the
standalone search overlay), and `Enter` opens the selected result. Backspace
on an empty routed query — or `Esc` — returns to the commands list; a second
`Esc` closes the palette.

With a language provider that supports symbols enabled, type `@` after opening
the palette to fuzzy-search the current file's functions, types, and other
symbols. Press `Enter` to jump to the declaration. Press `@` in the content
pane to open the same outline with the symbol containing the cursor selected.
The status bar shows the enclosing symbol as a scope breadcrumb.

For Python files (`.py`, `.pyi`) mantis runs [`ruff`](https://docs.astral.sh/ruff/)
in the background when the file opens, if it is installed (no setup needed; if
`ruff` is missing there are simply no diagnostics). Type `!` to search
the current file's diagnostics. Press `Enter` to jump to the selected location.
The content gutter marks diagnostic lines, while the status bar shows diagnostic
counts and the active line's message.

## Kubernetes manifests

For YAML files that contain Kubernetes manifests (documents with `apiVersion` and
`kind`), the status bar shows the resource under the cursor, e.g.
`[Deployment/web (prod)]`, plus per-kind counts when the file holds several
resources (`3 Deployments · 2 Services`). Detection is heuristic, not a full YAML
parse. The segment id is `k8s` (see `[statusbar]` in the configuration docs).

## Reporting a bug

Run **"Report a bug (save diagnostics locally)"** from the command palette to
open an interactive modal where you can write a description and preview the
collected diagnostics. Submitting the modal (`Ctrl+S` or `Ctrl+Enter`) saves the
report locally, attempts to open the GitHub issue creator in your browser
prefilled with the report, and falls back to copying the report to your clipboard
if needed. See [Bug Reports](bug-reports.md) for exactly what the
report contains.

## Git mode history

`c` (while the tree is focused) opens the file's git history in both normal
and git mode. The diff of a selected commit stays on screen and won't be
replaced by live file-watcher updates. Press `Esc` or reload (`Ctrl+r`/`F5`)
to return to the current file (or the working-tree diff in git mode).

## Open in your editor

Press `Ctrl+e` (or `e` while the tree is focused) with a file open to launch
it in your editor. `mantis` uses `$VISUAL`, then `$EDITOR`, preferring `nano`
over `vim` when neither is set. The TUI suspends while the editor runs and
resumes when you exit; the file is reloaded afterwards so you see your changes.

The editor opens at the cursor line when mantis knows how to ask for one:
`+N file` for vi, vim, nvim, nano, emacs, micro and kakoune; `--goto file:N`
for VS Code and its forks (`code`, `codium`, `cursor`, `windsurf`); `file:N`
for Helix (`hx`), Zed and Sublime Text (`subl`). Other editors get the file.

> 💡 `$EDITOR` can include arguments — e.g. `export EDITOR="code --wait"` opens
> the file in VS Code and waits for you to close the tab before returning.

To override the editor without setting environment variables, add to
`mantis.toml`:

```toml
[general]
editor = "code --wait"
```

When `$VISUAL` and `$EDITOR` are both unset and no config override exists,
`mantis` probes for `nano`, then `vim`, and shows a status-bar hint on
return so you know how to change it.

## Copying

Copy actions live in the `Copy` menu, the command palette and the right-click
menus. Besides paths, lines and whole files:

- **Copy path:line reference** (`copy_reference`) copies `src/main.rs:42`, or
  `src/main.rs:10-24` when text is selected.
- **Copy as markdown block** (`copy_markdown_block`) copies the selected lines,
  or the whole file without a selection, as a fenced code block with the
  language and a `path:line` header, ready to paste into a chat or prompt:

  ````text
  src/main.rs:10-12

  ```rs
  fn main() {
      run();
  }
  ```
  ````

Both are unbound by default; bind them in `[keys]`. When no system clipboard
is available (over SSH, or on a machine without X11/Wayland) mantis copies
through the terminal with the OSC 52 escape, which most terminals support; in
tmux, enable `set -g set-clipboard on`.

## Status bar

The status bar at the bottom of the screen shows context-sensitive information
about the open file:

- **`Ln N`** — the active (highlighted) line number, 1-indexed.
- **`[Language]`** — the detected syntax name from syntect (e.g. `[Rust]`,
  `[Python]`, `[TOML]`). Hidden when the file type is not recognised or when
  viewing a diff.
- **Scroll percentage** — how far through the file the content pane is
  scrolled.
- **Encoding and line endings** — shown when `I` (file info) is toggled on.

Click the git, worktree, line, language, fold, error, update, or file-info
segment to open its related picker or perform its action. Segments hidden by
the status-bar width limit cannot be clicked.

## Code folding

Press `Space` to fold or unfold the block at the cursor. A fold gutter appears
in the content pane when foldable regions are detected, and the status bar shows
fold stats. Fold regions are computed while the file loads, so they are present
on the first frame. Built-in detectors cover YAML (by indentation), Rust, Go,
CSS/SCSS/Less, JavaScript/TypeScript (brace blocks), Python (indentation), shell
scripts, Terraform/HCL (blocks; comments, quoted strings and heredocs are
ignored), Go/Helm/Jinja templates, and JSON.

Objects and arrays in `.json` files fold against the pretty-printed view, so
regions line up whether or not the file was originally minified.

INI-family files (`.ini`, `.service`, `.timer`, `.conf`, `.properties`, `.cfg`,
`.desktop`) fold by section. SQL files (`.sql`) fold multiline statements and
common procedural blocks such as `BEGIN`, `CASE`, `IF`, and `LOOP`; comments and
quoted strings are ignored.

## JSON pretty-printing

Viewing a JSON file? Use the command palette (`Ctrl+P` → "Toggle JSON
pretty-print") to reformat it with indentation for easier reading, and again
to return to the raw text. Handy for minified `.json`. There's no default key
for this — bind `toggle_pretty_json` in `mantis.toml` if you want one.

## JSON Lines

Files ending in `.jsonl` or `.ndjson` are shown as one compact object per line.
Press `Space` on an object to expand it into formatted JSON in place; press
`Space` again to collapse it. Invalid or partially-written lines remain visible
as plain text, which keeps mixed structured logs readable.

## Secret masking

Credential-shaped files such as `.env`, `.pem`, `credentials`, and `kubeconfig`
are masked by default. Values use a fixed-width placeholder so their length is
not exposed. Use the command palette action `Toggle secret reveal` to reveal or
mask the current file for the session; the value is never persisted.

Set `content.mask_secrets = false` to disable this protection.

Use the command palette action `Open JSON query bar` to filter or project JSON
and JSONL. The supported subset includes `.a.b[0]`, `.items[]`, `{name, image}`
and `select(.level == "error")`. Invalid queries keep the last valid result;
press `Esc` to restore the unfiltered view.

## Log follow mode

When viewing log files (detected via `.log` extension or level/timestamp sniffing), mantis automatically enables log mode.
- Press `f` in the content pane to toggle log follow mode.
- When follow mode is enabled and pinned (default), mantis auto-scrolls to the tail when new logs are appended to the file.
- Navigating upwards (e.g., `Up`/`k`, `PageUp`) will temporarily unpin follow mode to let you read earlier lines. Navigating to the bottom (e.g., `Ctrl+End`) will re-pin follow mode.
- Press `&` to open the filter bar. Typing a query will filter the visible log lines to only those containing the query.

## Mouse

When `[ui] menu_bar = true`, hover over a menu name to open its dropdown and
click an action to run it. Unavailable actions appear dimmed. F10 opens the
same menu even when the persistent row is disabled.

- **Click** a tree row to select it — opens a file, or folds/unfolds a
  directory.
- **Double-click** a directory to make it the new tree root.
- **Click** a pane to focus it.
- **Click** a status-bar segment to open its related picker or perform its
  action. The git, worktree, line, language, fold, error, update, and file-info
  segments are clickable when visible.
- **Scroll wheel** scrolls whichever pane is under the cursor.
- **Double-click** a breadcrumb segment to navigate to that directory.
- In the search and history popups, **single-click** selects an entry and
  **double-click** activates it.
- **Right-click** a tree row, content line, breadcrumb, blame annotation, diff
  hunk, or tab to open its context menu. `Menu` or `Shift+F10` opens the menu
  for the focused tree row or content cursor, and **Open context menu** is also
  available in the command palette. Tree menus include file and directory
  operations, bookmarks, scoped search, copying, and a Git submenu when the
  action applies. Content menus include copy, go-to-line, blame, fold, and
  revision actions. Breadcrumb, tab, and status-bar menus offer navigation and
  picker actions. Status-bar menus use the clicked visible segment to offer its
  related navigation action, such as go-to-line on the cursor segment or Git
  history on the branch segment.
  Navigate with the mouse or `j/k`/arrows, open a submenu with Enter or Right,
  return with Left or Esc, activate with Enter or a left-click, and dismiss
  with `Esc` or a click anywhere else.

### Worktree switcher and agents view

When a repository has multiple linked worktrees, use the command palette and
choose `Open worktree switcher`. The picker opens immediately with one row per
worktree; a background scan then fills in the columns:

| Column | Meaning |
| --- | --- |
| marker | `●` an agent session wrote in the last two minutes, `○` an older session |
| WORKTREE / BRANCH | the worktree directory and its branch; a linked worktree is prefixed with its project (`mantis/feat`), as is its tab in the workspace list while that label is unique among open tabs |
| VS BASE | commits ahead (`↑`) and behind (`↓`) the default branch |
| COMMIT | files changed by the branch's commits since the merge-base |
| DIRTY | uncommitted files (staged, unstaged and untracked) |
| AGENT / LAST / TASK | the coding agent(s) detected, the last activity and the session's title or first prompt |

The default branch is the target of `origin/HEAD`, else `main`, else `master`.
The line under the list shows the selected worktree's path, its base and any
further agents. Type to filter by name, branch, agent or task, then press Enter
to switch the tree to that worktree. The status bar shows the total worktree
count when more than one is available.

Press Ctrl+Enter on a worktree to open it in a new tab. If that worktree
already has a tab, Mantis activates it instead of creating a duplicate. The
command palette also offers `Open worktree in new tab`, where Enter opens the
selected worktree in its own tab. Each tab keeps its own session state.

Press Ctrl+R to **review a worktree's changes against its base**: Mantis opens
the worktree in a tab, in git [compare mode](git.md#compare-mode) against the
merge-base with the default branch, so the tree lists everything the branch
changed: its commits and its uncommitted (including new, untracked) files.
The palette's `Agents view (worktrees, sessions, changes)` opens the same list
with Enter set to this review.

Agent detection is read-only, local and best effort. It runs only when the
view opens, reads the newest few session files and only their first 64 KB,
and is cached for a few seconds. Unknown formats are skipped quietly.

| Agent | Where Mantis looks |
| --- | --- |
| Claude Code | `$CLAUDE_CONFIG_DIR/projects/<encoded cwd>/*.jsonl` and the subagents they launch (`<session>/subagents/*.jsonl`, titled by their description); a session belongs to the worktree it was last working in (default `~/.claude`) |
| Codex CLI | `$CODEX_HOME/sessions/YYYY/MM/DD/rollout-*.jsonl` (default `~/.codex`) |
| opencode | session JSON files under `$XDG_DATA_HOME/opencode/storage/session` (default `~/.local/share/opencode`) |
| Aider | `.aider.chat.history.md` in the worktree |
| any | a branch named `claude/…`, `codex/…`, `cursor/…`, `copilot/…`, `opencode/…`, `devin/…` or `jules/…` |

A session belongs to the worktree that contains its working directory.
