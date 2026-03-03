use std::cmp::min;
use std::io::{self, Stdout};

use anyhow::{Context, Result};
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, ListState, Paragraph, Wrap};
use ratatui::Terminal;
use tui_markdown::from_str;

use crate::todo::Todo;

struct TuiState {
    todos: Vec<Todo>,
    filtered: Vec<usize>,
    list_state: ListState,
    /// Which todo is confirmed/active (index into todos vec)
    current_todo: usize,
    /// Per-todo scroll positions (indexed by todos vec position)
    scroll_positions: Vec<u16>,
    /// Height of the reader area (set each frame)
    reader_height: u16,
    /// Is the picker overlay visible?
    picker_open: bool,
    /// Is the picker in filter mode?
    filter_mode: bool,
    filter_query: String,
    /// Height of the picker list area (set each frame)
    picker_height: usize,
    show_help: bool,
}

impl TuiState {
    fn new(todos: Vec<Todo>) -> Self {
        let filtered: Vec<usize> = (0..todos.len()).collect();
        let scroll_positions = vec![0u16; todos.len()];
        let mut list_state = ListState::default();
        if !filtered.is_empty() {
            list_state.select(Some(0));
        }
        Self {
            todos,
            filtered,
            list_state,
            current_todo: 0,
            scroll_positions,
            reader_height: 20,
            picker_open: true,
            filter_mode: false,
            filter_query: String::new(),
            picker_height: 10,
            show_help: false,
        }
    }

    fn refresh_filtered(&mut self) {
        self.filtered.clear();
        for (idx, todo) in self.todos.iter().enumerate() {
            if !self.filter_query.trim().is_empty() {
                let query = self.filter_query.to_lowercase();
                let haystack = format!("{} {}", todo.title, todo.stem).to_lowercase();
                if !haystack.contains(&query) {
                    continue;
                }
            }
            self.filtered.push(idx);
        }

        if self.filtered.is_empty() {
            self.list_state.select(None);
        } else if let Some(selected) = self.list_state.selected() {
            if selected >= self.filtered.len() {
                self.list_state.select(Some(self.filtered.len() - 1));
            }
        } else {
            self.list_state.select(Some(0));
        }
    }

    fn selected_filtered_todo_index(&self) -> Option<usize> {
        self.list_state
            .selected()
            .and_then(|idx| self.filtered.get(idx).copied())
    }

    /// The todo index currently displayed in the reader.
    /// When picker is open, this is the highlighted picker item.
    /// When closed, this is the confirmed current_todo.
    fn displayed_todo_index(&self) -> usize {
        if self.picker_open {
            self.selected_filtered_todo_index()
                .unwrap_or(self.current_todo)
        } else {
            self.current_todo
        }
    }

    fn displayed_todo(&self) -> &Todo {
        &self.todos[self.displayed_todo_index()]
    }

    fn current_todo(&self) -> &Todo {
        &self.todos[self.current_todo]
    }

    fn scroll(&self) -> u16 {
        self.scroll_positions[self.displayed_todo_index()]
    }

    fn scroll_mut(&mut self) -> &mut u16 {
        let idx = self.displayed_todo_index();
        &mut self.scroll_positions[idx]
    }

    fn move_picker(&mut self, delta: i32) {
        if self.filtered.is_empty() {
            return;
        }
        let max_index = self.filtered.len() as i32 - 1;
        let current = self.list_state.selected().unwrap_or(0) as i32;
        let next = min(max_index, (current + delta).max(0)) as usize;
        self.list_state.select(Some(next));
    }

    fn scroll_reader(&mut self, delta: i16) {
        let s = self.scroll_mut();
        if delta > 0 {
            *s = s.saturating_add(delta as u16);
        } else {
            *s = s.saturating_sub((-delta) as u16);
        }
    }

    fn scroll_page(&mut self, direction: i16) {
        let half = (self.reader_height / 2).max(1) as i16;
        self.scroll_reader(half * direction);
    }

    fn scroll_full_page(&mut self, direction: i16) {
        let page = self.reader_height.saturating_sub(1).max(1) as i16;
        self.scroll_reader(page * direction);
    }

    fn scroll_percent(&self) -> String {
        let scroll = self.scroll();
        if scroll == 0 {
            return "Top".to_string();
        }
        let line_count = self.displayed_todo().content.lines().count() as u16;
        if line_count <= self.reader_height {
            return "All".to_string();
        }
        let max_scroll = line_count.saturating_sub(self.reader_height);
        if scroll >= max_scroll {
            return "Bot".to_string();
        }
        let pct = (scroll as f64 / max_scroll as f64 * 100.0) as u16;
        format!("{pct}%")
    }
}

/// Run the TUI picker. Returns the selected Todo, or None if the user quit.
pub fn run_picker(todos: &[Todo]) -> Result<Option<Todo>> {
    let mut state = TuiState::new(todos.to_vec());
    let mut terminal = setup_terminal()?;

    let mut selected: Option<Todo> = None;
    let result = run_loop(&mut terminal, &mut state, &mut selected);

    restore_terminal(&mut terminal)?;
    result?;
    Ok(selected)
}

fn setup_terminal() -> Result<Terminal<CrosstermBackend<Stdout>>> {
    enable_raw_mode().context("failed to enable raw mode")?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen).context("failed to enter alternate screen")?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    terminal.clear()?;
    Ok(terminal)
}

fn restore_terminal(terminal: &mut Terminal<CrosstermBackend<Stdout>>) -> Result<()> {
    disable_raw_mode().context("failed to disable raw mode")?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)
        .context("failed to leave alternate screen")?;
    terminal.show_cursor()?;
    Ok(())
}

fn run_loop(
    terminal: &mut Terminal<CrosstermBackend<Stdout>>,
    state: &mut TuiState,
    selected: &mut Option<Todo>,
) -> Result<()> {
    loop {
        terminal.draw(|frame| {
            let size = frame.area();

            if state.show_help {
                // Status bar at bottom, help fills the rest
                let layout = Layout::default()
                    .direction(Direction::Vertical)
                    .constraints([Constraint::Min(1), Constraint::Length(1)])
                    .split(size);
                let help = render_help();
                frame.render_widget(help, layout[0]);
                let status = render_status_bar(state, layout[1]);
                frame.render_widget(status, layout[1]);
            } else if state.picker_open {
                // Picker at top, reader below, status bar at bottom
                let picker_h = picker_height(state, size.height);
                let layout = Layout::default()
                    .direction(Direction::Vertical)
                    .constraints([
                        Constraint::Length(picker_h),
                        Constraint::Min(1),
                        Constraint::Length(1),
                    ])
                    .split(size);

                state.picker_height = layout[0].height.saturating_sub(2) as usize;
                render_picker(frame, state, layout[0]);

                state.reader_height = layout[1].height;
                let reader = render_reader(state);
                frame.render_widget(reader, layout[1]);

                let status = render_status_bar(state, layout[2]);
                frame.render_widget(status, layout[2]);
            } else {
                // Reader fills everything except 1-line status bar
                let layout = Layout::default()
                    .direction(Direction::Vertical)
                    .constraints([Constraint::Min(1), Constraint::Length(1)])
                    .split(size);

                state.reader_height = layout[0].height;
                let reader = render_reader(state);
                frame.render_widget(reader, layout[0]);

                let status = render_status_bar(state, layout[1]);
                frame.render_widget(status, layout[1]);
            }
        })?;

        if event::poll(std::time::Duration::from_millis(200))? {
            if let Event::Key(key) = event::read()? {
                if handle_key(state, key, selected)? {
                    return Ok(());
                }
            }
        }
    }
}

fn handle_key(state: &mut TuiState, key: KeyEvent, selected: &mut Option<Todo>) -> Result<bool> {
    // Help overlay — any key dismisses
    if state.show_help {
        match key.code {
            KeyCode::Char('?') | KeyCode::Esc | KeyCode::Char('q') => {
                state.show_help = false;
            }
            _ => {}
        }
        return Ok(false);
    }

    // Picker filter mode — captures all keys
    if state.picker_open && state.filter_mode {
        return handle_filter_input(state, key);
    }

    // Ctrl combos
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        match key.code {
            KeyCode::Char('c') => return Ok(true),
            KeyCode::Char('p') => {
                state.picker_open = !state.picker_open;
                if state.picker_open {
                    sync_picker_to_current(state);
                }
                return Ok(false);
            }
            // Picker navigation: ctrl+j/k/h/l
            KeyCode::Char('j') if state.picker_open => {
                state.move_picker(1);
                return Ok(false);
            }
            KeyCode::Char('k') if state.picker_open => {
                state.move_picker(-1);
                return Ok(false);
            }
            KeyCode::Char('h') if state.picker_open => {
                // Close picker, revert to confirmed current_todo
                state.picker_open = false;
                return Ok(false);
            }
            KeyCode::Char('l') if state.picker_open => {
                // Confirm selection, close picker
                if let Some(idx) = state.selected_filtered_todo_index() {
                    state.current_todo = idx;
                }
                state.picker_open = false;
                return Ok(false);
            }
            // Reader scroll: ctrl+d/u half page, ctrl+f/b full page
            KeyCode::Char('d') => {
                state.scroll_page(1);
                return Ok(false);
            }
            KeyCode::Char('u') => {
                state.scroll_page(-1);
                return Ok(false);
            }
            KeyCode::Char('f') => {
                state.scroll_full_page(1);
                return Ok(false);
            }
            KeyCode::Char('b') => {
                state.scroll_full_page(-1);
                return Ok(false);
            }
            _ => {}
        }
        return Ok(false);
    }

    // Plain keys — always control the reader (scrolling works even with picker open)
    handle_reader_key(state, key, selected)
}

fn handle_reader_key(
    state: &mut TuiState,
    key: KeyEvent,
    selected: &mut Option<Todo>,
) -> Result<bool> {
    match key.code {
        KeyCode::Char('q') => return Ok(true),
        KeyCode::Esc => {
            if state.picker_open {
                state.picker_open = false;
            } else {
                return Ok(true);
            }
        }
        KeyCode::Char('?') => state.show_help = true,
        KeyCode::Enter => {
            if state.picker_open {
                // Confirm picker selection, close picker
                if let Some(idx) = state.selected_filtered_todo_index() {
                    state.current_todo = idx;
                }
                state.picker_open = false;
            } else {
                *selected = Some(state.current_todo().clone());
                return Ok(true);
            }
        }
        KeyCode::Char('/') if state.picker_open => {
            state.filter_mode = true;
            state.filter_query.clear();
        }
        // Scroll: j/k = 1 line, d/u = half page, f/b = full page
        KeyCode::Char('j') | KeyCode::Down => state.scroll_reader(1),
        KeyCode::Char('k') | KeyCode::Up => state.scroll_reader(-1),
        KeyCode::Char('d') => state.scroll_page(1),
        KeyCode::Char('u') => state.scroll_page(-1),
        KeyCode::Char('f') | KeyCode::PageDown => state.scroll_full_page(1),
        KeyCode::Char('b') | KeyCode::PageUp => state.scroll_full_page(-1),
        KeyCode::Char('g') | KeyCode::Home => *state.scroll_mut() = 0,
        KeyCode::Char('G') | KeyCode::End => {
            let lines = state.displayed_todo().content.lines().count() as u16;
            *state.scroll_mut() = lines.saturating_sub(state.reader_height);
        }
        _ => {}
    }
    Ok(false)
}

fn handle_filter_input(state: &mut TuiState, key: KeyEvent) -> Result<bool> {
    match key {
        KeyEvent {
            code: KeyCode::Esc, ..
        } => {
            state.filter_mode = false;
            state.filter_query.clear();
            state.refresh_filtered();
        }
        KeyEvent {
            code: KeyCode::Enter,
            ..
        } => {
            state.filter_mode = false;
        }
        KeyEvent {
            code: KeyCode::Backspace,
            ..
        } => {
            state.filter_query.pop();
            state.refresh_filtered();
        }
        KeyEvent {
            code: KeyCode::Char(ch),
            ..
        } => {
            state.filter_query.push(ch);
            state.refresh_filtered();
        }
        _ => {}
    }
    Ok(false)
}

/// Sync picker selection to whichever todo is currently displayed in the reader.
fn sync_picker_to_current(state: &mut TuiState) {
    for (i, &idx) in state.filtered.iter().enumerate() {
        if idx == state.current_todo {
            state.list_state.select(Some(i));
            return;
        }
    }
}

/// Calculate picker overlay height: min(item_count + 2 for border, half terminal).
fn picker_height(state: &TuiState, terminal_height: u16) -> u16 {
    let items = state.filtered.len() as u16;
    let desired = items.saturating_add(2); // +2 for border
    let max = terminal_height / 2;
    desired.min(max).max(3) // at least 3 rows
}

// ── Rendering ───────────────────────────────────────────────────────────────

fn render_reader(state: &TuiState) -> Paragraph<'_> {
    let content = state.displayed_todo().content.as_str();

    Paragraph::new(from_str(content))
        .wrap(Wrap { trim: false })
        .scroll((state.scroll(), 0))
}

fn render_picker(frame: &mut ratatui::Frame<'_>, state: &mut TuiState, area: Rect) {
    let title = if state.filter_mode {
        format!(" /{}_ ", state.filter_query)
    } else if state.filter_query.is_empty() {
        format!(" {} todos ", state.todos.len())
    } else {
        format!(
            " {}/{} todos [{}] ",
            state.filtered.len(),
            state.todos.len(),
            state.filter_query
        )
    };

    let items: Vec<ListItem<'static>> = state
        .filtered
        .iter()
        .map(|idx| {
            let todo = &state.todos[*idx];
            let is_current = *idx == state.current_todo;
            let marker = if is_current { "*" } else { " " };
            let spans = vec![
                Span::styled(
                    format!("{marker} {} ", todo.stem),
                    Style::default().fg(Color::DarkGray),
                ),
                Span::styled(todo.title.clone(), Style::default().fg(Color::White)),
            ];
            ListItem::new(Line::from(spans))
        })
        .collect();

    let highlight = Style::default()
        .fg(Color::Green)
        .add_modifier(Modifier::BOLD);

    let list = List::new(items)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(Color::DarkGray))
                .title(title),
        )
        .highlight_style(highlight)
        .highlight_symbol("> ");

    frame.render_stateful_widget(list, area, &mut state.list_state);
}

fn render_status_bar(state: &TuiState, area: Rect) -> Paragraph<'static> {
    let w = area.width as usize;

    let badge = " grove ";
    let filename = &state.displayed_todo().filename;
    let pct = state.scroll_percent();
    let help = if state.picker_open {
        "^hjkl nav  / filter  enter select"
    } else {
        "^p list  ? help"
    };

    // Build: "badge  filename          pct  help"
    let left = format!("{badge}  {filename}");
    let right = format!("{pct}  {help}");
    let gap = w.saturating_sub(left.len() + right.len() + 1);
    let spans = vec![
        Span::styled(
            badge.to_string(),
            Style::default().fg(Color::Rgb(0, 0, 0)).bg(Color::Cyan),
        ),
        Span::styled(
            format!("  {filename}"),
            Style::default().fg(Color::White).bg(Color::DarkGray),
        ),
        Span::styled(" ".repeat(gap), Style::default().bg(Color::DarkGray)),
        Span::styled(
            format!("{pct}  "),
            Style::default().fg(Color::Cyan).bg(Color::DarkGray),
        ),
        Span::styled(
            help.to_string(),
            Style::default().fg(Color::White).bg(Color::DarkGray),
        ),
    ];

    // Pad to fill width
    let content_len: usize = badge.len() + 2 + filename.len() + gap + pct.len() + 2 + help.len();
    let mut all_spans = spans;
    if content_len < w {
        all_spans.push(Span::styled(
            " ".repeat(w - content_len),
            Style::default().bg(Color::DarkGray),
        ));
    }

    Paragraph::new(Line::from(all_spans))
}

fn render_help() -> Paragraph<'static> {
    let text = "\
Keyboard Shortcuts

Reader (always active)
  j / k / arrows   Scroll up/down one line
  d / u             Scroll half page down/up
  ctrl+d / ctrl+u   (also half page)
  f / b             Scroll full page down/up
  g / G             Go to top/bottom of document
  enter             Select this todo and proceed
  q / esc           Quit

Picker (ctrl+p to toggle)
  ctrl+j / ctrl+k  Move selection up/down
  ctrl+l / enter    Confirm selection, close picker
  ctrl+h / esc      Close picker (cancel)
  /                 Filter list

General
  ctrl+p            Toggle file picker
  ?                 Toggle this help
  ctrl+c            Quit";

    Paragraph::new(text)
        .block(Block::default().borders(Borders::ALL).title(" Help "))
        .wrap(Wrap { trim: false })
        .style(Style::default().fg(Color::Cyan))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_todos(n: usize) -> Vec<Todo> {
        (0..n)
            .map(|i| Todo {
                path: format!("todos/todo-{i}.md").into(),
                filename: format!("todo-{i}.md"),
                stem: format!("todo-{i}"),
                title: format!("Todo {i}"),
                content: format!("# Todo {i}\nBody of todo {i}"),
            })
            .collect()
    }

    #[test]
    fn test_filter() {
        let mut state = TuiState::new(make_todos(5));
        assert_eq!(state.filtered.len(), 5);

        state.filter_query = "todo-2".to_string();
        state.refresh_filtered();
        assert_eq!(state.filtered.len(), 1);
        assert_eq!(state.filtered[0], 2);
    }

    #[test]
    fn test_picker_movement() {
        let mut state = TuiState::new(make_todos(5));
        assert_eq!(state.list_state.selected(), Some(0));

        state.move_picker(1);
        assert_eq!(state.list_state.selected(), Some(1));

        state.move_picker(100);
        assert_eq!(state.list_state.selected(), Some(4));

        state.move_picker(-100);
        assert_eq!(state.list_state.selected(), Some(0));
    }

    #[test]
    fn test_picker_movement_empty() {
        let mut state = TuiState::new(vec![]);
        state.move_picker(1);
        assert_eq!(state.list_state.selected(), None);
    }

    #[test]
    fn test_reader_scroll() {
        let mut state = TuiState::new(make_todos(1));
        assert_eq!(state.scroll(), 0);

        state.scroll_reader(5);
        assert_eq!(state.scroll(), 5);

        state.scroll_reader(-3);
        assert_eq!(state.scroll(), 2);

        state.scroll_reader(-100);
        assert_eq!(state.scroll(), 0);
    }

    #[test]
    fn test_scroll_page() {
        let mut state = TuiState::new(make_todos(1));
        state.reader_height = 20;

        state.scroll_page(1);
        assert_eq!(state.scroll(), 10); // half page

        state.scroll_full_page(1);
        assert_eq!(state.scroll(), 29); // +19
    }

    #[test]
    fn test_per_todo_scroll_positions() {
        let mut state = TuiState::new(make_todos(3));
        // Scroll todo 0
        state.scroll_reader(5);
        assert_eq!(state.scroll(), 5);

        // Switch to todo 1 via picker
        state.picker_open = true;
        state.list_state.select(Some(1));
        assert_eq!(state.displayed_todo_index(), 1);
        assert_eq!(state.scroll(), 0); // fresh scroll for todo 1

        state.scroll_reader(10);
        assert_eq!(state.scroll(), 10);

        // Switch back to todo 0
        state.list_state.select(Some(0));
        assert_eq!(state.displayed_todo_index(), 0);
        assert_eq!(state.scroll(), 5); // preserved

        // Close picker — back to current_todo (0)
        state.picker_open = false;
        assert_eq!(state.scroll(), 5);
    }

    #[test]
    fn test_sync_picker_to_current() {
        let mut state = TuiState::new(make_todos(5));
        state.current_todo = 3;
        sync_picker_to_current(&mut state);
        assert_eq!(state.list_state.selected(), Some(3));
    }

    #[test]
    fn test_scroll_percent() {
        let mut state = TuiState::new(make_todos(1));
        state.reader_height = 20;
        assert_eq!(state.scroll_percent(), "Top");

        // Content is only 2 lines, fits in reader
        assert_eq!(state.scroll_percent(), "Top");
    }

    #[test]
    fn test_picker_height() {
        let state = TuiState::new(make_todos(5));
        // 5 items + 2 border = 7, half of 40 = 20, min(7, 20) = 7
        assert_eq!(picker_height(&state, 40), 7);

        let big_state = TuiState::new(make_todos(50));
        // 50 items + 2 = 52, half of 40 = 20, min(52, 20) = 20
        assert_eq!(picker_height(&big_state, 40), 20);
    }
}
