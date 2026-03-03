use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result};

use crate::layout::{GeneratedLayout, PaneSpec};

/// Check that we're inside a tmux session.
pub fn require_tmux() -> Result<()> {
    if std::env::var("TMUX").is_err() {
        anyhow::bail!("grove must be run inside a tmux session");
    }
    Ok(())
}

/// Create a new tmux window with the layout applied, then switch to it.
pub fn apply_layout(layout: &GeneratedLayout, work_dir: &Path, name: &str) -> Result<()> {
    let dir = work_dir.to_string_lossy();

    // Create a new window (becomes the active window)
    let first_cmd = match layout.panes.first() {
        Some(PaneSpec::Command(cmd)) => cmd.as_str(),
        _ => "",
    };

    let mut new_window_args = vec![
        "new-window",
        "-n",
        name,
        "-c",
        &dir,
    ];
    if !first_cmd.is_empty() {
        new_window_args.push(first_cmd);
    }

    let status = Command::new("tmux")
        .args(&new_window_args)
        .status()
        .context("failed to create tmux window")?;
    if !status.success() {
        anyhow::bail!("tmux new-window failed");
    }

    // Split additional panes
    for pane_spec in layout.panes.iter().skip(1) {
        let mut args = vec![
            "split-window".to_string(),
            "-h".to_string(),
            "-c".to_string(),
            dir.to_string(),
        ];
        if let PaneSpec::Command(cmd) = pane_spec {
            args.push(cmd.clone());
        }
        let status = Command::new("tmux")
            .args(&args)
            .status()
            .context("failed to run tmux split-window")?;
        if !status.success() {
            anyhow::bail!("tmux split-window failed");
        }
    }

    // Apply the tmux layout
    let tmux_layout = layout.kind.tmux_layout();
    if !tmux_layout.is_empty() {
        let status = Command::new("tmux")
            .args(["select-layout", tmux_layout])
            .status()
            .context("failed to run tmux select-layout")?;
        if !status.success() {
            anyhow::bail!("tmux select-layout failed");
        }
    }

    // Select pane 0
    let _ = Command::new("tmux")
        .args(["select-pane", "-t", ":.0"])
        .status();

    Ok(())
}
