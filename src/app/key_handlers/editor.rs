//! Command-palette dispatch for `App`.
//!
//! `dispatch_command` maps a selected command-palette entry's `action_id` to the
//! shared `dispatch_action_id` path, which also serves the menu bar. The palette
//! and menu therefore share one set of canonical ids from
//! `crate::actions::ACTIONS`, avoiding `open_x`/`x_picker` aliasing between this
//! match and `Keymap::bindings_for_action`.
//!
//! The pieces that used to live here are in sibling modules: the palette routes
//! (file, content, go-to-line, symbol, diagnostic) and theme application are in
//! `palette`, and launching external programs (`$EDITOR`, the browser, the OS
//! opener, the file manager) is in `external`.

use super::super::App;

impl App {
    /// Executes the selected command from the palette and closes it. Returns
    /// whether `action_id` matched a known dispatch arm - not whether that
    /// arm's own state-dependent guard (e.g. `is_diff`) actually fired an
    /// effect. `actions_test.rs::every_palette_action_id_is_dispatch_handled`
    /// calls this directly so a removed match arm fails that test instead of
    /// leaving a hand-maintained id list stale.
    pub(crate) fn dispatch_command(&mut self) -> bool {
        let action_id = self
            .overlays
            .command_palette
            .as_ref()
            .and_then(|p| p.selected_command().map(|c| c.action_id.clone()));
        match action_id {
            Some(id) => self.dispatch_action_id(&id),
            None => {
                self.overlays.command_palette = None;
                false
            }
        }
    }

    /// Dispatches a canonical registry action from a non-palette surface.
    /// Applicability, usage recording, and telemetry stay shared with the
    /// command palette so menu items have identical behavior.
    pub(crate) fn dispatch_action_id(&mut self, id: &str) -> bool {
        if let Err(reason) = self.check_applicability(id) {
            let name = crate::actions::ACTIONS
                .iter()
                .find(|action| action.id == id)
                .and_then(|action| action.palette)
                .unwrap_or(id);
            self.set_status(format!("{}: {}", name, reason));
            self.overlays.command_palette = None;
            return true;
        }
        // Usage stats and telemetry record canonical action ids only;
        // other ids are not in ACTIONS.
        if let Some(spec) = crate::actions::ACTIONS
            .iter()
            .find(|action| action.id == id)
        {
            self.command_usage.record(spec.id);
            self.command_usage.save();
        }
        self.overlays.command_palette = None;
        self.run_action(id)
    }
}
