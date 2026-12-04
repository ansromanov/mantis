//! The project a linked worktree belongs to.
//!
//! A linked worktree's `.git` is a file pointing into the main repository
//! (`gitdir: /work/mantis/.git/worktrees/feat`). The project is the main
//! repository's directory name (`mantis`), shown in front of the worktree's
//! own name so `feat` reads as `mantis/feat`. Reading one small file per root,
//! memoised, keeps this off the git CLI and out of the draw loop's cost.
//!
//! The memo lives for the process: a worktree moved or repaired while mantis
//! runs keeps its old label until restart. Layouts other than `<project>/.git`
//! and `<project>.git` (e.g. `git init --separate-git-dir`) are labelled by the
//! common dir's name, since the main worktree's path is not recorded there.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// The project name for `root` when it is a linked worktree; `None` for a
/// main worktree, a non-repository, or an unreadable `.git` file.
pub fn worktree_project(root: &Path) -> Option<String> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, Option<String>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(hit) = cache.lock().ok().and_then(|c| c.get(root).cloned()) {
        return hit;
    }
    let project = std::fs::read_to_string(root.join(".git"))
        .ok()
        .filter(|text| is_worktree_admin_dir(root, text))
        .and_then(|text| project_from_gitdir_file(&text));
    if let Ok(mut c) = cache.lock() {
        c.insert(root.to_path_buf(), project.clone());
    }
    project
}

/// `root`'s directory name, prefixed with its project when it is a linked
/// worktree (`mantis/feat`).
pub fn worktree_label(root: &Path) -> String {
    let name = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| root.display().to_string());
    match worktree_project(root) {
        Some(project) if project != name => format!("{project}/{name}"),
        _ => name,
    }
}

/// Whether the `.git` pointer names a linked worktree's admin dir, which holds
/// a `commondir` file; a submodule's `modules/<path>` dir does not, even under
/// a directory that happens to be called `worktrees`.
fn is_worktree_admin_dir(root: &Path, text: &str) -> bool {
    let Some(gitdir) = text.lines().next().and_then(|l| l.strip_prefix("gitdir:")) else {
        return false;
    };
    root.join(gitdir.trim()).join("commondir").is_file()
}

/// Parses a linked worktree's `.git` file. The pointer names
/// `<common dir>/worktrees/<name>`; the project is the directory holding the
/// common dir (`/work/mantis/.git` gives `mantis`), or the common dir itself
/// without `.git` for a bare repository (`/work/mantis.git` gives `mantis`).
fn project_from_gitdir_file(text: &str) -> Option<String> {
    let gitdir = Path::new(text.lines().next()?.strip_prefix("gitdir:")?.trim());
    let worktrees = gitdir.parent()?;
    if worktrees.file_name()? != "worktrees" {
        return None;
    }
    let common = worktrees.parent()?;
    let common_name = common.file_name()?.to_str()?;
    let name = if common_name == ".git" {
        common.parent()?.file_name()?.to_str()?
    } else {
        common_name.strip_suffix(".git").unwrap_or(common_name)
    };
    (!name.is_empty()).then(|| name.to_string())
}

#[cfg(test)]
#[path = "project_test.rs"]
mod tests;
