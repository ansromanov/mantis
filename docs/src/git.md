# Git Features

`mantis` has comprehensive git support built in. Inside any git repository you get
status colors, blame, file history, and a dedicated diff-review mode out of the
box.

All git data — repo info for the status bar, per-path status for tree coloring,
blame annotations, and file diffs — is provided natively via the `git` CLI.

> ℹ️ All git features need `git` on your `PATH` and the file to be tracked in a
> repository.

## Git status colors & badges

Whenever `mantis` can read `git status`, tree entries are tinted by their state — new,
modified, deleted, or ignored — so you can see at a glance what's changed without
doing anything. In addition to colors, tree items show explicit badges:
- `?` untracked file
- `A` staged new file
- `S` staged changes
- `M` unstaged changes
- `SM` file with both staged and unstaged modifications
- `D` deleted file
- `R` renamed file

Control this with `git_status` in your config (see [Configuration](configuration.md)).

The status bar also shows how far the current branch is from its upstream when a
tracking branch exists, using the familiar `↑3 ↓1` summary.

## Git blame

Press `Ctrl+b` with a file open to toggle **full-file blame**. The tree panel
is replaced by a dedicated blame pane listing every line's short commit hash,
author, relative date, and subject. Navigate it with the usual tree
keys (`↑`/`↓`, `PageUp`/`PageDown`, `g`/`End`) — they move the cursor through
the file instead of the tree selection while the pane is open. Press `Ctrl+b`
again (or `Esc`) to close it and return to the tree.

Press `b` with the content panel focused to toggle a **single-line blame
bar** at the bottom of the tree panel, showing the commit hash, author, date,
and subject for the current cursor line.

Blame is disabled while you're viewing a diff (it only annotates real file
content).

### Visual-line blame

For inspecting a specific range rather than the whole file, press `V` with a file
open to enter **visual-line mode**. The first visible line is selected; extend the
selection a line at a time with `j`/`k` (or `↑`/`↓`), jump to the top/bottom of
the file with `g`/`G`, and page with `PageUp`/`PageDown`. The selected lines are
highlighted with a distinct background.

Press `b` while in visual-line mode to open a **blame panel** scoped to the
selection: each line in the range is listed with its short commit hash, author,
relative date, and content. Press `b` again to dismiss the panel, and `Esc` to
leave visual-line mode entirely. Like the inline gutter, this is unavailable
while viewing a diff.

## Git file history

With a file open, press `c` in the tree panel to open an fzf-style list of the
commits that touched it, each with its short hash, date, author and subject.
The history follows the file across renames (`git log --follow`). Type to
fuzzy-filter (by hash, date, author or subject), navigate with `↑`/`↓`, and
press `Enter` (or double-click) to load the patch that commit made to the file
into the content panel — additions in green, deletions in red. Commits from
before a rename show the file under its old name, and the rename commit itself
shows as a rename rather than a new file.

`Ctrl+U` toggles between that patch and the whole file as it was at the
commit. Press `c` again while a revision is on screen and the list opens with
that commit selected, so the neighbouring revisions are one key away. A file
with no commits (untracked) says so in the status bar.

## Repository commit log

Press `a` while the tree is focused, or use the command palette (`Ctrl+P`) to
run **Browse repository commits**, to search the repository-wide commit log.
The picker shows each commit's short hash, date, author, and subject. Type to
filter by hash, author, or subject; select a commit and press `Enter` to review
all changes since it in compare mode. Press `Esc` to close the picker.

## Git mode

Press `Ctrl+D` to switch the tree to show **only files with uncommitted changes**
(modified, new, deleted, or renamed). Selecting a file shows its diff in the
content panel instead of the file contents.

While git mode is active:
- The tree header displays `[Git mode · Ctrl+D to exit]`.
- The status bar displays a `[git mode · Ctrl+D]` badge.
- Clicking the tree top border/header or the status bar badge toggles git mode off.
- Right-clicking the status bar git indicator offers quick access to "Toggle git mode".

Press `d` (while the tree is focused) inside git mode to toggle between the
tree view (directories intact) and a flat, depth-0 list of every changed file
with relative paths. Press `d` again to return to the tree view (a no-op
outside git mode).

When the working tree is clean (no uncommitted changes), the tree panel shows a
"Working tree clean" placeholder instead of an empty list, so you can tell at a
glance that there is simply nothing to review. If the current directory is not a
git repository, the placeholder says "Not a git repository" instead. Press
`Ctrl+D` to exit git mode in either case.

All directories containing changes are auto-expanded when entering git mode.
Diffs refresh on the 30-second auto-reload tick and on manual `r`.

## Diff viewing & interactive controls

When viewing any diff (in git mode, compare mode, or file history):
- An informative **diff header bar** is shown at the top of the content pane:
  - **Mode indicator**: `Diff: all`, `Diff: staged`, or `Diff: unstaged` —
    or `Commit <hash>` for a commit's patch (file history, commit mode), where
    the staged/unstaged mode does not apply.
  - **Hunk statistics**: Displays total hunk count in the file (e.g. `3 hunks`).
  - **Layout indicator**: `[unified]` or `[side-by-side]`.
- **Keyboard shortcuts**:
  - `s`: Cycle diff mode (`all` -> `staged` -> `unstaged` -> `all`) of a
    working-tree diff. mantis never stages anything; this only picks which
    side of the index is shown.
  - `v`: Toggle between side-by-side and unified diff layout.
  - `n` / `p`: Jump to the next / previous diff hunk (`@@ ... @@`). In git
    mode they cross file boundaries: past the last hunk (or once the view
    cannot scroll further) `n` opens the next changed file in the tree at its
    first hunk, and `p` before the first hunk opens the previous file at its
    last, so one key walks the whole review.
- **Mouse interactivity**:
  - Click the diff mode badge on the diff header or status bar to cycle diff modes.
  - Click the layout toggle on the diff header or status bar to switch side-by-side view.
  - Click any hunk header row to jump or right-click to access hunk actions.

`git_status` controls whether tree entries are coloured by git status at startup:

```toml
git_status = true        # colour tree entries by git status (default: true)
git_show_deleted = false # show ghost nodes outside git mode (default: false)
```

Git mode always includes deleted tracked files so the change list remains
complete, regardless of this setting; selecting one shows its removal diff.

## Compare mode

Click the branch name in the status bar to open the revision picker on its
**Branches** tab. Choose a branch to compare it with the working tree. This is
read-only: mantis browses another branch without checking it out or changing
the working tree. To inspect a file at that revision, use **Toggle file at
revision** while viewing its diff.

You can also open the command palette and run **Compare against a revision**
to compare against a commit, tag, or branch. The picker has three tabs —
**Commits** (default), **Tags**, and **Branches** — switchable with the
Left/Right arrow keys. Each tab
shows only items of that category, plus HEAD shortcuts (`HEAD`, `HEAD~1`,
`HEAD~2`) that appear in all tabs. Start typing to fuzzy-filter the list,
or enter any revision (a commit hash, tag, branch name, or something
like `HEAD~3`) freely — press `Enter` to select the highlighted item, or
when no items match, the typed text is used as a raw revspec. `mantis`
switches into git mode: the tree shows only files changed between that
revision and your working tree (untracked files included, shown as added),
and opening a file shows `git diff <rev> -- <file>` instead of the usual
working-tree diff. The status bar shows a `[compare: <rev>]` badge while
active.

The [agents view](usage.md#worktree-switcher-and-agents-view) uses compare
mode to review a worktree's branch: it compares the worktree with its
merge-base against the default branch, so one review covers the branch's
commits and its uncommitted edits.

Press `Ctrl+D` to leave compare mode and return to full browsing.

## Using mantis as `git`'s pager

`mantis` can read a diff from stdin (see [Pager mode](usage.md#pager-mode)),
so it works as a drop-in side-by-side pager for `git diff`, `git show`, and
`git log -p`:

```sh
git diff | mantis                      # one-off
GIT_PAGER=mantis git log -p            # one-off, any pager-using command
git config --global core.pager mantis  # every git command, permanently
```
