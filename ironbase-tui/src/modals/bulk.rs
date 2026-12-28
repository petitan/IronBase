//! Bulk write modal - `update_many`, `delete_many`, `insert_many` and upsert,
//! each previewed (number of documents) and confirmed

use super::render_modal_frame;
use crate::i18n::t;
use crate::state::{BulkField, BulkOp, BulkState};
use crate::theme::Theme;
use crate::widgets::text_area::plain;
use ratatui::prelude::*;
use ratatui::widgets::{Block, Borders, Paragraph, Wrap};

/// Render the bulk write modal
pub fn render(frame: &mut Frame, area: Rect, state: &BulkState, theme: &Theme) {
    let inner = render_modal_frame(
        frame,
        area,
        &t().bulk_title(&state.collection),
        theme,
        75,
        70,
    );

    let filter_height = if state.op == BulkOp::Insert { 0 } else { 1 };
    let chunks = Layout::vertical([
        Constraint::Length(2),             // Help text
        Constraint::Length(1),             // Operation (and upsert)
        Constraint::Length(filter_height), // Filter
        Constraint::Min(3),                // Editor
        Constraint::Length(2),             // Status
    ])
    .split(inner);

    let key = |k: &'static str| Span::styled(k, Style::default().fg(theme.accent));
    let mut help = vec![
        key("^S"),
        Span::raw(format!(" {}  ", t().key_preview())),
        key("^G"),
        Span::raw(format!(" {}  ", t().key_operation())),
    ];
    if state.op == BulkOp::Update {
        help.extend([
            key("^O"),
            Span::raw(format!(" {}  ", t().key_switch_field())),
        ]);
        help.extend([key("^U"), Span::raw("upsert  ".to_string())]);
    }
    help.extend([key("Esc"), Span::raw(format!(" {}", t().key_close()))]);
    frame.render_widget(
        Paragraph::new(Line::from(help))
            .style(Style::default().fg(theme.muted))
            .wrap(Wrap { trim: true }),
        chunks[0],
    );

    let mut op_line = vec![
        Span::styled(
            format!("{}: ", t().label_operation()),
            Style::default().fg(theme.muted),
        ),
        Span::styled(
            t().bulk_op(state.op),
            Style::default().fg(theme.accent).bold(),
        ),
    ];
    if state.op == BulkOp::Update {
        let mark = if state.upsert { "[x]" } else { "[ ]" };
        op_line.push(Span::styled(
            format!("   {mark} upsert"),
            Style::default().fg(theme.fg),
        ));
    }
    frame.render_widget(Paragraph::new(Line::from(op_line)), chunks[1]);

    if state.op != BulkOp::Insert {
        let focused = state.focus == BulkField::Filter;
        let label_style = if focused {
            Style::default().fg(theme.accent).bold()
        } else {
            Style::default().fg(theme.muted)
        };
        let label = Span::styled(format!("{}: ", t().label_filter()), label_style);
        let [label_area, input_area] =
            Layout::horizontal([Constraint::Length(label.width() as u16), Constraint::Min(1)])
                .areas(chunks[2]);
        frame.render_widget(Paragraph::new(label), label_area);
        state.filter.render_with_placeholder(
            frame,
            input_area,
            Style::default().fg(theme.fg),
            Span::styled(t().bulk_every_document(), Style::default().fg(theme.muted)),
            focused,
        );
    }

    if state.op == BulkOp::Delete {
        frame.render_widget(
            Paragraph::new(t().bulk_delete_hint())
                .style(Style::default().fg(theme.warning))
                .wrap(Wrap { trim: true }),
            chunks[3],
        );
    } else {
        let (title, editor) = match state.op {
            BulkOp::Insert => (t().label_documents(), &state.documents),
            _ => (t().label_update(), &state.update),
        };
        let focused = state.focus == BulkField::Editor;
        let block = Block::default()
            .title(format!(" {title} "))
            .borders(Borders::ALL)
            .border_style(Style::default().fg(if focused { theme.accent } else { theme.muted }));
        let editor_area = block.inner(chunks[3]);
        frame.render_widget(block, chunks[3]);
        editor.render(
            frame,
            editor_area,
            Style::default().bg(theme.bg),
            Some(Style::default().fg(theme.muted)),
            &plain(Style::default().fg(theme.fg)),
            focused,
        );
    }

    let status = match (&state.error, &state.result) {
        (Some(err), _) => Line::from(vec![
            Span::styled(
                format!("{}: ", t().label_error()),
                Style::default().fg(theme.error),
            ),
            Span::styled(err.clone(), Style::default().fg(theme.error)),
        ]),
        (None, Some(result)) => Line::from(Span::styled(
            result.clone(),
            Style::default().fg(theme.success),
        )),
        (None, None) => Line::from(Span::styled(
            t().bulk_hint(),
            Style::default().fg(theme.muted),
        )),
    };
    frame.render_widget(Paragraph::new(status).wrap(Wrap { trim: true }), chunks[4]);
}
