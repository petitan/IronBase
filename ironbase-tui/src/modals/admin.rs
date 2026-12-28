//! Collection administration modal: every collection with its flags; create
//! a system collection, switch the flags, drop a protected collection

use super::render_modal_frame;
use crate::i18n::t;
use crate::state::admin::{AdminCollectionsMode, AdminCollectionsState, CollectionFlag};
use crate::theme::Theme;
use crate::widgets::{marked, truncate_width};
use ratatui::prelude::*;
use ratatui::widgets::{Block, Borders, List, ListItem, Paragraph, Wrap};
use unicode_width::UnicodeWidthStr;

/// Render the collection administration modal
pub fn render(frame: &mut Frame, area: Rect, state: &AdminCollectionsState, theme: &Theme) {
    let inner = render_modal_frame(frame, area, t().admin_collections_title(), theme, 70, 60);

    let chunks = Layout::vertical([
        Constraint::Length(3), // Help text (wraps)
        Constraint::Min(4),    // List
        Constraint::Length(3), // Name input (create / drop)
        Constraint::Length(2), // Status/error
    ])
    .split(inner);

    render_help(frame, chunks[0], state, theme);
    render_list(frame, chunks[1], state, theme);
    render_input(frame, chunks[2], state, theme);
    render_status(frame, chunks[3], state, theme);
}

fn key<'a>(key: &'a str, label: &str, theme: &Theme) -> [Span<'a>; 2] {
    [
        Span::styled(key, Style::default().fg(theme.accent)),
        Span::raw(format!(" {label}  ")),
    ]
}

fn render_help(frame: &mut Frame, area: Rect, state: &AdminCollectionsState, theme: &Theme) {
    let m = t();
    let spans: Vec<Span> = match state.mode {
        AdminCollectionsMode::List if state.access.can_admin() => [
            key("[j/k]", m.key_navigate(), theme),
            key("[n]", m.key_new_system_collection(), theme),
            key("[s]", m.flag_system(), theme),
            key("[p]", m.flag_protected(), theme),
            key("[h]", m.flag_hidden(), theme),
            key("[D]", m.cmd_delete(), theme),
            key("[r]", m.key_refresh(), theme),
            key("[Esc]", m.key_close(), theme),
        ]
        .into_iter()
        .flatten()
        .collect(),
        AdminCollectionsMode::List => {
            let mut spans: Vec<Span> = key("[Esc]", m.key_close(), theme).into();
            let why = if state.access.is_localhost() {
                m.admin_needs_key()
            } else {
                m.admin_needs_localhost()
            };
            spans.push(Span::styled(why, Style::default().fg(theme.warning)));
            spans
        }
        AdminCollectionsMode::Create => [
            key("[Enter]", m.key_create(), theme),
            key("[Esc]", m.key_cancel(), theme),
        ]
        .into_iter()
        .flatten()
        .collect(),
        AdminCollectionsMode::ConfirmDrop => [
            key("[Enter]", m.cmd_delete(), theme),
            key("[Esc]", m.key_cancel(), theme),
        ]
        .into_iter()
        .flatten()
        .collect(),
    };
    let help = Paragraph::new(Line::from(spans))
        .style(Style::default().fg(theme.muted))
        .wrap(Wrap { trim: true });
    frame.render_widget(help, area);
}

/// The set flags of a collection, as words (not only a color)
fn flag_words(flags: &crate::state::admin::CollectionFlags) -> String {
    let m = t();
    [
        (CollectionFlag::System, m.flag_system()),
        (CollectionFlag::Protected, m.flag_protected()),
        (CollectionFlag::Hidden, m.flag_hidden()),
    ]
    .into_iter()
    .filter(|(flag, _)| flag.of(flags))
    .map(|(_, word)| word)
    .collect::<Vec<_>>()
    .join(", ")
}

fn render_list(frame: &mut Frame, area: Rect, state: &AdminCollectionsState, theme: &Theme) {
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.accent));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if !state.loaded {
        if state.access.can_admin() {
            frame.render_widget(
                Paragraph::new(t().loading()).style(Style::default().fg(theme.muted)),
                inner,
            );
        }
        return;
    }
    if state.collections.is_empty() {
        frame.render_widget(
            Paragraph::new(t().no_collections()).style(Style::default().fg(theme.muted)),
            inner,
        );
        return;
    }

    // As wide as the longest name, at most half the row (the flags need the rest)
    let longest = state
        .collections
        .iter()
        .map(|c| c.name.width())
        .max()
        .unwrap_or(0);
    let name_width = longest.min(inner.width as usize / 2).max(8);
    // Scrolled so that the selection stays visible
    let rows = inner.height as usize;
    let start = state.selected.saturating_sub(rows.saturating_sub(1));
    let items: Vec<ListItem> = state
        .collections
        .iter()
        .enumerate()
        .skip(start)
        .take(rows)
        .map(|(i, collection)| {
            let selected = i == state.selected;
            let name = truncate_width(&collection.name, name_width);
            let flags = match &collection.flags {
                Some(flags) => flag_words(flags),
                None => t().flags_unknown().to_string(),
            };
            let name_style = if selected {
                Style::default().fg(theme.accent).bold()
            } else {
                Style::default().fg(theme.fg)
            };
            ListItem::new(marked(
                selected,
                vec![
                    Span::styled(format!("{name:<name_width$}"), name_style),
                    Span::raw("  "),
                    Span::styled(flags, Style::default().fg(theme.muted)),
                ],
            ))
        })
        .collect();
    frame.render_widget(List::new(items), inner);
}

fn render_input(frame: &mut Frame, area: Rect, state: &AdminCollectionsState, theme: &Theme) {
    let title = match state.mode {
        AdminCollectionsMode::List => return,
        AdminCollectionsMode::Create => t().enter_system_collection_name().to_string(),
        AdminCollectionsMode::ConfirmDrop => {
            t().confirm_force_drop(state.selected_name().unwrap_or_default())
        }
    };
    let border = match state.mode {
        AdminCollectionsMode::ConfirmDrop => theme.error,
        _ => theme.accent,
    };
    let block = Block::default()
        .title(format!(" {title} "))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(border));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    state
        .input
        .render(frame, inner, Style::default().fg(theme.fg), true);
}

fn render_status(frame: &mut Frame, area: Rect, state: &AdminCollectionsState, theme: &Theme) {
    let status = if let Some(ref err) = state.error {
        Paragraph::new(err.as_str()).style(Style::default().fg(theme.error))
    } else if let Some(ref success) = state.success {
        Paragraph::new(success.as_str()).style(Style::default().fg(theme.success))
    } else {
        Paragraph::new("")
    };
    frame.render_widget(status.wrap(Wrap { trim: true }), area);
}
