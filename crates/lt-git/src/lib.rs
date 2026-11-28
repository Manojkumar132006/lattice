use std::path::Path;

pub struct GitBridge;

impl GitBridge {
    /// Checks if a directory contains a `.git` folder (co-located mode).
    pub fn is_git_repo(root: &Path) -> bool {
        root.join(".git").exists()
    }

    /// Discovers current git head branch if present.
    pub fn current_branch(root: &Path) -> Option<String> {
        let head_file = root.join(".git").join("HEAD");
        if let Ok(content) = std::fs::read_to_string(head_file) {
            if let Some(branch) = content.trim().strip_prefix("ref: refs/heads/") {
                return Some(branch.to_string());
            }
        }
        None
    }
}
