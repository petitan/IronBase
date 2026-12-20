//! Connection modal: the server URL, API key (masked) and TLS check of an
//! HTTP connection, for this session

use super::render_modal_frame_rows;
use crate::i18n::t;
use crate::state::{ConnectField, ConnectState};
use crate::theme::Theme;
use ratatui::prelude::*;
use ratatui::widgets::{Paragraph, Wrap};

/// Render the connection modal
pub fn render(frame: &mut Frame, area: Rect, state: &ConnectState, theme: &Theme) {
    let inner = render_modal_frame_rows(frame, area, t().connect_title(), theme, 70, 14);

    let chunks = Layout::vertical([
        Constraint::Length(2), // Help
        Constraint::Length(1), // URL
        Constraint::Length(1), // API key
        Constraint::Length(2), // TLS check
        Constraint::Min(1),    // Error / hint
    ])
    .split(inner);

    let help = Paragraph::new(Line::from(vec![
        Span::styled("[Tab]", Style::default().fg(theme.accent)),
        Span::raw(format!(" {}  ", t().key_switch_field())),
        Span::styled("[Enter]", Style::default().fg(theme.accent)),
        Span::raw(format!(" {}  ", t().key_connect())),
        Span::styled("[Esc]", Style::default().fg(theme.accent)),
        Span::raw(format!(" {}", t().key_close())),
    ]))
    .style(Style::default().fg(theme.muted));
    frame.render_widget(help, chunks[0]);

    let label_style = |field: ConnectField| {
        if state.focus == field {
            Style::default().fg(theme.accent)
        } else {
            Style::default().fg(theme.muted)
        }
    };
    let input_style = Style::default().fg(theme.fg);

    state.url.render_labeled(
        frame,
        chunks[1],
        Span::styled(
            format!(" {}: ", t().label_server()),
            label_style(ConnectField::Url),
        ),
        input_style,
        state.focus == ConnectField::Url,
    );

    let key_label = Span::styled(
        format!(" {}: ", t().label_api_key()),
        label_style(ConnectField::ApiKey),
    );
    let [label_area, key_area] = Layout::horizontal([
        Constraint::Length(key_label.width() as u16),
        Constraint::Min(1),
    ])
    .areas(chunks[2]);
    frame.render_widget(Paragraph::new(key_label), label_area);
    state.api_key.render_masked(
        frame,
        key_area,
        input_style,
        state.focus == ConnectField::ApiKey,
    );

    let checkbox = if state.insecure { "[X]" } else { "[ ]" };
    let insecure_line = Line::from(vec![
        Span::styled(
            format!(" {}: ", t().label_insecure()),
            label_style(ConnectField::Insecure),
        ),
        Span::styled(checkbox, label_style(ConnectField::Insecure)),
        Span::styled(
            format!(" [Space] {}", t().key_toggle()),
            Style::default().fg(theme.muted),
        ),
    ]);
    frame.render_widget(Paragraph::new(insecure_line), chunks[3]);

    let status = if let Some(err) = &state.error {
        Line::from(vec![
            Span::styled(
                format!(" {}: ", t().label_error()),
                Style::default().fg(theme.error),
            ),
            Span::styled(err.clone(), Style::default().fg(theme.error)),
        ])
    } else {
        Line::from(Span::styled(
            format!(" {}", t().connect_hint()),
            Style::default().fg(theme.muted),
        ))
    };
    frame.render_widget(Paragraph::new(status).wrap(Wrap { trim: false }), chunks[4]);
}
