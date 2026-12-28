//! Fuzzy search modal (`fuzzy_search`)

use super::fulltext::{format_doc_preview, snippet_parts};
use super::render_modal_frame;
use crate::i18n::t;
use crate::state::index::FUZZY_ALGORITHMS;
use crate::state::{FuzzyFocus, FuzzyState};
use crate::theme::Theme;
use crate::widgets::marked;
use ratatui::prelude::*;
use ratatui::widgets::{Block, Borders, List, ListItem, Paragraph, Wrap};

/// Render the fuzzy search modal
pub fn render(frame: &mut Frame, area: Rect, state: &FuzzyState, theme: &Theme) {
    let inner = render_modal_frame(frame, area, t().fuzzy_title(), theme, 70, 80);
    let chunks = Layout::vertical([
        Constraint::Length(2), // Help text
        Constraint::Length(3), // Field (index) selector
        Constraint::Length(1), // Algorithm, highlight
        Constraint::Length(1), // Threshold
        Constraint::Length(3), // Search input
        Constraint::Min(5),    // Results
        Constraint::Length(1), // Status
    ])
    .split(inner);

    render_help(frame, chunks[0], theme);
    render_field_selector(frame, chunks[1], state, theme);
    render_options(frame, chunks[2], state, theme);
    render_threshold(frame, chunks[3], state, theme);
    render_search_input(frame, chunks[4], state, theme);
    render_results(frame, chunks[5], state, theme);
    render_status(frame, chunks[6], state, theme);
}

fn render_help(frame: &mut Frame, area: Rect, theme: &Theme) {
    let key = |k: &'static str| Span::styled(k, Style::default().fg(theme.accent));
    let mut spans = Vec::new();
    for (k, label) in [
        ("Enter", t().key_search()),
        ("Tab", t().key_switch_field()),
        ("^G", t().label_algorithm()),
        ("^T", t().key_highlight()),
        ("^N", t().label_threshold()),
        ("↑/↓", t().key_navigate()),
        ("Esc", t().key_close()),
    ] {
        spans.push(key(k));
        spans.push(Span::raw(format!(" {label}  ")));
    }
    frame.render_widget(
        Paragraph::new(Line::from(spans))
            .style(Style::default().fg(theme.muted))
            .wrap(Wrap { trim: true }),
        area,
    );
}

fn render_field_selector(frame: &mut Frame, area: Rect, state: &FuzzyState, theme: &Theme) {
    let block = Block::default()
        .title(format!(" {} ", t().label_field()))
        .title_style(Style::default().fg(theme.fg))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.muted));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let fields: Vec<Span> = state
        .indexes
        .iter()
        .enumerate()
        .map(|(i, index)| {
            if i == state.selected_index {
                Span::styled(
                    format!(" [{}] ", index.field),
                    Style::default().fg(theme.bg).bg(theme.accent),
                )
            } else {
                Span::styled(format!(" {} ", index.field), Style::default().fg(theme.fg))
            }
        })
        .collect();
    frame.render_widget(Paragraph::new(Line::from(fields)), inner);
}

/// The algorithm the next search sends (or the index's own) and highlighting
fn render_options(frame: &mut Frame, area: Rect, state: &FuzzyState, theme: &Theme) {
    let muted = Style::default().fg(theme.muted);
    let value = Style::default().fg(theme.fg);
    let algorithm = match state.algorithm {
        Some(i) => FUZZY_ALGORITHMS[i].to_string(),
        None => state
            .index()
            .map(|index| t().fuzzy_index_default(&index.algorithm, index.threshold))
            .unwrap_or_default(),
    };
    let mark = if state.highlight { "[x]" } else { "[ ]" };
    let line = Line::from(vec![
        Span::styled(format!("{}: ", t().label_algorithm()), muted),
        Span::styled(algorithm, value),
        Span::styled(format!("   {mark} {}", t().key_highlight()), value),
    ]);
    frame.render_widget(Paragraph::new(line), area);
}

fn render_threshold(frame: &mut Frame, area: Rect, state: &FuzzyState, theme: &Theme) {
    let focused = state.focus == FuzzyFocus::Threshold;
    let label_style = if focused {
        Style::default().fg(theme.accent).bold()
    } else {
        Style::default().fg(theme.muted)
    };
    let label = Span::styled(format!("{}: ", t().label_threshold()), label_style);
    let [label_area, input_area] =
        Layout::horizontal([Constraint::Length(label.width() as u16), Constraint::Min(1)])
            .areas(area);
    frame.render_widget(Paragraph::new(label), label_area);
    let placeholder = state
        .index()
        .map(|index| t().fuzzy_index_default(&index.algorithm, index.threshold))
        .unwrap_or_default();
    state.threshold.render_with_placeholder(
        frame,
        input_area,
        Style::default().fg(theme.fg),
        Span::styled(placeholder, Style::default().fg(theme.muted)),
        focused,
    );
}

fn render_search_input(frame: &mut Frame, area: Rect, state: &FuzzyState, theme: &Theme) {
    let focused = state.focus == FuzzyFocus::Query;
    let border = if focused { theme.accent } else { theme.muted };
    let block = Block::default()
        .title(format!(" {} ", t().key_search()))
        .title_style(Style::default().fg(theme.fg))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(border));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    state.query.render_with_placeholder(
        frame,
        inner,
        Style::default().fg(theme.fg),
        Span::styled(t().type_search_text(), Style::default().fg(theme.muted)),
        focused,
    );
}

fn render_results(frame: &mut Frame, area: Rect, state: &FuzzyState, theme: &Theme) {
    let block = Block::default()
        .title(t().results_title(state.results.len(), state.may_have_more()))
        .title_style(Style::default().fg(theme.fg))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.muted));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if state.loading {
        frame.render_widget(
            Paragraph::new(t().searching())
                .style(Style::default().fg(theme.accent))
                .alignment(Alignment::Center),
            inner,
        );
        return;
    }
    if state.results.is_empty() {
        let msg = if state.query.is_empty() {
            ""
        } else {
            t().no_matches()
        };
        frame.render_widget(
            Paragraph::new(msg)
                .style(Style::default().fg(theme.muted))
                .alignment(Alignment::Center),
            inner,
        );
        return;
    }

    let mark = Style::default().add_modifier(Modifier::BOLD | Modifier::UNDERLINED);
    let items: Vec<ListItem> = state
        .results
        .iter()
        .enumerate()
        .take(inner.height as usize)
        .map(|(idx, hit)| {
            let is_selected = idx == state.selected_result;
            let style = if is_selected {
                Style::default().fg(theme.bg).bg(theme.accent)
            } else {
                Style::default().fg(theme.fg)
            };
            // The matched value (marked with highlighting), then the document
            let mut line = Line::from(format!("{:.2}  ", hit.score));
            match hit.highlight {
                Some(ref highlight) => {
                    for (text, marked) in snippet_parts(highlight) {
                        line.push_span(if marked {
                            Span::styled(text, mark)
                        } else {
                            Span::raw(text)
                        });
                    }
                }
                None => line.push_span(Span::raw(hit.matched_value.clone())),
            }
            line.push_span(Span::raw(format!(
                "  {}",
                format_doc_preview(&hit.document, 40)
            )));
            ListItem::new(marked(is_selected, line)).style(style)
        })
        .collect();
    frame.render_widget(List::new(items), inner);
}

fn render_status(frame: &mut Frame, area: Rect, state: &FuzzyState, theme: &Theme) {
    let line = match state.error {
        Some(ref err) => Line::from(Span::styled(
            format!("{}: {err}", t().label_error()),
            Style::default().fg(theme.error),
        )),
        None => Line::from(Span::styled(
            t().collection_label(&state.collection),
            Style::default().fg(theme.muted),
        )),
    };
    frame.render_widget(Paragraph::new(line), area);
}
