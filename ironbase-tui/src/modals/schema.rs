//! Schema editor modal - the collection's JSON Schema (`schema_set`)

use super::render_modal_frame;
use crate::i18n::t;
use crate::state::SchemaState;
use crate::theme::Theme;
use crate::widgets::text_area::plain;
use ratatui::prelude::*;
use ratatui::widgets::Paragraph;

/// Render the schema editor modal
pub fn render(frame: &mut Frame, area: Rect, state: &SchemaState, theme: &Theme) {
    let inner = render_modal_frame(
        frame,
        area,
        &t().schema_title(&state.collection),
        theme,
        70,
        60,
    );

    let chunks = Layout::vertical([
        Constraint::Length(2), // Help text
        Constraint::Min(5),    // Editor area
        Constraint::Length(2), // Status/error
    ])
    .split(inner);

    let help = Paragraph::new(Line::from(vec![
        Span::styled("[^S]", Style::default().fg(theme.accent)),
        Span::raw(format!(" {}  ", t().key_save())),
        Span::styled("[Esc]", Style::default().fg(theme.accent)),
        Span::raw(format!(" {}  ", t().key_cancel())),
        Span::styled("[Tab]", Style::default().fg(theme.muted)),
        Span::raw(format!(" {}", t().key_indent())),
    ]))
    .style(Style::default().fg(theme.muted));
    frame.render_widget(help, chunks[0]);

    state.editor.render(
        frame,
        chunks[1],
        Style::default().bg(theme.bg),
        Some(Style::default().fg(theme.muted)),
        &plain(Style::default().fg(theme.fg)),
        true,
    );

    let status = if let Some(ref err) = state.error {
        Line::from(vec![
            Span::styled(
                format!("{}: ", t().label_error()),
                Style::default().fg(theme.error),
            ),
            Span::styled(err.clone(), Style::default().fg(theme.error)),
        ])
    } else if let Some(ref notice) = state.notice {
        Line::from(Span::styled(
            notice.clone(),
            Style::default().fg(theme.warning),
        ))
    } else {
        Line::from(Span::styled(
            t().schema_hint(),
            Style::default().fg(theme.muted),
        ))
    };
    frame.render_widget(Paragraph::new(status), chunks[2]);
}
