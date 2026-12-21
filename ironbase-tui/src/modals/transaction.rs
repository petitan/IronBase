//! Transaction modal - the session's transaction and the server's write lock

use super::render_modal_frame;
use crate::app::App;
use crate::i18n::t;
use crate::state::{TransactionNotice, TransactionState, TransactionWriteKind};
use crate::theme::Theme;
use ratatui::prelude::*;
use ratatui::widgets::{Paragraph, Wrap};

/// Render the transaction modal
pub fn render(frame: &mut Frame, area: Rect, app: &App, state: &TransactionState, theme: &Theme) {
    let inner = render_modal_frame(frame, area, t().transaction_title(), theme, 70, 70);
    let key = |k: &'static str| Span::styled(k, Style::default().fg(theme.accent));
    let muted = Style::default().fg(theme.muted);
    let mut lines = Vec::new();

    match &app.transaction {
        Some(tx) => {
            lines.push(Line::from(Span::styled(
                t().transaction_open(&tx.id, tx.writes.len(), tx.age().as_secs()),
                Style::default().fg(theme.warning).bold(),
            )));
            lines.push(Line::from(Span::styled(t().transaction_hint_open(), muted)));
            lines.push(Line::from(vec![
                key("[c]"),
                Span::raw(" commit  "),
                key("[a]"),
                Span::raw(" rollback  "),
                key("[r]"),
                Span::raw(format!(" {}  ", t().key_refresh())),
                key("[Esc]"),
                Span::raw(format!(" {}", t().key_close())),
            ]));
        }
        None => {
            lines.push(Line::from(Span::raw(t().no_open_transaction())));
            lines.push(Line::from(Span::styled(t().transaction_hint_none(), muted)));
            lines.push(Line::from(vec![
                key("[b]"),
                Span::raw(format!(" {}  ", t().key_begin())),
                key("[r]"),
                Span::raw(format!(" {}  ", t().key_refresh())),
                key("[Esc]"),
                Span::raw(format!(" {}", t().key_close())),
            ]));
        }
    }
    lines.push(Line::from(""));

    // The server's single write lock: whose transaction holds it
    let own = app.transaction.as_ref().map(|tx| tx.id.as_str());
    let lock = match state
        .status
        .as_ref()
        .map(|s| s.write_lock_holder.as_deref())
    {
        None => Span::styled(t().loading(), muted),
        Some(None) => Span::raw(t().write_lock_free()),
        Some(Some(holder)) if Some(holder) == own => Span::raw(t().write_lock_own()),
        Some(Some(holder)) => Span::styled(
            t().write_lock_other(holder),
            Style::default().fg(theme.warning),
        ),
    };
    lines.push(Line::from(lock));

    match &state.notice {
        Some(TransactionNotice::Done(text)) => lines.push(Line::from(Span::styled(
            text.clone(),
            Style::default().fg(theme.success),
        ))),
        Some(TransactionNotice::Failed(text)) => lines.push(Line::from(Span::styled(
            text.clone(),
            Style::default().fg(theme.error),
        ))),
        None => {}
    }

    if let Some(tx) = &app.transaction {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            t().transaction_writes_title(),
            Style::default().fg(theme.accent).bold(),
        )));
        // The latest writes that fit; the count is in the first line
        for write in tx.writes.iter().rev() {
            let (mark, label) = match write.kind {
                TransactionWriteKind::Insert => ("+", t().label_insert()),
                TransactionWriteKind::Update => ("~", t().label_update()),
                TransactionWriteKind::Delete => ("-", t().cmd_delete()),
            };
            lines.push(Line::from(vec![
                Span::styled(format!(" {mark} "), Style::default().fg(theme.accent)),
                Span::raw(format!("{label}  {}  _id: {}", write.collection, write.id)),
            ]));
        }
    }

    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}
