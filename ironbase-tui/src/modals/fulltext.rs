//! Fulltext search modal

use super::render_modal_frame;
use crate::app::FulltextState;
use crate::i18n::t;
use crate::state::fulltext::{FulltextFocus, FulltextScope};
use crate::theme::Theme;
use crate::widgets::marked;
use ironbase_mcp_types::responses::{FulltextAnalyzeResponse, FulltextHit, MatchScope};
use ratatui::prelude::*;
use ratatui::widgets::{Block, Borders, List, ListItem, Paragraph, Wrap};

/// Render the fulltext search modal
pub fn render(frame: &mut Frame, area: Rect, state: &FulltextState, theme: &Theme) {
    let inner = render_modal_frame(frame, area, t().fulltext_title(), theme, 70, 80);

    // Split into sections
    let chunks = Layout::vertical([
        Constraint::Length(3), // Help text
        Constraint::Length(3), // Field selector
        Constraint::Length(1), // Options
        Constraint::Length(1), // Minimum score
        Constraint::Length(3), // Search input
        Constraint::Min(5),    // Results
        Constraint::Length(1), // Status
    ])
    .split(inner);

    // Help text
    render_help(frame, chunks[0], theme);

    // Field selector
    render_field_selector(frame, chunks[1], state, theme);

    // Options
    render_options(frame, chunks[2], state, theme);
    render_min_score(frame, chunks[3], state, theme);

    // Search input
    render_search_input(frame, chunks[4], state, theme);

    // Results, or the analysis of the query
    match state.analysis {
        Some(ref analysis) => render_analysis(frame, chunks[5], state, analysis, theme),
        None => render_results(frame, chunks[5], state, theme),
    }

    // Status
    render_status(frame, chunks[6], state, theme);
}

fn render_help(frame: &mut Frame, area: Rect, theme: &Theme) {
    let key = |k: &'static str| Span::styled(k, Style::default().fg(theme.accent));
    let mut spans = Vec::new();
    for (k, label) in [
        ("Enter", t().key_search()),
        ("Tab", t().key_switch_field()),
        ("^F", t().fulltext_all_fields()),
        ("^O", t().key_match_mode()),
        ("^G", t().key_match_scope()),
        ("^T", t().key_highlight()),
        ("^N", t().key_min_score()),
        ("^R", t().key_analyze()),
        ("↑/↓", t().key_navigate()),
        ("Esc", t().key_close()),
    ] {
        spans.push(key(k));
        spans.push(Span::raw(format!(" {label}  ")));
    }
    let help = Paragraph::new(Line::from(spans))
        .style(Style::default().fg(theme.muted))
        .wrap(Wrap { trim: true });
    frame.render_widget(help, area);
}

/// Mode, the AND search's scope and highlighting, as the next search sends them
fn render_options(frame: &mut Frame, area: Rect, state: &FulltextState, theme: &Theme) {
    let muted = Style::default().fg(theme.muted);
    let value = Style::default().fg(theme.fg);
    let mode = if state.and_mode {
        t().fulltext_mode_and()
    } else {
        t().fulltext_mode_or()
    };
    let mut spans = vec![
        Span::styled(format!("{}: ", t().label_mode()), muted),
        Span::styled(mode, value),
    ];
    if state.and_mode {
        let scope = if state.chunk_scope {
            t().fulltext_scope_chunk()
        } else {
            t().fulltext_scope_document()
        };
        spans.push(Span::styled(format!(", {scope}"), value));
    }
    let mark = if state.highlight { "[x]" } else { "[ ]" };
    spans.push(Span::styled(
        format!("   {mark} {}", t().key_highlight()),
        value,
    ));
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn render_min_score(frame: &mut Frame, area: Rect, state: &FulltextState, theme: &Theme) {
    let focused = state.focus == FulltextFocus::MinScore;
    let label_style = if focused {
        Style::default().fg(theme.accent).bold()
    } else {
        Style::default().fg(theme.muted)
    };
    let label = Span::styled(format!("{}: ", t().label_min_score()), label_style);
    let [label_area, input_area] =
        Layout::horizontal([Constraint::Length(label.width() as u16), Constraint::Min(1)])
            .areas(area);
    frame.render_widget(Paragraph::new(label), label_area);
    state.min_score.render_with_placeholder(
        frame,
        input_area,
        Style::default().fg(theme.fg),
        Span::styled(t().no_min_score(), Style::default().fg(theme.muted)),
        focused,
    );
}

fn render_field_selector(frame: &mut Frame, area: Rect, state: &FulltextState, theme: &Theme) {
    let block = Block::default()
        .title(format!(" {} ", t().label_field()))
        .title_style(Style::default().fg(theme.fg))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.muted));

    let inner = block.inner(area);
    frame.render_widget(block, area);

    if state.indexed_fields.is_empty() {
        let msg = Paragraph::new(t().no_fulltext_index()).style(Style::default().fg(theme.error));
        frame.render_widget(msg, inner);
    } else {
        let fields: Vec<Span> = state
            .indexed_fields
            .iter()
            .enumerate()
            .map(|(i, f)| {
                if state.all_fields || i == state.selected_field_idx {
                    Span::styled(
                        format!(" [{}] ", f),
                        Style::default().fg(theme.bg).bg(theme.accent),
                    )
                } else {
                    Span::styled(format!(" {} ", f), Style::default().fg(theme.fg))
                }
            })
            .collect();

        let line = Line::from(fields);
        let p = Paragraph::new(line);
        frame.render_widget(p, inner);
    }
}

fn render_search_input(frame: &mut Frame, area: Rect, state: &FulltextState, theme: &Theme) {
    let focused = state.focus == FulltextFocus::Query;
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

fn render_results(frame: &mut Frame, area: Rect, state: &FulltextState, theme: &Theme) {
    // A full page may not be every match: "50+"
    let block = Block::default()
        .title(t().results_title(state.results.len(), state.may_have_more()))
        .title_style(Style::default().fg(theme.fg))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.muted));

    let inner = block.inner(area);
    frame.render_widget(block, area);

    if state.loading {
        let loading = Paragraph::new(t().searching())
            .style(Style::default().fg(theme.accent))
            .alignment(Alignment::Center);
        frame.render_widget(loading, inner);
        return;
    }

    if state.results.is_empty() {
        let msg = if state.query.is_empty() {
            ""
        } else {
            t().no_matches()
        };
        let empty = Paragraph::new(msg)
            .style(Style::default().fg(theme.muted))
            .alignment(Alignment::Center);
        frame.render_widget(empty, inner);
        return;
    }

    let visible_height = inner.height as usize;
    let items: Vec<ListItem> = state
        .results
        .iter()
        .enumerate()
        .take(visible_height)
        .map(|(idx, result)| {
            let is_selected = idx == state.selected_result;
            let style = if is_selected {
                Style::default().fg(theme.bg).bg(theme.accent)
            } else {
                Style::default().fg(theme.fg)
            };

            let mut line = Line::from(format!("{:.2}  ", result.score));
            match first_snippet(result) {
                Some((field, snippet)) => {
                    line.push_span(Span::raw(format!("{field}: ")));
                    let mark = Style::default().add_modifier(Modifier::BOLD | Modifier::UNDERLINED);
                    for (text, marked) in snippet_parts(snippet) {
                        line.push_span(if marked {
                            Span::styled(text, mark)
                        } else {
                            Span::raw(text)
                        });
                    }
                }
                None => line.push_span(Span::raw(format_doc_preview(&result.document, 60))),
            }
            ListItem::new(marked(is_selected, line)).style(style)
        })
        .collect();

    let list = List::new(items);
    frame.render_widget(list, inner);
}

/// The hit's first snippet and its field, when it has one
fn first_snippet(hit: &FulltextHit) -> Option<(&str, &str)> {
    hit.highlights.iter().flatten().find_map(|highlight| {
        highlight
            .snippets
            .first()
            .map(|snippet| (highlight.field.as_str(), snippet.as_str()))
    })
}

/// A snippet split at the server's `<mark>`…`</mark>` tags: the parts in
/// order, each with whether it is a matched term; line breaks become spaces
pub(super) fn snippet_parts(snippet: &str) -> Vec<(String, bool)> {
    let flat = snippet.replace(['\n', '\r'], " ");
    let mut parts = Vec::new();
    let mut rest = flat.as_str();
    while let Some(start) = rest.find("<mark>") {
        if start > 0 {
            parts.push((rest[..start].to_string(), false));
        }
        let after = &rest[start + "<mark>".len()..];
        match after.find("</mark>") {
            Some(end) => {
                parts.push((after[..end].to_string(), true));
                rest = &after[end + "</mark>".len()..];
            }
            // An unclosed tag: the rest is the term
            None => {
                parts.push((after.to_string(), true));
                rest = "";
            }
        }
    }
    if !rest.is_empty() {
        parts.push((rest.to_string(), false));
    }
    parts
}

/// The query's words as the selected field's index tokenizes them
fn render_analysis(
    frame: &mut Frame,
    area: Rect,
    state: &FulltextState,
    analysis: &FulltextAnalyzeResponse,
    theme: &Theme,
) {
    let block = Block::default()
        .title(t().analysis_title(&state.field))
        .title_style(Style::default().fg(theme.fg))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.muted));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let muted = Style::default().fg(theme.muted);
    let value = Style::default().fg(theme.fg);
    let mut lines = vec![
        Line::from(vec![
            Span::styled(format!("{}: ", t().label_tokens()), muted),
            Span::styled(analysis.final_tokens.join(" "), value.bold()),
        ]),
        Line::from(Span::styled(
            t().analysis_settings(
                &analysis.language,
                analysis.accent_folding,
                analysis.min_word_length,
            ),
            muted,
        )),
    ];
    if !analysis.stop_words_removed.is_empty() {
        lines.push(Line::from(vec![
            Span::styled(format!("{}: ", t().label_stop_words_removed()), muted),
            Span::styled(analysis.stop_words_removed.join(", "), value),
        ]));
    }
    lines.push(Line::default());
    for token in &analysis.tokens {
        let mut spans = vec![Span::styled(
            format!("{} → {}", token.original, token.stemmed),
            if token.kept { value } else { muted },
        )];
        if let Some(ref reason) = token.filtered_reason {
            spans.push(Span::styled(format!("  ({reason})"), muted));
        }
        lines.push(Line::from(spans));
    }
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}

/// BUG FIX: Use char count instead of byte length for UTF-8 safety
pub(super) fn format_doc_preview(
    doc: &serde_json::Map<String, serde_json::Value>,
    max_len: usize,
) -> String {
    // Skip _id and other `_`-prefixed fields, show the first few document fields
    let preview = doc
        .iter()
        .filter(|(k, _)| !k.starts_with('_'))
        .take(3)
        .map(|(k, v)| {
            let val_str = match v {
                serde_json::Value::String(s) => {
                    // UTF-8 safe truncation
                    if s.chars().count() > 30 {
                        let truncated: String = s.chars().take(30).collect();
                        format!("\"{}...\"", truncated)
                    } else {
                        format!("\"{}\"", s)
                    }
                }
                _ => v.to_string(),
            };
            format!("{}: {}", k, val_str)
        })
        .collect::<Vec<String>>()
        .join(", ");

    // UTF-8 safe truncation
    if preview.chars().count() > max_len {
        let truncated: String = preview.chars().take(max_len).collect();
        format!("{}...", truncated)
    } else {
        preview
    }
}

fn render_status(frame: &mut Frame, area: Rect, state: &FulltextState, theme: &Theme) {
    let text = if let Some(ref err) = state.error {
        Line::from(vec![
            Span::styled(
                format!("{}: ", t().label_error()),
                Style::default().fg(theme.error),
            ),
            Span::styled(err.clone(), Style::default().fg(theme.error)),
        ])
    } else {
        let mut status = t().collection_label(&state.collection);
        if let Some(FulltextScope {
            match_scope,
            qualified,
        }) = state.scope
        {
            let scope = match match_scope {
                MatchScope::Document => t().fulltext_scope_document(),
                MatchScope::Chunk => t().fulltext_scope_chunk(),
            };
            status.push_str(&format!(" · {scope}"));
            if let Some(count) = qualified {
                status.push_str(&format!(" · {}", t().qualified_documents(count)));
            }
        }
        Line::from(vec![Span::styled(status, Style::default().fg(theme.muted))])
    };

    let status = Paragraph::new(text);
    frame.render_widget(status, area);
}

#[cfg(test)]
mod tests {
    use super::snippet_parts;

    #[test]
    fn test_snippet_parts_split_at_the_marks() {
        let part = |text: &str, marked: bool| (text.to_string(), marked);
        assert_eq!(
            snippet_parts("<mark>Rust</mark> is <mark>safe</mark>\nto use"),
            [
                part("Rust", true),
                part(" is ", false),
                part("safe", true),
                part(" to use", false)
            ]
        );
        assert_eq!(snippet_parts("no match"), [part("no match", false)]);
        assert_eq!(
            snippet_parts("...a <mark>term"),
            [part("...a ", false), part("term", true)]
        );
        assert!(snippet_parts("").is_empty());
    }
}
