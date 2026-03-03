use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

#[derive(Debug, Clone)]
pub struct Todo {
    pub path: PathBuf,
    pub filename: String,
    pub stem: String,
    pub title: String,
    pub content: String,
}

pub fn discover_todos(git_root: &Path) -> Result<Vec<Todo>> {
    let todos_dir = git_root.join("todos");
    if !todos_dir.is_dir() {
        anyhow::bail!("No todos/ directory found in {}", git_root.display());
    }

    let mut todos = Vec::new();
    let mut entries: Vec<_> = std::fs::read_dir(&todos_dir)
        .with_context(|| format!("failed to read {}", todos_dir.display()))?
        .filter_map(|e| e.ok())
        .collect();
    entries.sort_by_key(|e| e.file_name());

    for entry in entries {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("md") {
            continue;
        }
        let filename = entry.file_name().to_string_lossy().to_string();
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let content = std::fs::read_to_string(&path)
            .with_context(|| format!("reading {}", path.display()))?;
        let title = extract_title(&content).unwrap_or_else(|| stem.clone());

        todos.push(Todo {
            path,
            filename,
            stem,
            title,
            content,
        });
    }

    Ok(todos)
}

fn extract_title(content: &str) -> Option<String> {
    for line in content.lines() {
        let trimmed = line.trim();
        if let Some(heading) = trimmed.strip_prefix("# ") {
            let title = heading.trim();
            if !title.is_empty() {
                return Some(title.to_string());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_extract_title_with_heading() {
        assert_eq!(
            extract_title("# My Title\nsome body"),
            Some("My Title".to_string())
        );
    }

    #[test]
    fn test_extract_title_without_heading() {
        assert_eq!(extract_title("no heading here\njust text"), None);
    }

    #[test]
    fn test_extract_title_skips_blank_lines() {
        assert_eq!(
            extract_title("\n\n# Found It\n"),
            Some("Found It".to_string())
        );
    }

    #[test]
    fn test_discover_todos() {
        let dir = TempDir::new().unwrap();
        let todos_dir = dir.path().join("todos");
        std::fs::create_dir(&todos_dir).unwrap();

        std::fs::write(todos_dir.join("alpha.md"), "# Alpha Task\nbody").unwrap();
        std::fs::write(todos_dir.join("beta.md"), "no heading\njust text").unwrap();
        std::fs::write(todos_dir.join("not-a-todo.txt"), "ignored").unwrap();

        let todos = discover_todos(dir.path()).unwrap();
        assert_eq!(todos.len(), 2);
        assert_eq!(todos[0].stem, "alpha");
        assert_eq!(todos[0].title, "Alpha Task");
        assert_eq!(todos[1].stem, "beta");
        assert_eq!(todos[1].title, "beta"); // falls back to stem
    }

    #[test]
    fn test_discover_no_todos_dir() {
        let dir = TempDir::new().unwrap();
        let result = discover_todos(dir.path());
        assert!(result.is_err());
    }
}
