//! MCP browser modal: the server's resources and prompts; read a resource,
//! get a prompt (with its arguments), scroll and copy the text

use super::render_modal_frame;
use crate::i18n::t;
use crate::state::mcp::{McpBrowserState, McpTab, McpView};
use crate::theme::Theme;
use crate::widgets::{marked, truncate_width};
use ratatui::prelude::*;
use ratatui::widgets::{Block, Borders, List, ListItem, Paragraph, Tabs, Wrap};
use unicode_width::UnicodeWidthStr;

/// Render the MCP browser modal
pub fn render(frame: &mut Frame, area: Rect, state: &McpBrowserState, theme: &Theme) {
    let inner = render_modal_frame(frame, area, t().mcp_browser_title(), theme, 80, 80);

    let chunks = Layout::vertical([
        Constraint::Length(2), // Tabs
        Constraint::Length(2), // Help text (wraps)
        Constraint::Min(4),    // List / arguments / content
        Constraint::Length(2), // Status/error
    ])
    .split(inner);

    render_tabs(frame, chunks[0], state, theme);
    render_help(frame, chunks[1], state, theme);
    match state.view {
        McpView::List => render_list(frame, chunks[2], state, theme),
        McpView::Arguments => render_arguments(frame, chunks[2], state, theme),
        McpView::Content => render_content(frame, chunks[2], state, theme),
    }
    render_status(frame, chunks[3], state, theme);
}

fn render_tabs(frame: &mut Frame, area: Rect, state: &McpBrowserState, theme: &Theme) {
    let titles = vec![
        format!("{} ({})", t().tab_resources(), state.resources.len()),
        format!("{} ({})", t().tab_prompts(), state.prompts.len()),
    ];
    let selected = match state.tab {
        McpTab::Resources => 0,
        McpTab::Prompts => 1,
    };
    let tabs = Tabs::new(titles)
        .block(Block::default().borders(Borders::BOTTOM))
        .select(selected)
        .style(Style::default().fg(theme.muted))
        .highlight_style(
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        );
    frame.render_widget(tabs, area);
}

fn key<'a>(key: &'a str, label: &str, theme: &Theme) -> [Span<'a>; 2] {
    [
        Span::styled(key, Style::default().fg(theme.accent)),
        Span::raw(format!(" {label}  ")),
    ]
}

fn render_help(frame: &mut Frame, area: Rect, state: &McpBrowserState, theme: &Theme) {
    let m = t();
    let keys = match state.view {
        McpView::List => vec![
            key("[Tab]", m.key_tabs(), theme),
            key("[j/k]", m.key_navigate(), theme),
            key("[Enter]", m.key_view(), theme),
            key("[r]", m.key_refresh(), theme),
            key("[Esc]", m.key_close(), theme),
        ],
        McpView::Arguments => vec![
            key("[Tab]", m.key_next_field(), theme),
            key("[Enter]", m.key_run(), theme),
            key("[Esc]", m.key_back(), theme),
        ],
        McpView::Content => vec![
            key("[j/k]", m.cmd_scroll(), theme),
            key("[y]", m.cmd_copy(), theme),
            key("[Esc]", m.key_back(), theme),
        ],
    };
    let spans: Vec<Span> = keys.into_iter().flatten().collect();
    let help = Paragraph::new(Line::from(spans))
        .style(Style::default().fg(theme.muted))
        .wrap(Wrap { trim: true });
    frame.render_widget(help, area);
}

fn render_list(frame: &mut Frame, area: Rect, state: &McpBrowserState, theme: &Theme) {
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.accent));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if !state.loaded {
        if state.error.is_none() {
            frame.render_widget(
                Paragraph::new(t().loading()).style(Style::default().fg(theme.muted)),
                inner,
            );
        }
        return;
    }

    // (name, detail): a resource's URI, a prompt's description
    let (rows, selected): (Vec<(&str, &str)>, usize) = match state.tab {
        McpTab::Resources => (
            state
                .resources
                .iter()
                .map(|r| (r.name.as_str(), r.uri.as_str()))
                .collect(),
            state.resource_selected,
        ),
        McpTab::Prompts => (
            state
                .prompts
                .iter()
                .map(|p| (p.name.as_str(), p.description.as_deref().unwrap_or("")))
                .collect(),
            state.prompt_selected,
        ),
    };
    if rows.is_empty() {
        let empty = match state.tab {
            McpTab::Resources => t().no_resources(),
            McpTab::Prompts => t().no_prompts(),
        };
        frame.render_widget(
            Paragraph::new(empty).style(Style::default().fg(theme.muted)),
            inner,
        );
        return;
    }

    // As wide as the longest name, at most half the row (the detail gets the rest)
    let longest = rows.iter().map(|(name, _)| name.width()).max().unwrap_or(0);
    let name_width = longest.min(inner.width as usize / 2).max(8);
    let detail_width = (inner.width as usize).saturating_sub(name_width + 4);
    // Scrolled so that the selection stays visible
    let height = inner.height as usize;
    let start = selected.saturating_sub(height.saturating_sub(1));
    let items: Vec<ListItem> = rows
        .iter()
        .enumerate()
        .skip(start)
        .take(height)
        .map(|(i, (name, detail))| {
            let is_selected = i == selected;
            let name = truncate_width(name, name_width);
            let name_style = if is_selected {
                Style::default().fg(theme.accent).bold()
            } else {
                Style::default().fg(theme.fg)
            };
            ListItem::new(marked(
                is_selected,
                vec![
                    Span::styled(format!("{name:<name_width$}"), name_style),
                    Span::raw("  "),
                    Span::styled(
                        truncate_width(detail, detail_width),
                        Style::default().fg(theme.muted),
                    ),
                ],
            ))
        })
        .collect();
    frame.render_widget(List::new(items), inner);
}

fn render_arguments(frame: &mut Frame, area: Rect, state: &McpBrowserState, theme: &Theme) {
    let Some(prompt) = state.selected_prompt() else {
        return;
    };
    let block = Block::default()
        .title(format!(" {} ", t().prompt_arguments_title(&prompt.name)))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.accent));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    // Labels in one column, as wide as the longest
    let labels: Vec<String> = prompt
        .arguments
        .iter()
        .map(|a| format!("{}{}: ", a.name, if a.required { "*" } else { "" }))
        .collect();
    let label_width = labels.iter().map(|l| l.width()).max().unwrap_or(0);
    for (i, ((argument, input), label)) in prompt
        .arguments
        .iter()
        .zip(&state.arguments)
        .zip(&labels)
        .enumerate()
    {
        if i as u16 >= inner.height {
            break;
        }
        let row = Rect::new(inner.x, inner.y + i as u16, inner.width, 1);
        let focused = i == state.argument_focus;
        let label_style = if focused {
            Style::default().fg(theme.accent).bold()
        } else {
            Style::default().fg(theme.fg)
        };
        let [label_area, input_area] =
            Layout::horizontal([Constraint::Length(label_width as u16), Constraint::Min(1)])
                .areas(row);
        frame.render_widget(
            Paragraph::new(Span::styled(label.as_str(), label_style)),
            label_area,
        );
        let placeholder = Span::styled(
            argument.description.clone().unwrap_or_default(),
            Style::default().fg(theme.muted),
        );
        input.render_with_placeholder(
            frame,
            input_area,
            Style::default().fg(theme.fg),
            placeholder,
            focused,
        );
    }
}

fn render_content(frame: &mut Frame, area: Rect, state: &McpBrowserState, theme: &Theme) {
    let block = Block::default()
        .title(format!(" {} ", state.content_title))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.accent));
    frame.render_widget(
        Paragraph::new(state.content.as_str())
            .block(block)
            .style(Style::default().fg(theme.fg))
            .wrap(Wrap { trim: false })
            .scroll((state.scroll, 0)),
        area,
    );
}

fn render_status(frame: &mut Frame, area: Rect, state: &McpBrowserState, theme: &Theme) {
    let status = if let Some(ref err) = state.error {
        Paragraph::new(err.as_str()).style(Style::default().fg(theme.error))
    } else if let Some(ref success) = state.success {
        Paragraph::new(success.as_str()).style(Style::default().fg(theme.success))
    } else {
        Paragraph::new("")
    };
    frame.render_widget(status.wrap(Wrap { trim: true }), area);
}
