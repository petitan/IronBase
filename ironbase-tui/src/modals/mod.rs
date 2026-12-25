//! Modal dialogs - overlays for search, actions, etc.

pub mod acl;
pub mod actions;
pub mod admin;
pub mod api_key;
pub mod bulk;
pub mod confirm;
pub mod connect;
pub mod database;
pub mod distinct;
pub mod error;
pub mod export;
pub mod filter;
pub mod fulltext;
pub mod fuzzy;
pub mod help;
pub mod index;
pub mod insert;
pub mod listener;
pub mod mcp;
pub mod new_collection;
pub mod query;
pub mod rag;
pub mod schema;
pub mod script;
pub mod search;
pub mod server_info;
pub mod transaction;
pub mod update;
pub mod vector;

use crate::theme::Theme;
use ratatui::prelude::*;
use ratatui::widgets::{Block, Borders, Clear};

/// Center a rect within another rect
pub fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let popup_layout = Layout::vertical([
        Constraint::Percentage((100 - percent_y) / 2),
        Constraint::Percentage(percent_y),
        Constraint::Percentage((100 - percent_y) / 2),
    ])
    .split(r);

    Layout::horizontal([
        Constraint::Percentage((100 - percent_x) / 2),
        Constraint::Percentage(percent_x),
        Constraint::Percentage((100 - percent_x) / 2),
    ])
    .split(popup_layout[1])[1]
}

/// Common modal rendering helper
pub fn render_modal_frame(
    frame: &mut Frame,
    area: Rect,
    title: &str,
    theme: &Theme,
    width_pct: u16,
    height_pct: u16,
) -> Rect {
    draw_modal_frame(
        frame,
        centered_rect(width_pct, height_pct, area),
        title,
        theme,
    )
}

/// A modal of `width_pct` of the screen's width and `height` rows (at most
/// the screen's height), centered; returns the inner area
pub fn render_modal_frame_rows(
    frame: &mut Frame,
    area: Rect,
    title: &str,
    theme: &Theme,
    width_pct: u16,
    height: u16,
) -> Rect {
    let column = centered_rect(width_pct, 100, area);
    let height = height.min(area.height);
    let modal_area = Rect {
        y: area.y + (area.height - height) / 2,
        height,
        ..column
    };
    draw_modal_frame(frame, modal_area, title, theme)
}

/// Clear `modal_area` and draw the modal's frame there; returns the inner area
fn draw_modal_frame(frame: &mut Frame, modal_area: Rect, title: &str, theme: &Theme) -> Rect {
    // Clear the background
    frame.render_widget(Clear, modal_area);

    // Render the frame
    let block = Block::default()
        .title(format!(" {} ", title))
        .title_style(Style::default().fg(theme.accent).bold())
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.accent))
        .style(Style::default().bg(theme.bg));

    let inner = block.inner(modal_area);
    frame.render_widget(block, modal_area);

    inner
}
