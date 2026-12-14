//! Detail pane - right panel showing full document JSON

use crate::app::App;
use crate::base64_detect::sanitize_base64_values;
use crate::i18n::t;
use crate::theme::Theme;
use ratatui::prelude::*;
use ratatui::widgets::{Block, Borders, Paragraph};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

/// The text the detail pane shows for a document: pretty JSON, base64
/// values replaced by a preview. The document search runs on this text too,
/// so a match is on the line where it is drawn
pub fn document_text(doc: &serde_json::Value) -> String {
    serde_json::to_string_pretty(&sanitize_base64_values(doc)).unwrap_or_else(|_| "{}".to_string())
}

/// The detail pane's rows: every line of the text wrapped at the pane's
/// width. The scroll keys, the jump to a match and the drawing share it, so
/// the scroll counts the rows the pane draws (not lines)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetailLayout {
    /// Per line, the byte offsets where its next rows start
    breaks: Vec<Vec<usize>>,
    /// Per line, its first row
    line_rows: Vec<usize>,
    rows: usize,
}

impl DetailLayout {
    /// `text` wrapped at `width` columns (0: not drawn yet, a row per line)
    pub fn new(text: &str, width: u16) -> Self {
        let mut breaks = Vec::new();
        let mut line_rows = Vec::new();
        let mut rows = 0;
        for line in text.lines() {
            let line_breaks = wrap_breaks(line, width as usize);
            line_rows.push(rows);
            rows += 1 + line_breaks.len();
            breaks.push(line_breaks);
        }
        Self {
            breaks,
            line_rows,
            rows,
        }
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    /// The first row of `line` (past the end: the last row)
    pub fn row_of_line(&self, line: usize) -> usize {
        self.line_rows
            .get(line)
            .copied()
            .unwrap_or(self.rows.saturating_sub(1))
    }

    /// The row of the byte `offset` of `line`
    pub fn row_of(&self, line: usize, offset: usize) -> usize {
        let wrapped = self.breaks.get(line).map_or(0, |breaks| {
            breaks.iter().take_while(|b| **b <= offset).count()
        });
        self.row_of_line(line) + wrapped
    }

    /// The last scroll position of a `height` rows high pane: the last row at
    /// its bottom
    pub fn max_scroll(&self, height: u16) -> usize {
        self.rows.saturating_sub(height as usize)
    }
}

/// Byte offsets where `line` continues on a new row at `width` columns:
/// per grapheme cluster, as ratatui draws them (a wide character that does
/// not fit starts the next row)
fn wrap_breaks(line: &str, width: usize) -> Vec<usize> {
    let mut breaks = Vec::new();
    if width == 0 {
        return breaks;
    }
    let mut used = 0;
    for (offset, grapheme) in line.grapheme_indices(true) {
        let w = UnicodeWidthStr::width(grapheme);
        if used + w > width && used > 0 {
            breaks.push(offset);
            used = 0;
        }
        used += w;
    }
    breaks
}

/// `line` cut into rows at the byte offsets `breaks` (of its text), each
/// span keeping its style
fn split_rows(line: Line<'static>, breaks: &[usize]) -> Vec<Line<'static>> {
    if breaks.is_empty() {
        return vec![line];
    }
    let mut rows = vec![Vec::new()];
    let mut next = breaks.iter().peekable();
    let mut offset = 0;
    for span in line.spans {
        let mut content: &str = &span.content;
        let mut start = offset;
        while let Some(&&cut) = next.peek() {
            if cut >= start + content.len() {
                break;
            }
            let (head, tail) = content.split_at(cut - start);
            if !head.is_empty() {
                if let Some(row) = rows.last_mut() {
                    row.push(Span::styled(head.to_string(), span.style));
                }
            }
            rows.push(Vec::new());
            next.next();
            content = tail;
            start = cut;
        }
        if !content.is_empty() {
            if let Some(row) = rows.last_mut() {
                row.push(Span::styled(content.to_string(), span.style));
            }
        }
        offset += span.content.len();
    }
    rows.into_iter().map(Line::from).collect()
}

/// Render the detail pane (right panel)
pub fn render(frame: &mut Frame, area: Rect, app: &App, theme: &Theme, focused: bool) {
    let border_color = if focused {
        theme.accent
    } else {
        theme.secondary
    };
    let title_style = if focused {
        Style::default().fg(theme.accent).bold()
    } else {
        Style::default().fg(theme.secondary)
    };

    // Show match info in title if searching
    let doc_matches = app.doc_matches();
    let matches =
        (!doc_matches.is_empty()).then(|| (app.search.current_match + 1, doc_matches.len()));
    let title = t().detail_title(matches);

    let mut block = Block::default()
        .title(title)
        .title_style(title_style)
        .borders(Borders::ALL)
        .border_style(Style::default().fg(border_color));

    let inner = block.inner(area);
    // The scroll keys stop where this draw ends
    app.detail_view.set((inner.width, inner.height));

    // Get selected document - BUG FIX: use if-let instead of is_none + unwrap
    let Some(doc) = app.get_selected_document() else {
        frame.render_widget(block, area);
        let empty_msg = Paragraph::new(t().select_document())
            .style(Style::default().fg(theme.muted))
            .alignment(Alignment::Center);
        frame.render_widget(empty_msg, inner);
        return;
    };

    // Get search query for highlighting (if any)
    let highlight = (!doc_matches.is_empty()).then(|| {
        let current = doc_matches.get(app.search.current_match).map(|m| {
            // Which match of its line the current one is
            let first_on_line = doc_matches
                .iter()
                .position(|other| other.line == m.line)
                .unwrap_or(app.search.current_match);
            (m.line, app.search.current_match - first_on_line)
        });
        Highlight {
            query: app.search.query_input.value().trim().to_lowercase(),
            current,
        }
    });

    // Pretty print JSON with syntax highlighting and search highlighting
    let text = document_text(doc);
    let layout = DetailLayout::new(&text, inner.width);
    let top = app.detail_top(&layout);
    let height = inner.height as usize;
    let rows: Vec<Line> = format_json_pretty(&text, theme, highlight.as_ref())
        .into_iter()
        .zip(&layout.breaks)
        .flat_map(|(line, breaks)| split_rows(line, breaks))
        .skip(top)
        .take(height)
        .collect();

    // Where the view is, when the document does not fit
    if height > 0 && layout.rows() > height {
        let last = (top + height).min(layout.rows());
        block = block.title_bottom(
            Line::from(t().detail_position(top + 1, last, layout.rows())).right_aligned(),
        );
    }
    frame.render_widget(block, area);
    frame.render_widget(Paragraph::new(rows), inner);
}

/// The search query to mark in the detail pane, and the current match:
/// its line and which match of the line it is
struct Highlight {
    query: String,
    current: Option<(usize, usize)>,
}

/// Format JSON with basic syntax highlighting and optional search match highlighting
fn format_json_pretty(
    pretty: &str,
    theme: &Theme,
    highlight: Option<&Highlight>,
) -> Vec<Line<'static>> {
    let mut lines = Vec::new();

    for (line_num, line) in pretty.lines().enumerate() {
        if let Some(highlight) = highlight {
            let matches = find_matches(line, &highlight.query);
            if !matches.is_empty() {
                let current = highlight
                    .current
                    .and_then(|(line, nth)| (line == line_num).then_some(nth));
                lines.push(highlight_line(line, &matches, current, theme));
                continue;
            }
        }

        // Normal syntax highlighting
        lines.push(syntax_highlight_line(line, theme));
    }

    lines
}

/// The case-insensitive matches of `query` (lowercase) in `line`, as byte
/// ranges of `line`, left to right, not overlapping. Lowercasing may change
/// a character's length (`İ` → `i̇`), so a match is mapped back to the
/// characters of `line` it came from. The search and the highlight share it
pub fn find_matches(line: &str, query: &str) -> Vec<Range<usize>> {
    let mut matches = Vec::new();
    if query.is_empty() {
        return matches;
    }
    let mut lower = String::with_capacity(line.len());
    // For each byte of `lower`, the bytes of the character of `line` it came from
    let mut origin = Vec::with_capacity(line.len());
    for (start, c) in line.char_indices() {
        for l in c.to_lowercase() {
            lower.push(l);
            origin.extend(std::iter::repeat_n(
                start..start + c.len_utf8(),
                l.len_utf8(),
            ));
        }
    }
    let mut from = 0;
    while let Some(pos) = lower[from..].find(query) {
        let (start, end) = (from + pos, from + pos + query.len());
        let range = origin[start].start..origin[end - 1].end;
        // Two matches in one character's lowercase form: one highlight
        if matches
            .last()
            .is_none_or(|last: &Range<usize>| last.end <= range.start)
        {
            matches.push(range);
        }
        from = end;
    }
    matches
}

/// Highlight the search matches (`find_matches`) of a line; the
/// `current`-th match of the line (from 0) is also underlined, so `n` / `N`
/// show which one is current without color too
fn highlight_line(
    line: &str,
    matches: &[Range<usize>],
    current: Option<usize>,
    theme: &Theme,
) -> Line<'static> {
    let plain = |text: &str| Span::styled(text.to_string(), Style::default().fg(theme.fg));
    let mut spans = Vec::new();
    let mut last = 0;
    for (nth, range) in matches.iter().enumerate() {
        if range.start > last {
            spans.push(plain(&line[last..range.start]));
        }
        let mut modifier = Modifier::BOLD;
        if current == Some(nth) {
            modifier |= Modifier::UNDERLINED;
        }
        spans.push(Span::styled(
            line[range.clone()].to_string(),
            Style::default()
                .fg(theme.bg)
                .bg(theme.warning)
                .add_modifier(modifier),
        ));
        last = range.end;
    }
    if last < line.len() {
        spans.push(plain(&line[last..]));
    }
    Line::from(spans)
}

/// Apply syntax highlighting to a JSON line (no search highlight)
fn syntax_highlight_line(line: &str, theme: &Theme) -> Line<'static> {
    let mut spans = Vec::new();
    let mut chars = line.chars().peekable();
    let mut current = String::new();
    let mut in_string = false;

    // Simple state machine for JSON syntax highlighting
    while let Some(c) = chars.next() {
        match c {
            // An escaped character (`\"`, `\\`) is part of the string
            '\\' if in_string => {
                current.push(c);
                if let Some(escaped) = chars.next() {
                    current.push(escaped);
                }
            }
            '"' => {
                if in_string {
                    current.push(c);
                    // A key is a string followed by `:` (whitespace aside)
                    let is_key = chars.clone().find(|c| !c.is_whitespace()) == Some(':');
                    let color = if is_key { theme.accent } else { theme.success };
                    spans.push(Span::styled(current.clone(), Style::default().fg(color)));
                    current.clear();
                    in_string = false;
                } else {
                    if !current.is_empty() {
                        spans.push(Span::styled(current.clone(), Style::default().fg(theme.fg)));
                        current.clear();
                    }
                    current.push(c);
                    in_string = true;
                }
            }
            ':' | ',' | '{' | '}' | '[' | ']' => {
                if in_string {
                    current.push(c);
                } else {
                    if !current.is_empty() {
                        spans.push(Span::styled(current.clone(), Style::default().fg(theme.fg)));
                        current.clear();
                    }
                    spans.push(Span::styled(
                        c.to_string(),
                        Style::default().fg(theme.secondary),
                    ));
                }
            }
            't' if !in_string => {
                // Check for "true"
                let rest: String = chars.clone().take(3).collect();
                if rest == "rue" {
                    for _ in 0..3 {
                        chars.next();
                    }
                    flush_plain(&mut spans, &mut current, theme);
                    spans.push(Span::styled("true", Style::default().fg(theme.success)));
                } else {
                    current.push(c);
                }
            }
            'f' if !in_string => {
                // Check for "false"
                let rest: String = chars.clone().take(4).collect();
                if rest == "alse" {
                    for _ in 0..4 {
                        chars.next();
                    }
                    flush_plain(&mut spans, &mut current, theme);
                    spans.push(Span::styled("false", Style::default().fg(theme.error)));
                } else {
                    current.push(c);
                }
            }
            'n' if !in_string => {
                // Check for "null"
                let rest: String = chars.clone().take(3).collect();
                if rest == "ull" {
                    for _ in 0..3 {
                        chars.next();
                    }
                    flush_plain(&mut spans, &mut current, theme);
                    spans.push(Span::styled("null", Style::default().fg(theme.muted)));
                } else {
                    current.push(c);
                }
            }
            _ if !in_string && (c.is_ascii_digit() || c == '-') => {
                flush_plain(&mut spans, &mut current, theme);
                current.push(c);
                // Consume full number - BUG FIX: Use while-let instead of peek + unwrap
                while let Some(&nc) = chars.peek() {
                    if nc.is_ascii_digit()
                        || nc == '.'
                        || nc == 'e'
                        || nc == 'E'
                        || nc == '+'
                        || nc == '-'
                    {
                        current.push(chars.next().unwrap_or(nc)); // Safe: peek returned Some
                    } else {
                        break;
                    }
                }
                spans.push(Span::styled(
                    current.clone(),
                    Style::default().fg(theme.warning),
                ));
                current.clear();
            }
            _ => {
                current.push(c);
            }
        }
    }

    if !current.is_empty() {
        let color = if in_string { theme.success } else { theme.fg };
        spans.push(Span::styled(current, Style::default().fg(color)));
    }

    Line::from(spans)
}

/// Push the plain text gathered so far (whitespace between tokens) before a
/// token, so the spans keep the line's order
fn flush_plain(spans: &mut Vec<Span<'static>>, current: &mut String, theme: &Theme) {
    if !current.is_empty() {
        spans.push(Span::styled(
            std::mem::take(current),
            Style::default().fg(theme.fg),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(line: &Line) -> String {
        line.spans.iter().map(|s| s.content.as_ref()).collect()
    }

    /// The highlighted line has the same text as the plain line
    #[test]
    fn test_highlight_keeps_the_text() {
        let theme = Theme::dark();
        for line in [
            r#"  "elérhető": true,"#,
            r#"  "a": false,"#,
            r#"  "b": null"#,
            r#"  "év": 1906,"#,
            r#"  "url": "http://x:1","#,
        ] {
            assert_eq!(text(&syntax_highlight_line(line, &theme)), line);
        }
    }

    /// An escaped quote does not end a string: the rest of it keeps the
    /// string's color, and `true` inside it is not a literal
    #[test]
    fn test_escaped_quote_stays_in_the_string() {
        let theme = Theme::dark();
        let line = r#"  "a\"b": "x \"true\" -1","#;
        let highlighted = syntax_highlight_line(line, &theme);
        assert_eq!(text(&highlighted), line);
        let color = |s: &str| {
            highlighted
                .spans
                .iter()
                .find(|span| span.content == s)
                .and_then(|span| span.style.fg)
        };
        assert_eq!(color(r#""a\"b""#), Some(theme.accent));
        assert_eq!(color(r#""x \"true\" -1""#), Some(theme.success));
    }

    /// Rows are cut per grapheme at the width: a wide character that does
    /// not fit starts the next row, the layout counts the rows drawn
    #[test]
    fn test_wrap_breaks_by_display_width() {
        assert_eq!(wrap_breaks("abcdef", 3), vec![3]);
        assert_eq!(wrap_breaks("abcdefg", 3), vec![3, 6]);
        assert_eq!(wrap_breaks("ab漢", 3), vec![2]);
        assert_eq!(wrap_breaks("é́é́", 1), vec!["é́".len()]);
        assert!(wrap_breaks("abcdef", 0).is_empty());

        let layout = DetailLayout::new("abcdefg\nx\nabc", 3);
        assert_eq!(layout.rows(), 5);
        assert_eq!(layout.row_of_line(1), 3);
        assert_eq!(layout.row_of_line(2), 4);
        assert_eq!(layout.max_scroll(2), 3);
        assert_eq!(layout.max_scroll(10), 0);
    }

    /// Cutting a highlighted line into rows keeps its text and each span's
    /// style
    #[test]
    fn test_split_rows_keeps_text_and_styles() {
        let theme = Theme::dark();
        let line = r#"  "cím": "Egri csillagok","#;
        let highlighted = syntax_highlight_line(line, &theme);
        let breaks = wrap_breaks(line, 7);
        let rows = split_rows(highlighted.clone(), &breaks);
        assert_eq!(rows.len(), breaks.len() + 1);
        assert_eq!(rows.iter().map(text).collect::<String>(), line);
        assert!(rows.iter().all(|row| text(row).chars().count() <= 7));
        let color_of = |rows: &[Line], needle: char| {
            rows.iter()
                .flat_map(|row| row.spans.iter())
                .find(|span| span.content.contains(needle))
                .and_then(|span| span.style.fg)
        };
        assert_eq!(color_of(&rows, 'í'), Some(theme.accent));
        assert_eq!(color_of(&rows, 'g'), Some(theme.success));
    }

    /// Only the current match of a line is underlined, so `n` shows a move
    /// between matches of one line
    #[test]
    fn test_only_the_current_match_is_underlined() {
        let theme = Theme::dark();
        let underlined = |current| {
            let line = r#"  "a": "ab ab ab","#;
            highlight_line(line, &find_matches(line, "ab"), current, &theme)
                .spans
                .iter()
                .enumerate()
                .filter(|(_, span)| span.style.add_modifier.contains(Modifier::UNDERLINED))
                .map(|(i, _)| i)
                .collect::<Vec<_>>()
        };
        assert!(underlined(None).is_empty());
        let second = underlined(Some(1));
        assert_eq!(second.len(), 1);
        assert_ne!(underlined(Some(0)), second);
    }

    /// A match is found and highlighted when lowercasing changes the length
    /// of a character before it (`İ` → `i̇`; the highlight fell back to no
    /// highlight), at the bytes of the original line
    #[test]
    fn test_matches_survive_case_folding() {
        let line = r#"  "a": "İstanbul ABC abc","#;
        let matches = find_matches(line, "abc");
        assert_eq!(matches.len(), 2);
        assert!(matches
            .iter()
            .all(|m| line[m.clone()].eq_ignore_ascii_case("abc")));
        assert_eq!(find_matches(line, "i̇stanbul").len(), 1);
        let theme = Theme::dark();
        let highlighted = highlight_line(line, &matches, Some(1), &theme);
        assert_eq!(text(&highlighted), line);
        assert!(highlighted
            .spans
            .iter()
            .any(|span| span.content == "abc"
                && span.style.add_modifier.contains(Modifier::UNDERLINED)));
    }

    /// Only a string followed by `:` is a key (a value with a colon is not)
    #[test]
    fn test_a_value_with_a_colon_is_not_a_key() {
        let theme = Theme::dark();
        let line = syntax_highlight_line(r#"  "url": "http://x","#, &theme);
        let color = |s: &str| {
            line.spans
                .iter()
                .find(|span| span.content == s)
                .and_then(|span| span.style.fg)
        };
        assert_eq!(color(r#""url""#), Some(theme.accent));
        assert_eq!(color(r#""http://x""#), Some(theme.success));
    }
}
