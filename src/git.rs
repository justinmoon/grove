use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};

/// Returns the root of the primary worktree (parent of .git).
/// Works from any linked worktree by using --git-common-dir.
pub fn repo_root() -> Result<PathBuf> {
    let output = Command::new("git")
        .args(["rev-parse", "--path-format=absolute", "--git-common-dir"])
        .output()
        .context("failed to run git rev-parse --git-common-dir")?;
    if !output.status.success() {
        anyhow::bail!("not in a git repository");
    }
    let common_dir = String::from_utf8(output.stdout)
        .context("invalid utf8 from git")?
        .trim()
        .to_string();
    let root = PathBuf::from(&common_dir)
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from(&common_dir));
    Ok(root)
}

/// Returns the root of the current worktree (may differ from repo_root in linked worktrees).
pub fn git_root() -> Result<PathBuf> {
    let output = Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .context("failed to run git rev-parse --show-toplevel")?;
    if !output.status.success() {
        anyhow::bail!("not in a git repository");
    }
    let root = String::from_utf8(output.stdout)
        .context("invalid utf8 from git")?
        .trim()
        .to_string();
    Ok(PathBuf::from(root))
}

/// Returns the current branch name, or HEAD sha if detached.
pub fn current_branch() -> Result<String> {
    let output = Command::new("git")
        .args(["rev-parse", "--abbrev-ref", "HEAD"])
        .output()
        .context("failed to get current branch")?;
    if !output.status.success() {
        anyhow::bail!("failed to determine current branch");
    }
    Ok(String::from_utf8(output.stdout)
        .context("invalid utf8")?
        .trim()
        .to_string())
}

/// Returns true if the working tree has no changes vs HEAD.
pub fn is_clean(cwd: &Path) -> Result<bool> {
    let output = Command::new("git")
        .args(["diff", "--name-only", "HEAD"])
        .current_dir(cwd)
        .output()
        .context("failed to run git diff")?;
    Ok(output.status.success() && String::from_utf8_lossy(&output.stdout).trim().is_empty())
}

/// Fast-forward pull in the given directory.
pub fn pull_ff(cwd: &Path) -> Result<()> {
    let status = Command::new("git")
        .args(["pull", "--ff-only"])
        .current_dir(cwd)
        .status()
        .context("failed to run git pull --ff-only")?;
    if !status.success() {
        anyhow::bail!("git pull --ff-only failed");
    }
    Ok(())
}

/// Find untracked .env* files in the repo root (skip .envrc and tracked files).
pub fn untracked_env_files(repo_root: &Path) -> Result<Vec<PathBuf>> {
    let mut results = Vec::new();
    let entries = std::fs::read_dir(repo_root)
        .with_context(|| format!("reading directory {}", repo_root.display()))?;

    for entry in entries.filter_map(|e| e.ok()) {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with(".env") {
            continue;
        }
        if name == ".envrc" {
            continue;
        }
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        // Check if tracked
        let output = Command::new("git")
            .args(["ls-files", "--error-unmatch", &name])
            .current_dir(repo_root)
            .output();
        if let Ok(o) = output {
            if o.status.success() {
                continue; // tracked, skip
            }
        }
        results.push(path);
    }

    Ok(results)
}
