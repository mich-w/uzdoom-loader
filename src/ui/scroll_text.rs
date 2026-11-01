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

    /// Jump to `fraction` (0.0 = top, 1.0 = bottom) of the scrollable range.
    pub(super) fn scroll_to(&mut self, fraction: f64) {
        let max = self.max_offset();
        self.offset = (fraction * max as f64).round() as usize;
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

        let visible: Vec<Line> = rows
            .into_iter()
            .skip(self.offset)
            .take(self.height)
            .map(Line::raw)
            .collect();
        f.render_widget(Paragraph::new(visible).style(style), area);

        let mut scrollbar_state = ScrollbarState::new(max + 1)
            .viewport_content_length(self.height)
            .position(self.offset);
        f.render_stateful_widget(
            Scrollbar::new(ScrollbarOrientation::VerticalRight)
                .begin_symbol(Some("↑"))
                .end_symbol(Some("↓")),
            scrollbar_area,
            &mut scrollbar_state,
        );
    }
}

/// Split lines into display rows of at most `width` chars (tabs become 4 spaces; empty lines are kept).
pub(super) fn wrap_rows<'a>(lines: impl Iterator<Item = &'a str>, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut rows = Vec::new();
    for line in lines {
        let chars: Vec<char> = line.replace('\t', "    ").chars().collect();
        if chars.is_empty() {
            rows.push(String::new());
        }
        rows.extend(chars.chunks(width).map(|c| c.iter().collect::<String>()));
    }
    rows
}
