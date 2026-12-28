//! Distinct values modal - the values of a field under the browser's filter (`distinct`)

use super::render_modal_frame;
use crate::i18n::t;
use crate::state::DistinctState;
use crate::theme::Theme;
use crate::widgets::marked;
use ratatui::prelude::*;
use ratatui::widgets::{Block, Borders, List, ListItem, Paragraph};

/// Render the distinct values modal
pub fn render(frame: &mut Frame, area: Rect, state: &DistinctState, theme: &Theme) {
    let inner = render_modal_frame(
        frame,
        area,
        &t().distinct_title(&state.collection),
        theme,
        70,
        80,
    );

    let chunks = Layout::vertical([
        Constraint::Length(2), // Help text
        Constraint::Length(1), // Field
        Constraint::Length(1), // Filter
        Constraint::Min(3),    // Values
        Constraint::Length(1), // Status
    ])
    .split(inner);

    let help = Paragraph::new(Line::from(vec![
        Span::styled("[Enter]", Style::default().fg(theme.accent)),
        Span::raw(format!(" {}  ", t().key_run())),
        Span::styled("[↑/↓]", Style::default().fg(theme.accent)),
        Span::raw(format!(" {}  ", t().key_navigate())),
        Span::styled("[Esc]", Style::default().fg(theme.accent)),
        Span::raw(format!(" {}", t().key_close())),
    ]))
    .style(Style::default().fg(theme.muted));
    frame.render_widget(help, chunks[0]);

    let label = Span::styled(
        format!("{}: ", t().label_field()),
        Style::default().fg(theme.accent),
    );
    state
        .field
        .render_labeled(frame, chunks[1], label, Style::default().fg(theme.fg), true);

    let filter = match &state.filter {
        Some(filter) => t().distinct_filter(&filter.to_string()),
        None => t().distinct_no_filter().to_string(),
    };
    frame.render_widget(
        Paragraph::new(filter).style(Style::default().fg(theme.muted)),
        chunks[2],
    );

    render_values(frame, chunks[3], state, theme);

    let status = if let Some(ref err) = state.error {
        Line::from(vec![
            Span::styled(
                format!("{}: ", t().label_error()),
                Style::default().fg(theme.error),
            ),
            Span::styled(err.clone(), Style::default().fg(theme.error)),
        ])
    } else {
        Line::from(Span::styled(
            t().distinct_hint(),
            Style::default().fg(theme.muted),
        ))
    };
    frame.render_widget(Paragraph::new(status), chunks[4]);
}

fn render_values(frame: &mut Frame, area: Rect, state: &DistinctState, theme: &Theme) {
    let count = state.values.as_ref().map_or(0, Vec::len);
    let block = Block::default()
        .title(t().results_title(count, state.more))
        .title_style(Style::default().fg(theme.fg))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.muted));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let Some(values) = &state.values else {
        return;
    };
    if values.is_empty() {
        frame.render_widget(
            Paragraph::new(t().no_matches())
                .style(Style::default().fg(theme.muted))
                .alignment(Alignment::Center),
            inner,
        );
        return;
    }

    // The selected value stays visible
    let height = inner.height as usize;
    let start = (state.selected + 1).saturating_sub(height);
    let items: Vec<ListItem> = values
        .iter()
        .enumerate()
        .skip(start)
        .take(height)
        .map(|(idx, value)| {
            let is_selected = idx == state.selected;
            let style = if is_selected {
                Style::default().fg(theme.bg).bg(theme.accent)
            } else {
                Style::default().fg(theme.fg)
            };
            ListItem::new(marked(is_selected, value.to_string())).style(style)
        })
        .collect();
    frame.render_widget(List::new(items), inner);
}
