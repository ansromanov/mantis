//! Multiple project tabs, each an independent [`App`], plus the top-level
//! event routing needed to add/close/switch between them, including opening a
//! selected worktree root as a tab without replacing the current project.
//!
//! `mantis` is single-root at its core: `App` owns exactly one project's tree
//! and content pane. Rather than exploding `App`'s already-large field set
//! into a nested per-tab structure, `Tabs` treats **one `App` = one tab** and
//! is a thin wrapper around `Vec<App>` — every tab is built, driven, and torn
//! down exactly the way a single-root `mantis` launch already works. `Tabs`
//! tracks the first visible tab so the active tab remains in view and routes
//! mouse input for the workspace list's row clicks and scroll affordances. `App`
//! itself is untouched aside from one field, `tab_action_request`, that the
//! tab keybindings, worktree picker, and command-palette entries set (since a
//! single-root `App` has no way to act on another tab) and that
//! [`Tabs::dispatch_event`] here checks and clears after every event.

use std::collections::VecDeque;
use std::path::PathBuf;

use crossterm::event::{Event, KeyCode, KeyEvent, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;

use crate::app::{App, TabAction};

/// Layout settings shared by the multi-project workspace shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct WorkspaceShell {
    pub menu_bar: bool,
    pub tree_width: u16,
}

/// The set of open tabs (project roots) in one `mantis` process.
pub struct Tabs {
    pub apps: Vec<App>,
    pub active: usize,
    /// Stable chrome settings captured when the workspace is created.
    pub(crate) shell: WorkspaceShell,
    /// Index of the first visible row in the workspace list (vertical scroll offset).
    pub first_visible: usize,
    /// Path being typed for "open project as new tab"; `Some` while that
    /// inline prompt is open.
    pub new_tab_prompt: Option<String>,
    /// The workspace list's on-screen `Rect` (borders included) as of the last
    /// frame, recorded by `ui::draw_workspace` for mouse hit-testing — the same
    /// record-geometry-at-draw-time pattern `App` uses for `tree_area` etc.
    pub strip_area: Rect,
    /// Recently closed roots, newest last, for the reopen-tab action.
    pub closed_tabs: VecDeque<PathBuf>,
    /// Workspace-level fuzzy picker for switching among open tabs.
    pub tab_picker: Option<crate::search::TabPicker>,
    /// The popup rectangle from the last workspace-picker render.
    pub tab_picker_area: Rect,
    /// Tab pressed in the workspace list, used to finish a drag reorder on release.
    pub drag_tab: Option<usize>,
}

impl Tabs {
    /// Wraps an already-built set of `App`s (one per tab). `active` is
    /// clamped to a valid index and scrolled into view.
    pub fn new(apps: Vec<App>, active: usize) -> Self {
        let active = active.min(apps.len().saturating_sub(1));
        let shell = apps.first().map_or(
            WorkspaceShell {
                menu_bar: false,
                tree_width: 20,
            },
            |app| WorkspaceShell {
                menu_bar: app.config.ui.menu_bar,
                tree_width: app.config.tree.width,
            },
        );
        let mut tabs = Tabs {
            apps,
            active,
            shell,
            first_visible: 0,
            new_tab_prompt: None,
            strip_area: Rect::default(),
            closed_tabs: VecDeque::new(),
            tab_picker: None,
            tab_picker_area: Rect::default(),
            drag_tab: None,
        };
        tabs.ensure_active_visible();
        tabs.ensure_active_loaded();
        tabs
    }

    /// Loads the active tab if it was built deferred (`App::new_deferred`).
    /// Called by the event loop before each tick, so a tab loads the first
    /// time it is shown, whichever way it was selected.
    pub fn ensure_active_loaded(&mut self) {
        if let Some(app) = self.apps.get_mut(self.active) {
            app.ensure_loaded();
        }
    }

    /// Runs `App::background_tick` on every tab but the active one.
    pub fn tick_background(&mut self) {
        let active = self.active;
        for (i, app) in self.apps.iter_mut().enumerate() {
            if i != active {
                app.background_tick();
            }
        }
    }

    pub fn active_app(&self) -> &App {
        &self.apps[self.active]
    }

    pub fn active_app_mut(&mut self) -> &mut App {
        &mut self.apps[self.active]
    }

    /// Ensures that the active tab is visible, using the last drawn list height.
    pub fn ensure_active_visible(&mut self) {
        let rows = if self.strip_area.height > 0 {
            crate::ui::tabstrip::visible_rows(self.new_tab_prompt.is_some(), self.strip_area)
        } else {
            crate::ui::tabstrip::DEFAULT_VISIBLE_ROWS
        };
        self.ensure_active_visible_for_rows(rows);
    }

    /// Ensures that the active tab is visible for a list with `rows` content rows.
    pub fn ensure_active_visible_for_rows(&mut self, rows: u16) {
        if self.apps.is_empty() {
            self.active = 0;
            self.first_visible = 0;
            return;
        }
        self.active = self.active.min(self.apps.len() - 1);
        self.first_visible = crate::ui::tabstrip::scroll_offset(
            self.first_visible,
            self.active,
            self.apps.len(),
            rows,
        );
    }

    /// Scrolls the workspace list up one row, if possible.
    pub fn scroll_list_up(&mut self) {
        self.first_visible = self.first_visible.saturating_sub(1);
    }

    /// Scrolls the workspace list down one row, stopping once the last row is shown.
    pub fn scroll_list_down(&mut self) {
        let rows = usize::from(
            crate::ui::tabstrip::visible_rows(self.new_tab_prompt.is_some(), self.strip_area)
                .max(1),
        );
        if self.first_visible + rows < self.apps.len() {
            self.first_visible += 1;
        }
    }

    /// Selects a tab, clamping the requested index to the last open tab.
    pub fn set_active(&mut self, index: usize) {
        if !self.apps.is_empty() {
            self.active = index.min(self.apps.len() - 1);
            self.ensure_active_visible();
        }
    }

    /// Opens `root` as the active tab, reusing an already-open tab for the
    /// same canonical root. New tabs load their own config and root-keyed
    /// session, exactly as a top-level launch would.
    pub fn open_tab(&mut self, root: PathBuf) -> anyhow::Result<()> {
        let root = root.canonicalize()?;
        if let Some(index) = self
            .apps
            .iter()
            .position(|app| app.root.canonicalize().unwrap_or_else(|_| app.root.clone()) == root)
        {
            self.active = index;
            return Ok(());
        }
        let (cfg, cfg_path, cfg_error) = crate::config::load(&root);
        let mut app = App::new(root, cfg, cfg_path, cfg_error)?;
        app.watch_root();
        app.install_config_watcher();
        self.apps.push(app);
        self.active = self.apps.len() - 1;
        self.ensure_active_visible();
        Ok(())
    }

    /// Closes the active tab, persisting its session first. No-op when it's
    /// the only tab open — there is always at least one.
    pub fn close_active_tab(&mut self) {
        if self.apps.len() <= 1 {
            return;
        }
        let mut app = self.apps.remove(self.active);
        let root = app.root.clone();
        app.save_session();
        self.closed_tabs.push_back(root);
        while self.closed_tabs.len() > 10 {
            self.closed_tabs.pop_front();
        }
        if self.active >= self.apps.len() {
            self.active = self.apps.len() - 1;
        }
        self.first_visible = self.first_visible.min(self.apps.len() - 1);
        self.ensure_active_visible();
    }

    fn close_tab_at(&mut self, index: usize) {
        if self.apps.len() <= 1 || index >= self.apps.len() {
            return;
        }
        let mut app = self.apps.remove(index);
        app.save_session();
        if self.active > index {
            self.active -= 1;
        }
        self.active = self.active.min(self.apps.len().saturating_sub(1));
    }

    fn close_tabs_to_right(&mut self, index: usize) {
        while self.apps.len() > index.saturating_add(1) {
            self.close_tab_at(self.apps.len() - 1);
        }
        self.active = index.min(self.apps.len().saturating_sub(1));
    }

    fn close_other_tabs(&mut self, index: usize) {
        if index >= self.apps.len() {
            return;
        }
        let mut kept = None;
        for (i, mut app) in self.apps.drain(..).enumerate() {
            if i == index {
                kept = Some(app);
            } else {
                app.save_session();
            }
        }
        if let Some(app) = kept {
            self.apps.push(app);
            self.active = 0;
        }
    }

    /// Switches to the next tab, wrapping around. No-op with one tab.
    pub fn next_tab(&mut self) {
        if self.apps.len() > 1 {
            self.active = (self.active + 1) % self.apps.len();
            self.ensure_active_visible();
        }
    }

    /// Switches to the previous tab, wrapping around. No-op with one tab.
    pub fn prev_tab(&mut self) {
        if self.apps.len() > 1 {
            self.active = (self.active + self.apps.len() - 1) % self.apps.len();
            self.ensure_active_visible();
        }
    }

    /// Selects a tab, clamping the requested index to the last open tab.
    pub fn select_tab(&mut self, index: usize) {
        if !self.apps.is_empty() {
            self.set_active(index);
        }
    }

    /// Moves a tab to a destination index and keeps it active.
    pub fn move_tab(&mut self, from: usize, to: usize) {
        if from >= self.apps.len() || to >= self.apps.len() || from == to {
            return;
        }
        let app = self.apps.remove(from);
        self.apps.insert(to, app);
        self.active = to;
        self.ensure_active_visible();
        self.persist_manifest();
    }

    /// Moves the active tab one position, stopping at the strip's ends.
    pub fn move_active_tab(&mut self, delta: isize) {
        if self.apps.is_empty() {
            return;
        }
        let to = self
            .active
            .saturating_add_signed(delta)
            .min(self.apps.len() - 1);
        self.move_tab(self.active, to);
    }

    /// Reopens the most recently closed root, restoring its saved app session.
    pub fn reopen_closed_tab(&mut self) {
        let Some(root) = self.closed_tabs.pop_back() else {
            return;
        };
        if let Err(err) = self.open_tab(root.clone()) {
            self.active_app_mut().set_status(format!(
                "couldn't reopen '{}' as a tab: {err}",
                root.display()
            ));
        }
    }

    /// Saves every tab's own session, then persists the workspace manifest
    /// (open roots + active index) so a future no-args launch can restore it.
    pub fn save_all_and_persist_workspace(&mut self) {
        for app in &mut self.apps {
            app.save_session();
        }
        self.persist_manifest();
    }

    fn persist_manifest(&self) {
        crate::session::save_workspace(&crate::session::WorkspaceState {
            roots: self.apps.iter().map(|a| a.root.clone()).collect(),
            active: self.active,
        });
    }

    /// Handles a key event while the "open project as new tab" prompt is
    /// open: Enter resolves the typed path and opens it, Esc cancels.
    /// A path that fails to resolve leaves the prompt open with an inline
    /// error message so the user can correct it.
    fn handle_new_tab_prompt_key(&mut self, key: KeyEvent) {
        let Some(query) = self.new_tab_prompt.as_mut() else {
            return;
        };
        match key.code {
            KeyCode::Esc => self.new_tab_prompt = None,
            KeyCode::Enter => {
                let typed = query.trim().to_string();
                match resolve_tab_path(&typed) {
                    Ok(root) => {
                        self.new_tab_prompt = None;
                        if let Err(err) = self.open_tab(root) {
                            self.active_app_mut()
                                .set_status(format!("couldn't open '{typed}' as a tab: {err}"));
                        }
                    }
                    Err(reason) => {
                        if let Some(q) = self.new_tab_prompt.as_mut() {
                            *q = format!("{typed} — {reason}");
                        }
                    }
                }
            }
            KeyCode::Backspace => {
                query.pop();
            }
            KeyCode::Char(c) => query.push(c),
            _ => {}
        }
    }

    /// Dispatches one terminal event: a mouse click on the tab strip is
    /// handled here first (switch/close tab); otherwise routes to the
    /// new-tab prompt when it's open, or to the active `App`, then checks
    /// whether that `App` requested a tab-lifecycle action (`new_tab`/
    /// `close_tab`/`next_tab`/`prev_tab`/`open_root`, set via keybinding, overlay,
    /// or the command palette) and acts on it.
    pub fn dispatch_event(&mut self, event: Event) {
        self.route_event(event);
        // An event may have switched tabs; the next one must reach a loaded tab.
        self.ensure_active_loaded();
    }

    fn route_event(&mut self, event: Event) {
        if self.tab_picker.is_some() {
            match event {
                Event::Key(key) => self.handle_tab_picker_key(key),
                Event::Mouse(mouse)
                    if matches!(
                        mouse.kind,
                        MouseEventKind::Down(crossterm::event::MouseButton::Left)
                    ) && !crate::app::rect_contains(
                        self.tab_picker_area,
                        mouse.column,
                        mouse.row,
                    ) =>
                {
                    self.tab_picker = None;
                }
                _ => {}
            }
            return;
        }
        if let Event::Mouse(m) = &event {
            if self.dispatch_strip_mouse(m) {
                return;
            }
        }
        match event {
            Event::Key(key) if self.new_tab_prompt.is_some() => {
                self.handle_new_tab_prompt_key(key);
                return;
            }
            Event::Key(key) if self.select_tab_key(key) => return,
            Event::Key(key) => self.active_app_mut().handle_key(key),
            Event::Mouse(m) => self.dispatch_mouse(m),
            _ => return,
        }
        self.apply_pending_tab_action();
    }

    fn select_tab_key(&mut self, key: KeyEvent) -> bool {
        if !crate::config::pressed(&self.active_app().keys().select_tab, &key) {
            return false;
        }
        let KeyCode::Char(digit) = key.code else {
            return false;
        };
        if !digit.is_ascii_digit() {
            return false;
        }
        let index = match digit {
            '0' => self.apps.len().saturating_sub(1),
            '1'..='9' => digit as usize - '0' as usize - 1,
            _ => return false,
        };
        self.apply_tab_action(TabAction::Select(index));
        true
    }

    fn handle_tab_picker_key(&mut self, key: KeyEvent) {
        use crate::list_picker::{handle_list_picker_key, OverlayKey};
        let Some(picker) = self.tab_picker.as_mut() else {
            return;
        };
        match handle_list_picker_key(picker, &key) {
            OverlayKey::Close => self.tab_picker = None,
            OverlayKey::Activate => {
                let selected = picker.selected_tab();
                self.tab_picker = None;
                if let Some(index) = selected {
                    self.select_tab(index);
                }
            }
            OverlayKey::Handled | OverlayKey::Pass => {}
        }
    }

    /// Handles a mouse event that landed on the workspace list. Returns `true` when the
    /// event was consumed there (so it must not also reach the active app).
    fn dispatch_strip_mouse(&mut self, m: &MouseEvent) -> bool {
        let strip_area = self.strip_area;
        if self.apps.len() <= 1 || strip_area.height == 0 {
            return false;
        }
        if m.row >= strip_area.y
            && m.row < strip_area.y.saturating_add(strip_area.height)
            && m.column >= strip_area.x
            && m.column < strip_area.x.saturating_add(strip_area.width)
        {
            match m.kind {
                MouseEventKind::ScrollUp => {
                    self.scroll_list_up();
                    return true;
                }
                MouseEventKind::ScrollDown => {
                    self.scroll_list_down();
                    return true;
                }
                _ => {}
            }
        }
        let Some(hit) = crate::ui::tabstrip::hit_test(self, strip_area, m.column, m.row) else {
            if matches!(
                m.kind,
                MouseEventKind::Up(crossterm::event::MouseButton::Left)
            ) {
                self.drag_tab = None;
            }
            return false;
        };
        match m.kind {
            MouseEventKind::Down(crossterm::event::MouseButton::Left) => match hit {
                crate::ui::tabstrip::TabHit::Switch(i) => {
                    self.set_active(i);
                    self.drag_tab = Some(i);
                }
                crate::ui::tabstrip::TabHit::Close(i) => {
                    self.drag_tab = None;
                    self.set_active(i);
                    self.close_active_tab();
                }
                crate::ui::tabstrip::TabHit::ScrollUp => self.scroll_list_up(),
                crate::ui::tabstrip::TabHit::ScrollDown => self.scroll_list_down(),
            },
            MouseEventKind::Up(crossterm::event::MouseButton::Left) => {
                if let Some(from) = self.drag_tab.take() {
                    let to = match hit {
                        crate::ui::tabstrip::TabHit::Switch(i)
                        | crate::ui::tabstrip::TabHit::Close(i) => Some(i),
                        crate::ui::tabstrip::TabHit::ScrollUp
                        | crate::ui::tabstrip::TabHit::ScrollDown => None,
                    };
                    if let Some(to) = to {
                        self.move_tab(from, to);
                    }
                }
            }
            crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Right) => {
                let Some(i) = (match hit {
                    crate::ui::tabstrip::TabHit::Switch(i)
                    | crate::ui::tabstrip::TabHit::Close(i) => Some(i),
                    crate::ui::tabstrip::TabHit::ScrollUp
                    | crate::ui::tabstrip::TabHit::ScrollDown => None,
                }) else {
                    return true;
                };
                self.active = i;
                if let Some(app) = self.apps.get_mut(i) {
                    app.open_tab_context_menu(app.root.clone(), i, (m.column, m.row));
                }
            }
            _ => {}
        }
        true
    }

    fn dispatch_mouse(&mut self, m: MouseEvent) {
        self.active_app_mut().handle_mouse(m);
    }

    fn apply_pending_tab_action(&mut self) {
        let Some(action) = self.active_app_mut().tab_action_request.take() else {
            return;
        };
        self.apply_tab_action(action);
    }

    fn apply_tab_action(&mut self, action: TabAction) {
        match action {
            TabAction::New => self.new_tab_prompt = Some(String::new()),
            TabAction::Open(path) => {
                if let Err(error) = self.open_tab(path) {
                    self.active_app_mut()
                        .set_status(format!("cannot open tab: {error}"));
                }
            }
            TabAction::CloseOthers(index) => self.close_other_tabs(index),
            TabAction::CloseToRight(index) => self.close_tabs_to_right(index),
            TabAction::Close => self.close_active_tab(),
            TabAction::Next => self.next_tab(),
            TabAction::Prev => self.prev_tab(),
            TabAction::Select(index) => self.select_tab(index),
            TabAction::MovePrev => self.move_active_tab(-1),
            TabAction::MoveNext => self.move_active_tab(1),
            TabAction::Picker => {
                self.tab_picker = Some(crate::search::TabPicker::new(&self.apps));
            }
            TabAction::Reopen => self.reopen_closed_tab(),
            TabAction::OpenRoot(root) => {
                if let Err(err) = self.open_tab(root.clone()) {
                    self.active_app_mut().set_status(format!(
                        "couldn't open '{}' as a tab: {err}",
                        root.display()
                    ));
                }
            }
            TabAction::ReviewRoot { root, rev } => match self.open_tab(root.clone()) {
                Ok(()) => {
                    let app = self.active_app_mut();
                    app.enter_compare_mode(rev.clone());
                    if app.git.compare_base.as_deref() == Some(rev.as_str()) {
                        app.set_status(format!(
                            "reviewing committed + uncommitted changes since merge-base {rev}"
                        ));
                    }
                }
                Err(err) => self.active_app_mut().set_status(format!(
                    "couldn't open '{}' as a tab: {err}",
                    root.display()
                )),
            },
        }
    }
}

/// Resolves a typed "new tab" path: expands a leading `~` (alone or as
/// `~/…`) to the home directory, resolves relative to the current directory,
/// and requires the result to be an existing directory (matching what a CLI
/// path argument accepts).
fn resolve_tab_path(typed: &str) -> Result<PathBuf, &'static str> {
    if typed.is_empty() {
        return Err("enter a directory path");
    }
    let home_relative = if typed == "~" {
        Some("")
    } else {
        typed.strip_prefix("~/")
    };
    let expanded = match (home_relative, crate::user_dirs::home_dir()) {
        (Some(rest), Some(home)) => home.join(rest),
        _ => PathBuf::from(typed),
    };
    let canonical = expanded.canonicalize().map_err(|_| "no such path")?;
    if !canonical.is_dir() {
        return Err("not a directory");
    }
    Ok(canonical)
}

#[cfg(test)]
#[path = "workspace_test.rs"]
mod tests;
