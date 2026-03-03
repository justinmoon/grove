use std::path::Path;

use crate::todo::Todo;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutKind {
    Pair,
    Trio,
    Implement,
    None,
}

impl LayoutKind {
    pub fn all() -> &'static [LayoutKind] {
        &[
            LayoutKind::Pair,
            LayoutKind::Trio,
            LayoutKind::Implement,
            LayoutKind::None,
        ]
    }

    pub fn label(&self) -> &'static str {
        match self {
            LayoutKind::Pair => "pair (2 panes, even-horizontal)",
            LayoutKind::Trio => "trio (3 panes, main-vertical)",
            LayoutKind::Implement => "implement (3 agent panes)",
            LayoutKind::None => "none (no layout)",
        }
    }

    pub fn tmux_layout(&self) -> &'static str {
        match self {
            LayoutKind::Pair => "even-horizontal",
            LayoutKind::Trio | LayoutKind::Implement => "main-vertical",
            LayoutKind::None => "",
        }
    }
}

impl std::fmt::Display for LayoutKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.label())
    }
}

/// A pane is either empty (shell) or runs a command.
#[derive(Debug, Clone, PartialEq)]
pub enum PaneSpec {
    Shell,
    Command(String),
}

pub struct GeneratedLayout {
    pub kind: LayoutKind,
    pub panes: Vec<PaneSpec>,
}

pub fn generate(kind: LayoutKind, work_dir: &Path, todo: &Todo) -> Option<GeneratedLayout> {
    match kind {
        LayoutKind::None => None,
        _ => {
            let panes = build_panes(kind, work_dir, todo);
            Some(GeneratedLayout { kind, panes })
        }
    }
}

fn build_panes(kind: LayoutKind, work_dir: &Path, todo: &Todo) -> Vec<PaneSpec> {
    let todo_path = work_dir.join("todos").join(&todo.filename);
    let todo_str = todo_path.to_string_lossy();

    match kind {
        LayoutKind::Pair => vec![PaneSpec::Shell, PaneSpec::Shell],
        LayoutKind::Trio => vec![PaneSpec::Shell, PaneSpec::Shell, PaneSpec::Shell],
        LayoutKind::Implement => vec![
            PaneSpec::Command(format!(
                "claude --dangerously-skip-permissions 'Read {todo_str} and implement it.'"
            )),
            PaneSpec::Command(format!(
                "codex --yolo 'Read {todo_str} and review the implementation.'"
            )),
            PaneSpec::Command(format!(
                "claude --dangerously-skip-permissions 'Read {todo_str} and review the implementation.'"
            )),
        ],
        LayoutKind::None => unreachable!(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn test_todo() -> Todo {
        Todo {
            path: PathBuf::from("todos/my-feature.md"),
            filename: "my-feature.md".to_string(),
            stem: "my-feature".to_string(),
            title: "My Feature".to_string(),
            content: "# My Feature\nDo the thing".to_string(),
        }
    }

    #[test]
    fn test_pair_layout() {
        let result = generate(
            LayoutKind::Pair,
            Path::new("/repo/worktrees/my-feature"),
            &test_todo(),
        );
        let layout = result.unwrap();
        assert_eq!(layout.panes.len(), 2);
        assert_eq!(layout.panes[0], PaneSpec::Shell);
        assert_eq!(layout.kind.tmux_layout(), "even-horizontal");
    }

    #[test]
    fn test_trio_layout() {
        let result = generate(
            LayoutKind::Trio,
            Path::new("/repo/worktrees/my-feature"),
            &test_todo(),
        );
        let layout = result.unwrap();
        assert_eq!(layout.panes.len(), 3);
        assert_eq!(layout.kind.tmux_layout(), "main-vertical");
    }

    #[test]
    fn test_implement_layout() {
        let result = generate(
            LayoutKind::Implement,
            Path::new("/repo/worktrees/my-feature"),
            &test_todo(),
        );
        let layout = result.unwrap();
        assert_eq!(layout.panes.len(), 3);
        match &layout.panes[0] {
            PaneSpec::Command(cmd) => assert!(cmd.contains("implement it")),
            _ => panic!("expected command pane"),
        }
        match &layout.panes[1] {
            PaneSpec::Command(cmd) => assert!(cmd.contains("codex")),
            _ => panic!("expected command pane"),
        }
    }

    #[test]
    fn test_none_layout() {
        let result = generate(
            LayoutKind::None,
            Path::new("/repo/worktrees/my-feature"),
            &test_todo(),
        );
        assert!(result.is_none());
    }
}
