# Configuration

> 💡 **Configuration is optional.** `mantis` works great with no config at all. Come
> here when you want to change colors, remap a key, or set a default behavior.

`mantis` reads a `mantis.toml` file. It first looks for one in the directory being
viewed (and its ancestors), then falls back to the global config at
`$XDG_CONFIG_HOME/mantis/mantis.toml` (or `~/.config/mantis/mantis.toml`). These files are
layered from global to local: a nearer project file overrides only the keys it
sets, so a repository can ship its own defaults without hiding global preferences.

## Defaults vs. your config

Configuration has three layers:

- **Built-in defaults** ship inside `mantis` and supply every value. You don't have
  to set anything.
- **Global and project `mantis.toml` files** override the built-in values. They
  are merged from global to project-local, with nearer ancestors taking priority
  only for keys they set.

On first run `mantis` creates a tiny stub `mantis.toml` (just a header comment) next to a
read-only **`mantis.default.toml`** in your config directory. `mantis.default.toml` lists
every option with comments and is **refreshed on every upgrade**, so it always
documents the current set of options. Your own `mantis.toml` is **never modified by an
upgrade** — edit it freely.

When you change a setting at runtime (e.g. switching theme), `mantis` saves only the
keys that differ from the defaults back to your `mantis.toml`, keeping it small. To
see all available options, open `mantis.default.toml`; to change one, copy that line
into your `mantis.toml`.

## Live reload

`mantis` watches your `mantis.toml` while running. Saving the file re-reads it and
hot-reloads most settings (theme, keybindings, tree/content display options)
immediately — the status bar shows `mantis.toml reloaded`, or the specific problem
if the file failed to parse or contains unknown keys. (A leftover `[plugins]` table
from older versions is ignored, because the plugin system was removed and its
jobs are built in. One exception: `[plugins.iconize] enabled = true`, which used to
switch icons on by itself, now sets `tree.icons = true`.)

### Config notices

On startup and on every reload, mantis checks your `mantis.toml` for two things
that are not errors but are worth knowing:

- **Deprecated settings** — keys and tables from older versions that are no longer
  used (for example `[plugins.*]`, or flat keys that moved into a table). Each
  notice says what replaced the setting. Settings that are still migrated
  automatically keep working.
- **Duplicate key bindings** — one key bound to two actions in the same pane (letters
  ignore case, so `G` and `g` are one key). Only one of the two runs. Clashes that
  already exist in the default keymap are not reported.

While mantis runs, the status bar shows a short message and a `[config: N notices]`
badge. The full text, with the config file path, is printed once you quit.

## Options

Options are grouped into tables by area. A few general keys sit at the top
level (they must appear before the first `[table]` header); everything else
lives under `[tree]`, `[content]`, `[search]`, `[git]`, or `[ui]`.

> **Migrated from flat keys?** Older configs used flat top-level keys
> (`show_hidden`, `tree_width`, `git_status`, …). Those still load — they are
> folded into the grouped tables automatically — but the grouped form below is
> canonical. `mantis.default.toml` is refreshed to the grouped layout on upgrade.

```toml
# top-level (must precede any [table])
recent_files_count = 10      # number of recently opened files to remember
palette_pin_recent = true    # pin the last-used command atop the Ctrl+P palette
palette_frequent_count = 3   # most-used commands pinned below it; 0 disables

[general]
editor = "code --wait"       # external editor command; overrides $VISUAL / $EDITOR
                             #   When unset, falls back to $VISUAL, then $EDITOR,
                             #   then probes for nano before falling back to vim

[tree]
show_hidden = false          # show dotfiles / hidden entries
width = 20                   # tree panel width as a percentage (5-95) of terminal width
independent_scroll = false   # PageUp/Down scroll the viewport, not the selection
indent_guides = true         # draw indentation guide lines (│)
icons = false                # Nerd Font file-type icons

[content]
word_wrap = false            # wrap long lines in the content pane
line_numbers = true          # show the line-number gutter
scrollbar = true             # show a scrollbar
scroll_percentage = true     # show scroll-position percentage
watch = false                # auto-reload the open file when it changes on disk
follow_tail_auto = false     # auto-enable follow mode for log files
mask_secrets = true          # mask credential-shaped values by default
log_colorizing = true        # enable log level and timestamp colorizing
image_preview = true          # render images inline on Kitty-graphics terminals (Ghostty, Kitty, WezTerm)
show_file_info = true        # encoding + line-ending info in the status bar
prettify_size_limit = 10485760  # max bytes for JSON/YAML pretty-printing and CSV/TSV tables;
                                 #   larger files show as raw text (10 MiB default)

[search]
in_file_search = true        # enable in-file incremental search via `/`
context_lines = 0            # trailing context lines shown after each match
keep_query = false           # restore the last query when reopening search

[git]
status = true                # show git status colours/markers in the tree
show_untracked = true        # include untracked (??) files
show_ignored = false         # include ignored (!!) files
show_deleted = false         # ghost nodes outside git mode
ignore_gitignore = false     # respect .gitignore when listing files

[git.diff]
mode = "all"                 # default diff source: "all" (vs HEAD) | "staged" | "unstaged"
side_by_side = false         # start the diff view in side-by-side layout

[ui]
menu_bar = false             # keep the action menu row visible; F10 opens it either way

[tabs]
restore_on_launch = true     # reopen last session's tabs when launched with no path
```

## Keybindings

Every keybinding is remappable. Each action takes a **list** of key specs, so an
action can have several shortcuts. A spec is a single character (`"q"`, `"?"`,
`"0"`) or a named key (`Up`, `Down`, `Left`, `Right`, `Enter`, `Tab`, `Esc`,
`Backspace`, `PageUp`, `PageDown`, `Home`, `End`, `Space`, `F1`-`F12`),
optionally prefixed with modifiers: `"ctrl+c"`, `"alt+."`, `"cmd+p"` (`cmd` /
`super` / `command` are all accepted, and map to the platform's Cmd/Super key).

> **Panel scoping.** A spec can also carry a `tree:` or `content:` prefix
> (e.g. `"tree:q"`) to restrict it to that panel; unprefixed specs fire
> regardless of focus. Most default letters are scoped to one panel, so the
> same letter can mean one thing in the tree and another in the content pane
> (`c` is file history in the tree and copy-file in the content pane). Within
> a panel each letter means exactly one action.

> **Keyboard layouts.** Keybinding specs are written with Latin characters
> (e.g. `"ctrl+p"`). On terminals that support the [kitty keyboard
> protocol](https://sw.kovidgoyal.net/kitty/keyboard-protocol/) (kitty, WezTerm,
> foot, ghostty, and others), `mantis` automatically uses the physical key position
> instead of the layout-translated character, so `ctrl+p` works correctly even on
> non-Latin layouts (Russian, Hebrew, etc.). Terminals without kitty protocol
> fall back to the logical character — bindings may not trigger as expected on
> non-Latin layouts in those terminals.

> **No Ctrl+Shift combinations.** Ctrl+Shift shortcuts are unsupported: kitty
> reserves `ctrl+shift` as its own shortcut prefix (`kitty_mod`), Windows
> Terminal binds `Ctrl+Shift+P`/`Ctrl+Shift+F` for its palette and search, and
> legacy terminals can't distinguish `ctrl+shift+<letter>` from
> `ctrl+<letter>` at all.

> **Letters are case-insensitive.** `"G"` and `"g"` are the same binding, as
> are `"ctrl+P"`, `"ctrl+shift+p"` and `"ctrl+p"`; a letter fires the same
> action with Shift held or CapsLock on. No default gives a letter two
> meanings by case.

> **Ctrl on every platform.** The defaults are identical on Linux, Windows
> and macOS and use `ctrl+` throughout; Terminal.app and iTerm2 keep most
> `cmd+` shortcuts for themselves (Cmd+T opens a tab, Cmd+W closes the
> window). Kitty, WezTerm and Ghostty forward `cmd+`, so you can add
> `"cmd+p"` and similar to your own config.

Defaults are editor-style (VS Code / Sublime conventions) with vim motions.
The complete, always-current list is the `[keys]` table of the shipped
[`mantis.toml`](https://github.com/ansromanov/mantis/blob/main/mantis.toml),
which a test keeps in sync with the code. The letters:

| Letter | Everywhere | Tree panel | Content panel |
| ------ | ---------- | ---------- | ------------- |
| `a` | | repository commit log | |
| `b` | | bookmarks picker | blame the active line |
| `c` | | file history (commits) | copy the whole file |
| `d` | | flat / nested tree (git mode) | |
| `e` | | open in `$EDITOR` | |
| `f` | | content search | log follow mode |
| `g` | top | | |
| `h` `j` `k` `l` | vim motions | | |
| `i` | | | JSON pretty-print (indent) |
| `m` | | bookmark (mark) the open file | raw / rendered markdown |
| `n` / `p` | next / previous diff hunk | | |
| `o` | open externally (blame commit in the blame pane) | | |
| `q` | quit | | |
| `r` | | reload | |
| `s` / `v` | staged cycle / side-by-side diff | | |
| `t` | | theme picker | CSV table view |
| `u` | | copy relative path | |
| `w` | | watch the open file | |
| `y` | | copy path | copy line or selection |
| `z` | | | word wrap |

Non-letter keys: `?` help, `/` search, `.` hidden files, `0` reset column,
`-`/`=` collapse/expand all, `[`/`]` tree width (tree) or jump back/forward
(content), `#` line numbers, `@` symbol
outline, `!` diagnostics, `&` filter lines, `Space` fold. Modifier keys:
`Ctrl+P` palette, `Ctrl+T` find file, `Ctrl+F` content search, `Ctrl+R`
reload, `Ctrl+O` recent files, `Ctrl+G` go to line, `Ctrl+E` editor, `Ctrl+B`
full-file blame, `Ctrl+D` git mode, `Ctrl+U` file at revision, `Ctrl+N`/`Ctrl+W`
new/close tab, `Ctrl+PageUp`/`Ctrl+PageDown` previous/next tab, `Ctrl+1`-`Ctrl+0`
select tab, `Ctrl+[`/`Ctrl+]` move tab, `Ctrl+Tab` tab picker, `Ctrl+Backspace`
reopen tab, `Ctrl+Home`/`Ctrl+End` top/bottom.

## Command palette ranking

When you open the command palette with `ctrl+p` without typing a query, commands
are ranked by *frecency* — a blend of how often and how recently each command
has been used — rather than shown in a fixed order. Each use adds 1 to a
command's score, and scores decay by 10% per day since last use, so a command
used heavily last month gradually yields to one used a few times this week.
The most recently used command is pinned at the top; the highest-scoring
commands follow it. Type any character to switch to the usual fuzzy search,
which ignores this ordering.

Two options control the ranking:

```toml
# palette_pin_recent = true   # pin the last-used command at the top (default: true)
# palette_frequent_count = 3  # how many most-used commands to pin below it; 0 disables (default: 3)
```

Pinned entries are marked with a `★` prefix in the palette. Usage data is
persisted across sessions in the state directory alongside session history.

## Status bar

Segments in the status bar can be placed on the left or right side. Left
segments render at column 0; right segments are right-anchored as a block with
spaces between. When the terminal is too narrow, low-priority segments are
dropped from both sides.

**Default mode** (both `left` and `right` unset): all segments are visible.
The historical default places `["lnum", "type", "git", "version"]` on the right,
everything else on the left.

**Explicit allowlist mode** (either `left` or `right` set): only the listed
segment ids render, on their configured side, in the order you specify.
Unlisted segments are hidden. Set both to empty lists for an empty bar.

```toml
[statusbar]
# left = ["badges", "scroll", "lnum", "type", "fileinfo", "git", "errors", "folds", "message"]
# right = ["lnum", "type", "git", "version"]
separator = " "  # drawn before every segment (default: " ")
height = 1       # 1 = single row, 2 = spread the two groups over two rows
```

Valid ids: `badges` `worktrees` `scroll` `lnum` `type` `jsonpath` `scope` `fileinfo` `git` `errors`
`folds` `k8s` `message` `version` `update`. There is no
keybinding-hint segment — the `?`/`F1` help overlay and the command palette are
the discovery surfaces for bindings.

### Separator

`separator` is the string drawn before every segment. The default `" "` matches
the historical single-space layout. A wider separator (e.g. `" | "`) consumes
width from the same elision budget as the segments themselves, so on a narrow
terminal more or different segments may be dropped to make room.

### Colors

Per-segment foreground overrides assign any [theme color role](themes.md) to a
segment id; the override replaces only the foreground, keeping the bar
background and the segment's modifiers:

```toml
[statusbar.colors]
git = "accent"      # git segment in the accent color
version = "dim"
errors = "diff_del"
```

Unknown segment ids or theme roles are reported by config validation on reload.

### Two rows (`height = 2`)

With `height = 2` the left-aligned group renders on the top row and the
right-aligned group on the bottom row, right-anchored. Instead of dropping low
priority segments from one crowded line, a narrow terminal spreads them across
the second row. Elision still applies per row, so each row independently drops
its lowest-priority segments when they don't fit. Overlay hints (search, theme
picker, …) render on a single line regardless of this setting. The value is
clamped to 1 or 2.

## Theme

Themes live under a `[theme]` table and have their own page: see
[Themes](themes.md) for the presets, the live picker (`t`), and every role you
can override.
