use std::io::{self, IsTerminal};

use crossterm::{
    cursor::Show,
    event::{
        self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind,
        KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
    },
    execute,
    style::Print,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use pyo3::{exceptions::PyRuntimeError, prelude::*};
use ratatui::{
    Terminal,
    backend::CrosstermBackend,
    layout::{Constraint, Layout, Position, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Clear, List, ListState, Paragraph, Wrap},
};

use crate::CommandSpec;

type Rows = Vec<Vec<Vec<String>>>;

struct RestoreTerminal(&'static str);

impl Drop for RestoreTerminal {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(
            io::stdout(),
            Print(self.0),
            DisableMouseCapture,
            LeaveAlternateScreen,
            Show
        );
    }
}

#[pyfunction]
pub(crate) fn run_terminal(
    py: Python<'_>,
    title: String,
    commands: Vec<CommandSpec>,
    submit: Py<PyAny>,
) -> PyResult<()> {
    py.detach(move || {
        if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
            return Err(PyRuntimeError::new_err(
                "--tui requires an interactive terminal",
            ));
        }
        if commands.is_empty() {
            return Err(PyRuntimeError::new_err(
                "This application has no visible commands",
            ));
        }
        run(&title, &commands, &submit)
            .map_err(|error| PyRuntimeError::new_err(format!("Terminal form: {error}")))
    })
}

#[derive(Default)]
struct Draft {
    field: usize,
    row: usize,
    slot: usize,
    values: Rows,
}

impl Draft {
    fn focus(&mut self, field: usize, row: usize, slot: usize) {
        self.field = field;
        self.row = row;
        self.slot = slot;
    }

    fn choose(&mut self, command: &CommandSpec, choice: usize) {
        let slots = &command.1[self.field].4;
        let rows = &mut self.values[self.field];
        if rows.is_empty() {
            rows.push(vec![String::new(); slots.len()]);
        }
        rows[self.row][self.slot].clone_from(&slots[self.slot].1[choice]);
    }

    fn scroll(&mut self, down: bool) {
        if self.values.is_empty() {
            return;
        }
        if down {
            if self.row + 1 < self.values[self.field].len() {
                self.row += 1;
            } else if self.field + 1 < self.values.len() {
                self.focus(self.field + 1, 0, 0);
            }
        } else if self.row > 0 {
            self.row -= 1;
        } else if self.field > 0 {
            self.focus(
                self.field - 1,
                self.values[self.field - 1].len().saturating_sub(1),
                0,
            );
        }
    }

    fn edit(&mut self, command: &CommandSpec, key: KeyEvent) {
        let fields = &command.1;
        if fields.is_empty() {
            return;
        }
        let (_, _, _, repeat, slots, _) = &fields[self.field];
        let rows = &mut self.values[self.field];
        match key.code {
            KeyCode::Up | KeyCode::Down if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.row = if key.code == KeyCode::Up {
                    self.row.saturating_sub(1)
                } else {
                    (self.row + 1).min(rows.len().saturating_sub(1))
                };
            }
            KeyCode::Up | KeyCode::Down => {
                self.field = if key.code == KeyCode::Up {
                    self.field.saturating_sub(1)
                } else {
                    (self.field + 1).min(fields.len() - 1)
                };
                self.row = 0;
                self.slot = 0;
            }
            KeyCode::Tab | KeyCode::BackTab => {
                self.slot = if key.code == KeyCode::Tab {
                    (self.slot + 1) % slots.len()
                } else {
                    (self.slot + slots.len() - 1) % slots.len()
                };
            }
            KeyCode::Insert if *repeat || rows.is_empty() => {
                rows.push(vec![String::new(); slots.len()]);
                self.row = rows.len() - 1;
                self.slot = 0;
            }
            KeyCode::Delete if !rows.is_empty() => {
                rows.remove(self.row);
                self.row = self.row.min(rows.len().saturating_sub(1));
            }
            KeyCode::Char(_)
                if key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) => {}
            KeyCode::Char(_) | KeyCode::Backspace => {
                let choices = &slots[self.slot].1;
                let edits_value = match key.code {
                    KeyCode::Char(_) => choices.is_empty(),
                    KeyCode::Backspace => choices.is_empty() && !rows.is_empty(),
                    _ => false,
                };
                if !edits_value {
                    return;
                }
                if rows.is_empty() {
                    rows.push(vec![String::new(); slots.len()]);
                }
                let value = &mut rows[self.row][self.slot];
                match key.code {
                    KeyCode::Char(char) if choices.is_empty() => value.push(char),
                    KeyCode::Backspace if choices.is_empty() => {
                        value.pop();
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    fn submission(&self, command: &CommandSpec) -> Result<Rows, String> {
        for ((label, _, required, _, slots, _), rows) in command.1.iter().zip(&self.values) {
            if *required && rows.is_empty() {
                return Err(format!("Enter a value for {label}."));
            }
            if rows.iter().any(|row| {
                row.iter()
                    .zip(slots)
                    .any(|(value, (_, choices, _))| !choices.is_empty() && !choices.contains(value))
            }) {
                return Err(format!("Choose a value for {label}."));
            }
        }
        Ok(self.values.clone())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Command(usize),
    Field(usize, usize, usize),
    Choice(usize),
    Key(KeyCode),
}

type Hits = Vec<(Rect, Action)>;

struct Browser<'a> {
    title: &'a str,
    commands: &'a [CommandSpec],
    selected: usize,
    drafts: Vec<Draft>,
    dropdown: Option<usize>,
    error: String,
}

impl Browser<'_> {
    fn choices(&self) -> &[String] {
        let draft = &self.drafts[self.selected];
        self.commands[self.selected]
            .1
            .get(draft.field)
            .map_or(&[], |field| field.4[draft.slot].1.as_slice())
    }

    fn open_dropdown(&mut self) {
        if self.choices().is_empty() {
            return;
        }
        let draft = &self.drafts[self.selected];
        self.dropdown = Some(
            draft.values[draft.field]
                .get(draft.row)
                .and_then(|row| {
                    self.choices()
                        .iter()
                        .position(|choice| choice == &row[draft.slot])
                })
                .unwrap_or(0),
        );
    }

    fn apply(&mut self, action: Action, submit: &Py<PyAny>) -> bool {
        match action {
            Action::Command(index) => {
                self.selected = index;
                self.dropdown = None;
                self.error.clear();
            }
            Action::Field(field, row, slot) => {
                self.drafts[self.selected].focus(field, row, slot);
                self.dropdown = None;
                self.open_dropdown();
            }
            Action::Choice(choice) => {
                self.drafts[self.selected].choose(&self.commands[self.selected], choice);
                self.dropdown = None;
            }
            Action::Key(code) => return self.key(KeyEvent::new(code, KeyModifiers::NONE), submit),
        }
        false
    }

    fn key(&mut self, key: KeyEvent, submit: &Py<PyAny>) -> bool {
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            return true;
        }
        if let Some(choice) = self.dropdown {
            match key.code {
                KeyCode::Esc => self.dropdown = None,
                KeyCode::Up => self.dropdown = Some(choice.saturating_sub(1)),
                KeyCode::Down => self.dropdown = Some((choice + 1).min(self.choices().len() - 1)),
                KeyCode::Enter => return self.apply(Action::Choice(choice), submit),
                _ => {}
            }
            return false;
        }
        match key.code {
            KeyCode::Esc => return true,
            KeyCode::F(2) => {
                return self.apply(
                    Action::Command((self.selected + 1) % self.commands.len()),
                    submit,
                );
            }
            KeyCode::Enter => {
                self.error =
                    match self.drafts[self.selected].submission(&self.commands[self.selected]) {
                        Err(message) => message,
                        Ok(values) => match Python::attach(|py| {
                            submit
                                .call1(py, (self.selected, values))?
                                .extract::<Option<String>>(py)
                        }) {
                            Ok(None) => return true,
                            Ok(Some(message)) => message,
                            Err(error) => error.to_string(),
                        },
                    };
            }
            KeyCode::Right => self.open_dropdown(),
            _ => self.drafts[self.selected].edit(&self.commands[self.selected], key),
        }
        false
    }

    fn mouse(&mut self, mouse: MouseEvent, hits: &Hits, submit: &Py<PyAny>) -> bool {
        let point = Position::new(mouse.column, mouse.row);
        let target = hits
            .iter()
            .rev()
            .find(|(area, _)| area.contains(point))
            .map(|(_, action)| *action);
        let down = match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                if self.dropdown.is_some() && !matches!(target, Some(Action::Choice(_))) {
                    self.dropdown = None;
                    return false;
                }
                return target.is_some_and(|action| self.apply(action, submit));
            }
            MouseEventKind::ScrollDown => true,
            MouseEventKind::ScrollUp => false,
            _ => return false,
        };
        if self.dropdown.is_none() && matches!(target, Some(Action::Command(_))) {
            let index = if down {
                (self.selected + 1).min(self.commands.len() - 1)
            } else {
                self.selected.saturating_sub(1)
            };
            return self.apply(Action::Command(index), submit);
        }
        if self.dropdown.is_some() {
            let code = if down { KeyCode::Down } else { KeyCode::Up };
            return self.apply(Action::Key(code), submit);
        }
        self.drafts[self.selected].scroll(down);
        false
    }
}

fn run(title: &str, commands: &[CommandSpec], submit: &Py<PyAny>) -> io::Result<()> {
    enable_raw_mode()?;
    let (pointer, reset) = if std::env::var_os("KITTY_WINDOW_ID").is_some() {
        ("\x1b]22;>default\x1b\\", "\x1b]22;<\x1b\\")
    } else if std::env::var_os("XTERM_VERSION").is_some() {
        ("\x1b]22;left_ptr\x1b\\", "\x1b]22;\x1b\\")
    } else {
        ("", "")
    };
    let _restore = RestoreTerminal(reset);
    execute!(
        io::stdout(),
        EnterAlternateScreen,
        EnableMouseCapture,
        Print(pointer)
    )?;
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    let mut browser = Browser {
        title,
        commands,
        selected: 0,
        drafts: commands
            .iter()
            .map(|command| Draft {
                values: vec![Vec::new(); command.1.len()],
                ..Default::default()
            })
            .collect(),
        dropdown: None,
        error: String::new(),
    };
    loop {
        let mut hits = Vec::new();
        terminal.draw(|frame| render(frame, &browser, &mut hits))?;
        let done = match event::read()? {
            Event::Key(key) if key.kind != KeyEventKind::Release => browser.key(key, submit),
            Event::Mouse(mouse) => browser.mouse(mouse, &hits, submit),
            _ => false,
        };
        if done {
            return Ok(());
        }
    }
}

fn render(frame: &mut ratatui::Frame, browser: &Browser<'_>, hits: &mut Hits) {
    let area = frame.area();
    let [header, body, help, actions, keys] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(2),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(area);
    let sidebar = if body.width >= 70 { 24 } else { body.width / 3 };
    let [commands, form] =
        Layout::horizontal([Constraint::Length(sidebar), Constraint::Fill(1)]).areas(body);
    let command = &browser.commands[browser.selected];
    let draft = &browser.drafts[browser.selected];
    frame.render_widget(
        Paragraph::new(browser.title).style(Style::new().add_modifier(Modifier::BOLD)),
        header,
    );
    let mut command_state = ListState::default().with_selected(Some(browser.selected));
    let panel = Block::bordered().title(" Commands ");
    let list_area = panel.inner(commands);
    frame.render_stateful_widget(
        List::new(browser.commands.iter().map(|(name, _)| name.as_str()))
            .block(panel)
            .highlight_symbol("› ")
            .highlight_style(active()),
        commands,
        &mut command_state,
    );
    for (line, index) in (command_state.offset()..browser.commands.len())
        .take(list_area.height.into())
        .enumerate()
    {
        let line = Rect::new(list_area.x, list_area.y + line as u16, list_area.width, 1);
        hits.push((line, Action::Command(index)));
    }

    let caption = if browser.error.is_empty() {
        let mut lines = Vec::new();
        if let Some((_, help, _, _, _, default)) = command.1.get(draft.field) {
            if !help.is_empty() {
                lines.push(Line::from(help.as_str()));
            }
            if let Some(default) = default {
                lines.push(Line::from(Span::styled(
                    format!("Default: {default}"),
                    placeholder(),
                )));
            }
        }
        Paragraph::new(lines)
    } else {
        Paragraph::new(browser.error.as_str()).style(Style::new().fg(Color::LightRed))
    };
    frame.render_widget(caption.wrap(Wrap { trim: true }), help);
    let [run, cancel, add, remove, _] = Layout::horizontal([
        Constraint::Length(11),
        Constraint::Length(14),
        Constraint::Length(13),
        Constraint::Length(15),
        Constraint::Fill(1),
    ])
    .areas(actions);
    draw_action(frame, run, " Enter Run ", Action::Key(KeyCode::Enter), hits);
    draw_action(
        frame,
        cancel,
        " Esc Cancel ",
        Action::Key(KeyCode::Esc),
        hits,
    );
    if let Some(field) = command.1.get(draft.field) {
        let rows = &draft.values[draft.field];
        if field.3 || rows.is_empty() {
            draw_action(frame, add, " Ins Add ", Action::Key(KeyCode::Insert), hits);
        }
        if !rows.is_empty() {
            draw_action(
                frame,
                remove,
                " Del Remove ",
                Action::Key(KeyCode::Delete),
                hits,
            );
        }
    }
    frame.render_widget(
        Paragraph::new("↑↓ Fields  ·  Tab Values  ·  → Open choices  ·  F2 Switch command")
            .style(Style::new().add_modifier(Modifier::DIM)),
        keys,
    );
    if let Some(anchor) = render_fields(frame, form, command, draft, hits)
        && let Some(choice) = browser.dropdown
    {
        render_dropdown(frame, anchor, browser.choices(), choice, hits);
    }
}

fn render_fields(
    frame: &mut ratatui::Frame,
    area: Rect,
    command: &CommandSpec,
    draft: &Draft,
    hits: &mut Hits,
) -> Option<Rect> {
    let panel = Block::bordered().title(format!(" {} ", command.0));
    let inner = panel.inner(area);
    frame.render_widget(panel, area);
    let mut rows = Vec::new();
    let mut next_line = 0usize;
    for (field, values) in draft.values.iter().enumerate() {
        for row in 0..values.len().max(1) {
            rows.push((field, row, next_line));
            next_line += 1;
        }
        next_line += 1;
    }
    let visible = usize::from(inner.height);
    if visible == 0 || inner.width == 0 {
        return None;
    }
    let selected = rows
        .iter()
        .find_map(|&(field, row, line)| (field == draft.field && row == draft.row).then_some(line))
        .unwrap_or(0);
    let start = selected
        .saturating_sub(visible / 2)
        .min(next_line.saturating_sub(1).saturating_sub(visible));
    let label_width = command
        .1
        .iter()
        .map(|field| Line::raw(field.0.as_str()).width())
        .max()
        .unwrap_or(0)
        .saturating_add(5)
        .min(usize::from(inner.width / 2)) as u16;
    let mut anchor = None;
    for (field, row, line) in rows
        .into_iter()
        .skip_while(|row| row.2 < start)
        .take_while(|row| row.2 < start + visible)
    {
        let row_area = Rect::new(inner.x, inner.y + (line - start) as u16, inner.width, 1);
        let [label_area, values_area] =
            Layout::horizontal([Constraint::Length(label_width), Constraint::Fill(1)])
                .areas(row_area);
        let (label, _, required, _, slots, default) = &command.1[field];
        let caption = if row == 0 {
            format!(" {label}{}", if *required { " *" } else { "" })
        } else {
            format!("   {}", row + 1)
        };
        let focus = field == draft.field && row == draft.row;
        frame.render_widget(
            Paragraph::new(caption).style(if focus { active() } else { Style::new() }),
            label_area,
        );
        hits.push((label_area, Action::Field(field, row, 0)));
        let widths = vec![Constraint::Fill(1); slots.len()];
        let cells = Layout::horizontal(widths).spacing(1).split(values_area);
        for (slot, (cell, (hint, choices, hidden))) in cells.iter().zip(slots).enumerate() {
            let value = draft.values[field]
                .get(row)
                .map_or("", |values| values[slot].as_str());
            let value = if *hidden && !value.is_empty() {
                "••••"
            } else {
                value
            };
            let default = if row == 0 && slots.len() == 1 {
                default
                    .as_ref()
                    .map(|default| format!("{default} (default)"))
            } else {
                None
            };
            let caption = match (value.is_empty(), choices.is_empty()) {
                (true, true) => default.as_deref().unwrap_or(hint),
                (true, false) => default.as_deref().unwrap_or("Choose a value"),
                (false, _) => value,
            };
            let selected_slot = focus && slot == draft.slot;
            let fill = if selected_slot {
                Color::Rgb(34, 49, 56)
            } else {
                Color::Rgb(40, 43, 48)
            };
            let style = if value.is_empty() {
                placeholder()
            } else {
                Style::new().fg(Color::Gray)
            }
            .bg(fill);
            let icon_width = if choices.is_empty() {
                0
            } else {
                2.min(cell.width)
            };
            let [text_area, icon_area] =
                Layout::horizontal([Constraint::Fill(1), Constraint::Length(icon_width)])
                    .areas(*cell);
            frame.render_widget(
                Paragraph::new(format!(" {caption}")).style(style),
                text_area,
            );
            if icon_width > 0 {
                frame.render_widget(
                    Paragraph::new("▾ ").style(placeholder().bg(fill)),
                    icon_area,
                );
            }
            hits.push((*cell, Action::Field(field, row, slot)));
            if selected_slot {
                anchor = Some(*cell);
            }
        }
    }
    anchor
}

fn render_dropdown(
    frame: &mut ratatui::Frame,
    anchor: Rect,
    choices: &[String],
    selected: usize,
    hits: &mut Hits,
) {
    let screen = frame.area();
    let height = (choices.len().min(8) as u16 + 2).min(screen.height);
    let width = anchor.width.max(22).min(screen.width);
    let below = anchor.bottom();
    let y = if below.saturating_add(height) <= screen.bottom() {
        below
    } else {
        anchor.y.saturating_sub(height)
    };
    let popup = Rect::new(
        anchor.x.min(screen.right().saturating_sub(width)),
        y,
        width,
        height,
    );
    let block = Block::bordered()
        .title(" Choices ")
        .style(Style::new().bg(Color::Rgb(35, 43, 53)));
    let inner = block.inner(popup);
    frame.render_widget(Clear, popup);
    let mut state = ListState::default().with_selected(Some(selected));
    frame.render_stateful_widget(
        List::new(choices.iter().map(String::as_str))
            .block(block)
            .highlight_symbol("› ")
            .highlight_style(active()),
        popup,
        &mut state,
    );
    for (line, index) in (state.offset()..choices.len())
        .take(inner.height.into())
        .enumerate()
    {
        hits.push((
            Rect::new(inner.x, inner.y + line as u16, inner.width, 1),
            Action::Choice(index),
        ));
    }
}

fn draw_action(
    frame: &mut ratatui::Frame,
    area: Rect,
    label: &'static str,
    action: Action,
    hits: &mut Hits,
) {
    frame.render_widget(Paragraph::new(label).style(active()), area);
    hits.push((area, action));
}

fn active() -> Style {
    Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD)
}

fn placeholder() -> Style {
    Style::new().fg(Color::Rgb(145, 151, 160))
}
