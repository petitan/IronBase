//! Listener management modal

use super::render_modal_frame;
use crate::i18n::t;
use crate::theme::Theme;
use crate::widgets::{marked, Input, InputOutcome, TextInput};
use ironbase_mcp_types::params::ListenerAddParams;
use ratatui::prelude::*;
use ratatui::widgets::{Block, Borders, List, ListItem, Paragraph};

/// A configured listener, as the listener tools report it
pub use ironbase_mcp_types::responses::ListenerInfo;

/// Modal mode
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListenerModalMode {
    /// Listing all listeners
    List,
    /// Adding a new listener, or replacing the one in `editing`
    Add,
    /// Confirm action (delete/enable/disable)
    Confirm,
}

/// Confirm action type
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListenerAction {
    Delete,
    Enable,
    Disable,
}

/// Add form field focus
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddField {
    Id,
    Bind,
    Tls,
    /// TLS certificate (PEM); only with TLS on
    CertPath,
    /// TLS private key (PEM); only with TLS on
    KeyPath,
    Description,
}

/// Listener modal state
#[derive(Debug)]
pub struct ListenerState {
    /// Current mode
    pub mode: ListenerModalMode,
    /// List of listeners
    pub listeners: Vec<ListenerInfo>,
    /// Selected index
    pub selected: usize,
    /// Confirm action
    pub confirm_action: Option<ListenerAction>,
    /// Add form: ID
    pub add_id: TextInput,
    /// Add form: Bind address
    pub add_bind: TextInput,
    /// Add form: TLS enabled
    pub add_tls: bool,
    /// Add form: TLS certificate path
    pub add_cert_path: TextInput,
    /// Add form: TLS private key path
    pub add_key_path: TextInput,
    /// Add form: description
    pub add_description: TextInput,
    /// The listener the form replaces (its id is fixed); None = a new one
    pub editing: Option<ListenerInfo>,
    /// Add form: current field
    pub add_field: AddField,
    /// Error message
    pub error: Option<String>,
    /// Success message
    pub success: Option<String>,
    /// Loading state
    pub loading: bool,
    /// Is localhost connection (can edit)
    pub is_localhost: bool,
}

impl Default for ListenerState {
    fn default() -> Self {
        Self::new()
    }
}

impl ListenerState {
    /// Edit the focused field of the add form
    pub fn handle_input(&mut self, input: Input) -> InputOutcome {
        match (self.mode, self.add_field) {
            (ListenerModalMode::Add, AddField::Id) => self.add_id.apply(input),
            (ListenerModalMode::Add, AddField::Bind) => self.add_bind.apply(input),
            (ListenerModalMode::Add, AddField::CertPath) => self.add_cert_path.apply(input),
            (ListenerModalMode::Add, AddField::KeyPath) => self.add_key_path.apply(input),
            (ListenerModalMode::Add, AddField::Description) => self.add_description.apply(input),
            _ => InputOutcome::Ignored,
        }
    }

    pub fn new() -> Self {
        Self {
            mode: ListenerModalMode::List,
            listeners: Vec::new(),
            selected: 0,
            confirm_action: None,
            add_id: TextInput::default(),
            add_bind: TextInput::default(),
            add_tls: false,
            add_cert_path: TextInput::default(),
            add_key_path: TextInput::default(),
            add_description: TextInput::default(),
            editing: None,
            add_field: AddField::Id,
            error: None,
            success: None,
            loading: false,
            is_localhost: false,
        }
    }

    pub fn select_next(&mut self) {
        if !self.listeners.is_empty() {
            self.selected = (self.selected + 1) % self.listeners.len();
        }
    }

    pub fn select_prev(&mut self) {
        if !self.listeners.is_empty() {
            self.selected = self
                .selected
                .checked_sub(1)
                .unwrap_or(self.listeners.len() - 1);
        }
    }

    pub fn get_selected(&self) -> Option<&ListenerInfo> {
        self.listeners.get(self.selected)
    }

    pub fn start_add(&mut self) {
        if self.is_localhost {
            self.mode = ListenerModalMode::Add;
            self.add_id.clear();
            self.add_bind.set_value("0.0.0.0:8080");
            self.add_tls = false;
            self.add_cert_path.clear();
            self.add_key_path.clear();
            self.add_description.clear();
            self.editing = None;
            self.add_field = AddField::Id;
            self.error = None;
            self.success = None;
        }
    }

    /// Open the selected listener in the form: saving replaces it
    /// (`listener_create` with its id), every stored field filled in
    pub fn start_edit(&mut self) {
        if !self.is_localhost {
            return;
        }
        let Some(listener) = self.get_selected().cloned() else {
            return;
        };
        self.mode = ListenerModalMode::Add;
        self.add_id.set_value(&listener.id);
        self.add_bind.set_value(&listener.bind);
        self.add_tls = listener.tls;
        self.add_cert_path
            .set_value(listener.cert_path.as_deref().unwrap_or(""));
        self.add_key_path
            .set_value(listener.key_path.as_deref().unwrap_or(""));
        self.add_description
            .set_value(listener.description.as_deref().unwrap_or(""));
        // The id names the listener being replaced: it is not edited
        self.add_field = AddField::Bind;
        self.editing = Some(listener);
        self.error = None;
        self.success = None;
    }

    /// The form as `listener_create` parameters, or the message of the first
    /// field the server would refuse (TLS needs a certificate and a key)
    pub fn add_params(&self) -> Result<ListenerAddParams, String> {
        let id = self.add_id.value().trim().to_string();
        let bind = self.add_bind.value().trim().to_string();
        if id.is_empty() {
            return Err(t().id_required().to_string());
        }
        if bind.is_empty() {
            return Err(t().bind_required().to_string());
        }
        let optional = |input: &TextInput| {
            Some(input.value().trim().to_string()).filter(|value| !value.is_empty())
        };
        // Without TLS the paths are not sent: the server would store them
        // unused, and a later TLS switch would pick up stale ones
        let (cert_path, key_path) = if self.add_tls {
            let cert_path = optional(&self.add_cert_path)
                .ok_or_else(|| t().cert_path_required().to_string())?;
            let key_path =
                optional(&self.add_key_path).ok_or_else(|| t().key_path_required().to_string())?;
            (Some(cert_path), Some(key_path))
        } else {
            (None, None)
        };
        Ok(ListenerAddParams {
            id,
            bind,
            tls: self.add_tls,
            cert_path,
            key_path,
            description: optional(&self.add_description),
        })
    }

    pub fn start_delete(&mut self) {
        if self.get_selected().is_some() && self.is_localhost {
            self.mode = ListenerModalMode::Confirm;
            self.confirm_action = Some(ListenerAction::Delete);
        }
    }

    pub fn start_enable(&mut self) {
        if let Some(listener) = self.get_selected() {
            if !listener.enabled && self.is_localhost {
                self.mode = ListenerModalMode::Confirm;
                self.confirm_action = Some(ListenerAction::Enable);
            }
        }
    }

    pub fn start_disable(&mut self) {
        if let Some(listener) = self.get_selected() {
            if listener.enabled && self.is_localhost {
                self.mode = ListenerModalMode::Confirm;
                self.confirm_action = Some(ListenerAction::Disable);
            }
        }
    }

    pub fn cancel(&mut self) {
        self.mode = ListenerModalMode::List;
        self.confirm_action = None;
        self.editing = None;
    }

    /// The form's fields in Tab order: the id only for a new listener, the
    /// certificate and key only with TLS on
    fn add_fields(&self) -> Vec<AddField> {
        let mut fields = Vec::with_capacity(6);
        if self.editing.is_none() {
            fields.push(AddField::Id);
        }
        fields.extend([AddField::Bind, AddField::Tls]);
        if self.add_tls {
            fields.extend([AddField::CertPath, AddField::KeyPath]);
        }
        fields.push(AddField::Description);
        fields
    }

    pub fn next_add_field(&mut self) {
        let fields = self.add_fields();
        let at = fields.iter().position(|f| *f == self.add_field);
        self.add_field = fields[at.map_or(0, |i| (i + 1) % fields.len())];
    }

    pub fn prev_add_field(&mut self) {
        let fields = self.add_fields();
        let at = fields.iter().position(|f| *f == self.add_field);
        self.add_field = fields[at.map_or(0, |i| (i + fields.len() - 1) % fields.len())];
    }

    pub fn toggle_tls(&mut self) {
        self.add_tls = !self.add_tls;
    }

    pub fn set_listeners(&mut self, listeners: Vec<ListenerInfo>) {
        self.listeners = listeners;
        if self.selected >= self.listeners.len() {
            self.selected = self.listeners.len().saturating_sub(1);
        }
    }

    pub fn set_error(&mut self, error: String) {
        self.error = Some(error);
        self.success = None;
    }

    pub fn set_success(&mut self, msg: String) {
        self.success = Some(msg);
        self.error = None;
    }
}

/// Render the Listener management modal
pub fn render(frame: &mut Frame, area: Rect, state: &ListenerState, theme: &Theme) {
    let inner = render_modal_frame(frame, area, t().listeners_title(), theme, 70, 80);

    match state.mode {
        ListenerModalMode::List => render_list_mode(frame, inner, state, theme),
        ListenerModalMode::Add => render_add_mode(frame, inner, state, theme),
        ListenerModalMode::Confirm => render_confirm_mode(frame, inner, state, theme),
    }
}

fn render_list_mode(frame: &mut Frame, area: Rect, state: &ListenerState, theme: &Theme) {
    let chunks = Layout::vertical([
        Constraint::Length(2), // Help text
        Constraint::Min(8),    // Listeners list
        Constraint::Length(3), // The selected listener's other fields
        Constraint::Length(2), // Warning
        Constraint::Length(1), // Status/error
    ])
    .split(area);

    // Help text
    let mut help_spans = vec![
        Span::styled("[j/k]", Style::default().fg(theme.accent)),
        Span::raw(format!(" {}  ", t().key_navigate())),
    ];

    if state.is_localhost {
        help_spans.extend([
            Span::styled("[n]", Style::default().fg(theme.accent)),
            Span::raw(format!(" {}  ", t().key_new())),
            Span::styled("[Enter]", Style::default().fg(theme.accent)),
            Span::raw(format!(" {}  ", t().key_edit())),
            Span::styled("[e]", Style::default().fg(theme.accent)),
            Span::raw(format!(" {}  ", t().key_enable())),
            Span::styled("[x]", Style::default().fg(theme.accent)),
            Span::raw(format!(" {}  ", t().key_disable())),
            Span::styled("[d]", Style::default().fg(theme.accent)),
            Span::raw(format!(" {}  ", t().cmd_delete())),
        ]);
    }

    help_spans.extend([
        Span::styled("[Esc]", Style::default().fg(theme.accent)),
        Span::raw(format!(" {}", t().key_close())),
    ]);

    // Two rows: the localhost keys do not fit in one on a narrow terminal
    let help = Paragraph::new(Line::from(help_spans))
        .style(Style::default().fg(theme.muted))
        .wrap(ratatui::widgets::Wrap { trim: true });
    frame.render_widget(help, chunks[0]);

    // Listeners list
    render_listeners_list(frame, chunks[1], state, theme);

    // The selected listener's certificate, key and description
    if let Some(listener) = state.get_selected() {
        let label = Style::default().fg(theme.muted);
        let mut lines = Vec::new();
        if let Some(description) = &listener.description {
            lines.push(Line::from(vec![
                Span::styled(format!("{}: ", t().label_description()), label),
                Span::raw(description.clone()),
            ]));
        }
        for (name, path) in [
            (t().label_cert_path(), &listener.cert_path),
            (t().label_key_path(), &listener.key_path),
        ] {
            if let Some(path) = path {
                lines.push(Line::from(vec![
                    Span::styled(format!("{}: ", name), label),
                    Span::raw(path.clone()),
                ]));
            }
        }
        frame.render_widget(
            Paragraph::new(lines).style(Style::default().fg(theme.fg)),
            chunks[2],
        );
    }

    // Warning
    let warning = Paragraph::new(t().restart_needed()).style(Style::default().fg(theme.warning));
    frame.render_widget(warning, chunks[3]);

    // Status/error line
    render_status(frame, chunks[4], state, theme);
}

fn render_listeners_list(frame: &mut Frame, area: Rect, state: &ListenerState, theme: &Theme) {
    let block = Block::default()
        .title(format!(" {} ", t().listeners_title()))
        .title_style(Style::default().fg(theme.fg))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.accent));

    let inner = block.inner(area);
    frame.render_widget(block, area);

    if state.loading {
        let loading = Paragraph::new(t().loading()).style(Style::default().fg(theme.muted));
        frame.render_widget(loading, inner);
        return;
    }

    if state.listeners.is_empty() {
        let empty = Paragraph::new(t().no_listeners()).style(Style::default().fg(theme.muted));
        frame.render_widget(empty, inner);
        return;
    }

    // Header
    let header_chunks = Layout::vertical([Constraint::Length(1), Constraint::Min(1)]).split(inner);

    let header = Paragraph::new(Line::from(vec![
        Span::styled(format!("{:<14}", "ID"), Style::default().fg(theme.muted)),
        Span::raw("  "),
        Span::styled(
            format!("{:<22}", t().label_bind()),
            Style::default().fg(theme.muted),
        ),
        Span::raw("  "),
        Span::styled(format!("{:<5}", "TLS"), Style::default().fg(theme.muted)),
        Span::raw("  "),
        Span::styled(t().label_status(), Style::default().fg(theme.muted)),
    ]));
    frame.render_widget(header, header_chunks[0]);

    // List items
    let items: Vec<ListItem> = state
        .listeners
        .iter()
        .enumerate()
        .map(|(i, listener)| {
            let is_selected = i == state.selected;
            let status = if listener.enabled {
                t().status_active()
            } else {
                t().status_disabled()
            };
            let status_color = if listener.enabled {
                theme.success
            } else {
                theme.error
            };
            let tls_str = if listener.tls { t().yes() } else { t().no() };

            let line = Line::from(vec![
                Span::raw(format!("{:<14}", truncate(&listener.id, 14))),
                Span::raw("  "),
                Span::raw(format!("{:<22}", truncate(&listener.bind, 22))),
                Span::raw("  "),
                Span::raw(format!("{:<5}", tls_str)),
                Span::raw("  "),
                Span::styled(status, Style::default().fg(status_color)),
            ]);

            let style = if is_selected {
                Style::default().fg(theme.bg).bg(theme.accent)
            } else {
                Style::default().fg(theme.fg)
            };

            ListItem::new(marked(is_selected, line)).style(style)
        })
        .collect();

    let list = List::new(items);
    frame.render_widget(list, header_chunks[1]);
}

/// One bordered text field of the add form
fn render_text_field(
    frame: &mut Frame,
    area: Rect,
    title: &str,
    input: &TextInput,
    focused: bool,
    theme: &Theme,
) {
    let border = if focused { theme.accent } else { theme.muted };
    let block = Block::default()
        .title(format!(" {} ", title))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(border));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    input.render(frame, inner, Style::default().fg(theme.fg), focused);
}

fn render_add_mode(frame: &mut Frame, area: Rect, state: &ListenerState, theme: &Theme) {
    let fields = state.add_fields();
    let mut constraints = vec![Constraint::Length(2)]; // Instructions
    constraints.extend(fields.iter().map(|_| Constraint::Length(3)));
    constraints.extend([
        Constraint::Length(2), // Buttons
        Constraint::Min(0),    // Spacer
        Constraint::Length(1), // Status
    ]);
    let chunks = Layout::vertical(constraints).split(area);

    // Instructions: replacing names the listener
    let instructions = match &state.editing {
        Some(listener) => t().edit_listener_details(&listener.id),
        None => t().enter_listener_details().to_string(),
    };
    frame.render_widget(
        Paragraph::new(instructions).style(Style::default().fg(theme.fg)),
        chunks[0],
    );

    for (field, chunk) in fields.iter().zip(chunks[1..].iter()) {
        let focused = state.add_field == *field;
        match field {
            AddField::Id => render_text_field(frame, *chunk, "ID", &state.add_id, focused, theme),
            AddField::Bind => render_text_field(
                frame,
                *chunk,
                t().label_bind_address(),
                &state.add_bind,
                focused,
                theme,
            ),
            AddField::CertPath => render_text_field(
                frame,
                *chunk,
                t().label_cert_path(),
                &state.add_cert_path,
                focused,
                theme,
            ),
            AddField::KeyPath => render_text_field(
                frame,
                *chunk,
                t().label_key_path(),
                &state.add_key_path,
                focused,
                theme,
            ),
            AddField::Description => render_text_field(
                frame,
                *chunk,
                t().label_description(),
                &state.add_description,
                focused,
                theme,
            ),
            AddField::Tls => {
                let border = if focused { theme.accent } else { theme.muted };
                let tls_block = Block::default()
                    .title(" TLS ")
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(border));
                let tls_inner = tls_block.inner(*chunk);
                frame.render_widget(tls_block, *chunk);
                let tls_text = if state.add_tls {
                    t().checkbox_enabled()
                } else {
                    t().checkbox_disabled()
                };
                let tls_hint = if focused {
                    format!(" {}", t().space_to_toggle())
                } else {
                    String::new()
                };
                frame.render_widget(
                    Paragraph::new(format!("{}{}", tls_text, tls_hint)),
                    tls_inner,
                );
            }
        }
    }

    let buttons_at = 1 + fields.len();
    let buttons = Paragraph::new(Line::from(vec![
        Span::styled("[Enter]", Style::default().fg(theme.accent)),
        Span::raw(format!(
            " {}  ",
            if state.editing.is_some() {
                t().key_save()
            } else {
                t().key_create()
            }
        )),
        Span::styled("[Tab]", Style::default().fg(theme.accent)),
        Span::raw(format!(" {}  ", t().key_next_field())),
        Span::styled("[Esc]", Style::default().fg(theme.accent)),
        Span::raw(format!(" {}", t().key_cancel())),
    ]))
    .style(Style::default().fg(theme.muted));
    frame.render_widget(buttons, chunks[buttons_at]);

    // Status
    render_status(frame, chunks[buttons_at + 2], state, theme);
}

fn render_confirm_mode(frame: &mut Frame, area: Rect, state: &ListenerState, theme: &Theme) {
    let chunks = Layout::vertical([
        Constraint::Length(3), // Message
        Constraint::Length(2), // Buttons
        Constraint::Min(1),    // Spacer
    ])
    .split(area);

    let listener_id = state.get_selected().map(|l| l.id.as_str()).unwrap_or("?");
    let text = match state.confirm_action {
        Some(ListenerAction::Delete) => t().confirm_delete_listener(listener_id),
        Some(ListenerAction::Enable) => t().confirm_enable_listener(listener_id),
        Some(ListenerAction::Disable) => t().confirm_disable_listener(listener_id),
        None => String::new(),
    };

    let message = Paragraph::new(text)
        .style(Style::default().fg(theme.warning))
        .wrap(ratatui::widgets::Wrap { trim: true });
    frame.render_widget(message, chunks[0]);

    let buttons = Paragraph::new(Line::from(vec![
        Span::styled("[y]", Style::default().fg(theme.error)),
        Span::raw(format!(" {}  ", t().yes())),
        Span::styled("[n/Esc]", Style::default().fg(theme.accent)),
        Span::raw(format!(" {}", t().no())),
    ]));
    frame.render_widget(buttons, chunks[1]);
}

fn render_status(frame: &mut Frame, area: Rect, state: &ListenerState, theme: &Theme) {
    let status = if let Some(ref err) = state.error {
        Paragraph::new(err.as_str()).style(Style::default().fg(theme.error))
    } else if let Some(ref success) = state.success {
        Paragraph::new(success.as_str()).style(Style::default().fg(theme.success))
    } else if !state.is_localhost {
        Paragraph::new(t().listener_read_only()).style(Style::default().fg(theme.warning))
    } else {
        Paragraph::new("").style(Style::default().fg(theme.muted))
    };
    frame.render_widget(status, area);
}

fn truncate(s: &str, max_len: usize) -> String {
    let char_count = s.chars().count();
    if char_count <= max_len {
        s.to_string()
    } else {
        let truncated: String = s.chars().take(max_len.saturating_sub(3)).collect();
        format!("{}...", truncated)
    }
}
