use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};

use crate::git;

pub struct WorktreeResult {
    pub path: PathBuf,
    pub branch: String,
    pub reused: bool,
}

pub fn create(repo_root: &Path, branch: &str) -> Result<WorktreeResult> {
    let worktree_path = repo_root.join("worktrees").join(branch);

    // Reuse existing worktree
    if worktree_path.exists() {
        eprintln!(
            "grove: reusing existing worktree at {}",
            worktree_path.display()
        );
        return Ok(WorktreeResult {
            path: worktree_path,
            branch: branch.to_string(),
            reused: true,
        });
    }

    let start_point = git::current_branch()?;

    // If on main/master with clean tree, pull latest
    if (start_point == "main" || start_point == "master") && git::is_clean(repo_root)? {
        eprintln!("grove: pulling latest {start_point}...");
        if let Err(e) = git::pull_ff(repo_root) {
            eprintln!("grove: pull failed, continuing with local {start_point}: {e}");
        }
    }

    // Create worktrees directory
    let worktrees_dir = repo_root.join("worktrees");
    std::fs::create_dir_all(&worktrees_dir)
        .with_context(|| format!("creating {}", worktrees_dir.display()))?;

    // Create the worktree
    let status = Command::new("git")
        .args([
            "worktree",
            "add",
            "-b",
            branch,
            &worktree_path.to_string_lossy(),
            &start_point,
        ])
        .current_dir(repo_root)
        .status()
        .context("failed to run git worktree add")?;
    if !status.success() {
        anyhow::bail!("git worktree add failed");
    }

    let abs_path = std::fs::canonicalize(&worktree_path).unwrap_or_else(|_| worktree_path.clone());

    // Copy untracked .env* files
    let env_files = git::untracked_env_files(repo_root)?;
    for src in &env_files {
        let name = src.file_name().unwrap();
        let dest = abs_path.join(name);
        if !dest.exists() {
            if let Err(e) = std::fs::copy(src, &dest) {
                eprintln!("grove: failed to copy {}: {e}", src.display());
            }
        }
    }

    // direnv allow (ignore failure)
    let _ = Command::new("direnv")
        .arg("allow")
        .current_dir(&abs_path)
        .status();

    Ok(WorktreeResult {
        path: abs_path,
        branch: branch.to_string(),
        reused: false,
    })
}
