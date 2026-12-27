//! Scroll state for a text box (Console, launch error popup, missing report): the text is wrapped to the
//! box width when drawn and scrolled in display rows.

use super::*;

#[derive(Debug, Default)]
pub struct ScrollText {
    /// First visible display row.
    pub(super) offset: usize,
    /// Stay at the bottom as text grows (reaching the bottom by scrolling turns it back on).
    pub(super) follow: bool,
    /// Display rows and visible height from the last draw.
    rows: usize,
    height: usize,
}

impl ScrollText {
    pub(super) fn following() -> Self {
        ScrollText { follow: true, ..Self::default() }
    }

    pub(super) fn page(&self) -> usize {
        self.height.max(1)
    }

    fn max_offset(&self) -> usize {
        self.rows.saturating_sub(self.height)
    }

    /// Whether the text was taller than its area when last drawn.
    pub(super) fn scrolls(&self) -> bool {
        self.max_offset() > 0
    }

    pub(super) fn top(&mut self) {
        self.offset = 0;
        self.follow = false;
    }

    pub(super) fn scroll_by(&mut self, delta: isize) {
        let max = self.max_offset();
        let current = if self.follow { max } else { self.offset.min(max) };
        self.offset = (current as isize + delta).clamp(0, max as isize) as usize;
        self.follow = self.offset >= max;
    }

    /// Display rows and the first visible one.
    pub(super) fn position(&self) -> (usize, usize) {
        let max = self.max_offset();
        (self.rows, if self.follow { max } else { self.offset.min(max) })
    }

    /// Show the rows from `offset` on.
    pub(super) fn scroll_to_row(&mut self, offset: usize) {
        let max = self.max_offset();
        self.offset = offset.min(max);
        self.follow = self.offset >= max;
    }

    /// Draw `lines` wrapped into `area` with a scrollbar in `scrollbar_area`, and remember the size for
    /// scrolling.
    pub(super) fn render<'a>(
        &mut self,
        f: &mut Frame,
        lines: impl Iterator<Item = &'a str>,
        area: Rect,
        scrollbar_area: Rect,
        style: Style,
    ) {
        let rows = wrap_rows(lines, area.width as usize);
        self.rows = rows.len();
        self.height = area.height as usize;
        let max = self.max_offset();
        if self.follow {
            self.offset = max;
        }
        self.offset = self.offset.min(max);

        let visible: Vec<Line> = rows.into_iter().skip(self.offset).take(self.height).collect();
        f.render_widget(Paragraph::new(visible).style(style), area);

        draw_scrollbar(f, scrollbar_area, self.rows, self.height, self.offset);
    }
}

/// Draw a vertical scrollbar in `area` for `total` rows of which `visible` are shown from `offset`, the
/// thumb covering the visible part. Nothing is drawn when everything fits.
pub(super) fn draw_scrollbar(f: &mut Frame, area: Rect, total: usize, visible: usize, offset: usize) {
    if total <= visible || area.height == 0 || area.width == 0 {
        return;
    }
    let max = total - visible;
    let mut state = ScrollbarState::new(max + 1).viewport_content_length(visible).position(offset.min(max));
    f.render_stateful_widget(
        Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(Some("↑"))
            .end_symbol(Some("↓"))
            .style(Style::reset()),
        area,
        &mut state,
    );
}

/// Split lines into display rows of at most `width` chars, broken after the last space that fits (a
/// word longer than the row is cut) and indented like the line, keeping the colors of ANSI escape codes and
/// dropping other escapes and control characters (`ansi::styled_runs`; tabs become 4 spaces). Empty
/// lines are kept.
pub(super) fn wrap_rows<'a>(lines: impl Iterator<Item = &'a str>, width: usize) -> Vec<Line<'static>> {
    let width = width.max(1);
    let mut rows = Vec::new();
    for line in lines {
        let cells: Vec<(char, Style)> = crate::ansi::styled_runs(line)
            .into_iter()
            .flat_map(|(text, style)| text.chars().map(move |c| (c, style)).collect::<Vec<_>>())
            .collect();
        if cells.is_empty() {
            rows.push(Line::default());
        }
        // Continuation rows keep the line's indentation (unless that leaves too little room).
        let indent = cells.iter().take_while(|(c, _)| *c == ' ').count();
        let indent = if indent * 2 < width { indent } else { 0 };
        for (i, chunk) in word_chunks(&cells, width, width - indent).into_iter().enumerate() {
            let mut spans: Vec<Span<'static>> = Vec::new();
            if i > 0 && indent > 0 {
                spans.push(Span::raw(" ".repeat(indent)));
            }
            let mut text = String::new();
            let mut style = chunk[0].1;
            for &(c, cell_style) in chunk {
                if cell_style != style {
                    spans.push(Span::styled(std::mem::take(&mut text), style));
                    style = cell_style;
                }
                text.push(c);
            }
            spans.push(Span::styled(text, style));
            rows.push(Line::from(spans));
        }
    }
    rows
}

/// `cells` cut into rows of at most `width` (the first) or `next_width` (the others; both ≥ 1): each
/// row ends before the last space that fits (after the indentation), which is dropped; a row with no
/// such space is cut at the width.
fn word_chunks<T: Copy>(cells: &[(char, T)], width: usize, next_width: usize) -> Vec<&[(char, T)]> {
    let mut rows = Vec::new();
    let mut rest = cells;
    loop {
        let width = if rows.is_empty() { width } else { next_width };
        if rest.len() <= width {
            break;
        }
        // Not a space of the indentation: that would leave a blank row.
        let indent = rest.iter().take_while(|(c, _)| *c == ' ').count();
        let space = (indent + 1..=width).rev().find(|&i| rest[i].0 == ' ');
        match space {
            Some(i) => {
                rows.push(&rest[..i]);
                rest = &rest[i + 1..];
            }
            None => {
                rows.push(&rest[..width]);
                rest = &rest[width..];
            }
        }
    }
    if !rest.is_empty() {
        rows.push(rest);
    }
    rows
}
