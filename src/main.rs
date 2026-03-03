mod cli;
mod git;
mod layout;
mod tmux;
mod todo;
mod tui;
mod worktree;

use std::path::PathBuf;

use anyhow::Result;
use clap::Parser;
use dialoguer::{Input, Select};

use cli::{Cli, Command};
use layout::LayoutKind;

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.effective_command() {
        Command::Browse => run_browse(),
    }
}

struct WorkDir {
    path: PathBuf,
    name: String,
}

fn run_browse() -> Result<()> {
    tmux::require_tmux()?;

    let repo_root = git::repo_root()?;
    let git_root = git::git_root()?;

    let todos = todo::discover_todos(&git_root)?;
    if todos.is_empty() {
        anyhow::bail!("No todos found in {}/todos/", git_root.display());
    }

    let selected = tui::run_picker(&todos)?;
    let todo = match selected {
        Some(t) => t,
        None => {
            eprintln!("grove: no todo selected");
            return Ok(());
        }
    };

    eprintln!("grove: selected \"{}\"", todo.title);

    // Ask: use current directory or create a worktree?
    let work = prompt_work_dir(&repo_root, &todo)?;

    // Prompt for layout
    let layout_kinds = LayoutKind::all();
    let layout_labels: Vec<String> = layout_kinds.iter().map(|k| k.label().to_string()).collect();
    let layout_idx = Select::new()
        .with_prompt("Layout")
        .items(&layout_labels)
        .default(0)
        .interact()?;
    let layout_kind = layout_kinds[layout_idx];

    // Apply layout: create new tmux window with panes
    if let Some(generated) = layout::generate(layout_kind, &work.path, &todo) {
        tmux::apply_layout(&generated, &work.path, &work.name)?;
    } else {
        eprintln!("grove: ready in {}", work.path.display());
    }

    Ok(())
}

fn prompt_work_dir(repo_root: &std::path::Path, todo: &todo::Todo) -> Result<WorkDir> {
    let choices = ["Create worktree (like ga)", "Use current directory"];
    let idx = Select::new()
        .with_prompt("Working directory")
        .items(&choices)
        .default(0)
        .interact()?;

    if idx == 0 {
        let branch: String = Input::new()
            .with_prompt("Branch name")
            .default(todo.stem.clone())
            .interact_text()?;

        let wt = worktree::create(repo_root, &branch)?;
        if wt.reused {
            eprintln!("grove: reusing worktree at {}", wt.path.display());
        } else {
            eprintln!("grove: created worktree at {}", wt.path.display());
        }
        Ok(WorkDir {
            path: wt.path,
            name: branch,
        })
    } else {
        let cwd = std::env::current_dir()?;
        Ok(WorkDir {
            path: cwd,
            name: todo.stem.clone(),
        })
    }
}
