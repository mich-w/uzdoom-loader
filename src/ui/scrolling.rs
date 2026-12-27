//! Scrolling with the mouse: scrollbars that follow the pointer, and a wheel that gets faster when turned fast.

use super::*;

/// The mouse wheel: how fast it is being turned.
#[derive(Debug, Default)]
pub struct Wheel {
    /// Direction and time of the last step.
    last: Option<(isize, Instant)>,
    speed: f64,
}

impl Wheel {
    /// Rows to scroll for one step in `direction` (1 or -1): one at first, more while steps in the same direction
    /// follow quickly, the quicker the sooner.
    pub fn turn(&mut self, direction: isize, now: Instant) -> isize {
        let pause = self.last.filter(|(d, _)| *d == direction).map(|(_, at)| now.duration_since(at).as_secs_f64() * 1000.0);
        let quick = pause.map_or(0.0, |ms| 1.0 - ms / WHEEL_QUICK_MS).max(0.0);
        self.speed = if quick > 0.0 { (self.speed + quick * WHEEL_GAIN).min(WHEEL_MAX_SPEED) } else { 1.0 };
        self.last = Some((direction, now));
        direction * self.speed as isize
    }
}

/// A scrollbar held with the mouse button.
#[derive(Debug, Clone, Copy)]
pub(super) struct ScrollbarGrab {
    target: ScrollTarget,
    /// Rows of the track, between the arrows.
    track: usize,
    /// Pointer row and first visible row when it was grabbed.
    row: u16,
    offset: usize,
}

impl App {
    /// Rows to scroll for this wheel step.
    pub(super) fn wheel_step(&mut self, direction: isize) -> isize {
        let step = self.wheel.turn(direction, Instant::now());
        if self.config.preferences.fast_wheel { step } else { direction }
    }

    /// The button went down on a scrollbar: an arrow scrolls by a row, the thumb is held where it is, and beside it
    /// on the track the thumb jumps to the pointer first.
    pub(super) fn grab_scrollbar(&mut self, target: ScrollTarget, area: Rect, row: u16) {
        let visible = area.height as usize;
        let Some((total, offset)) = self.scroll_position(target).filter(|(total, _)| *total > visible) else {
            return;
        };
        if area.height >= 3 && (row == area.y || row == area.bottom() - 1) {
            let step = if row == area.y { -1 } else { 1 };
            self.scroll_to_row(target, offset.saturating_add_signed(step), visible);
            return;
        }
        let (start, track) = if area.height >= 3 { (area.y + 1, visible - 2) } else { (area.y, visible) };
        // Where `draw_scrollbar` puts the thumb.
        let on_track = |rows: usize| (rows * track + total / 2) / total;
        let (top, bottom) = (on_track(offset), on_track(offset + visible).max(on_track(offset) + 1));
        let at = row.saturating_sub(start) as usize;
        let mut offset = offset;
        if !(top..bottom).contains(&at) {
            offset = (at.saturating_sub((bottom - top) / 2) * total / track).min(total - visible);
            self.scroll_to_row(target, offset, visible);
        }
        self.scrollbar_grab = Some(ScrollbarGrab { target, track, row, offset });
    }

    /// The pointer moved to `row` with a scrollbar held: the thumb moves as far as the pointer did.
    pub(super) fn drag_scrollbar(&mut self, grab: ScrollbarGrab, row: u16) {
        let visible = if grab.track > 0 { self.scroll_height(grab.target) } else { return };
        let Some((total, _)) = self.scroll_position(grab.target) else {
            return;
        };
        let moved = (row as isize - grab.row as isize) * total as isize;
        let rows = (moved as f64 / grab.track as f64).round() as isize;
        self.scroll_to_row(grab.target, grab.offset.saturating_add_signed(rows), visible);
    }

    /// Visible rows, as last drawn: a scrollbar is as tall as what it scrolls.
    fn scroll_height(&self, target: ScrollTarget) -> usize {
        let bar = self.click_regions.iter().rev().find(|(_, t)| *t == ClickTarget::Scrollbar(target));
        bar.map_or(0, |(area, _)| area.height as usize)
    }

    /// The text box behind `target`, if it is one.
    fn scroll_view(&mut self, target: ScrollTarget) -> Option<&mut ScrollText> {
        match target {
            ScrollTarget::Console => Some(&mut self.console_view),
            ScrollTarget::Report => Some(&mut self.report_view),
            ScrollTarget::Import => Some(&mut self.import_view),
            ScrollTarget::LaunchError => Some(&mut self.launch_error_view),
            ScrollTarget::Save => Some(&mut self.save_view),
            ScrollTarget::Details => self.details_view(),
            _ => None,
        }
    }

    /// The list behind `target`, if it is one: number of rows and state.
    fn scroll_list(&mut self, target: ScrollTarget) -> Option<(usize, &mut ListState)> {
        match target {
            ScrollTarget::Tree => Some((self.get_tree_items().len(), &mut self.list_state)),
            ScrollTarget::ScanPaths => Some((self.config.folders.len(), &mut self.folder_list_state)),
            ScrollTarget::Menu => Some((self.get_menu_commands().len(), &mut self.menu_list_state)),
            ScrollTarget::FolderMenu => Some((Self::get_folder_menu_commands().len(), &mut self.folder_menu_list_state)),
            ScrollTarget::Help => Some((Self::get_help_items().len(), &mut self.help_list_state)),
            ScrollTarget::History => Some(self.history_list()),
            ScrollTarget::Suggestions => {
                let count = self.active_path_input()?.suggestions.len();
                Some((count, &mut self.sug_list_state))
            }
            _ => None,
        }
    }

    /// Number of rows and the first visible one.
    fn scroll_position(&mut self, target: ScrollTarget) -> Option<(usize, usize)> {
        if let Some(view) = self.scroll_view(target) {
            return Some(view.position());
        }
        self.scroll_list(target).map(|(total, state)| (total, state.offset()))
    }

    /// Show the rows from `offset` on. The cursor of a list comes along when it would be out of sight.
    fn scroll_to_row(&mut self, target: ScrollTarget, offset: usize, visible: usize) {
        if let Some(view) = self.scroll_view(target) {
            return view.scroll_to_row(offset);
        }
        let Some((total, state)) = self.scroll_list(target).filter(|(total, _)| *total > 0 && visible > 0) else {
            return;
        };
        let offset = offset.min(total.saturating_sub(visible));
        let row = state.selected().unwrap_or(offset).clamp(offset, (offset + visible).min(total) - 1);
        state.select(Some(row));
        *state.offset_mut() = offset;
        self.set_list_cursor(target, row);
    }

    /// Lists whose cursor is kept outside their `ListState`.
    fn set_list_cursor(&mut self, target: ScrollTarget, row: usize) {
        match target {
            ScrollTarget::Tree => self.selected_item = row,
            ScrollTarget::ScanPaths => self.scan_selected = row,
            ScrollTarget::Suggestions => {
                if let Some(mode) = self.active_path_input() {
                    mode.selected_suggestion = Some(row);
                }
            }
            _ => {}
        }
    }

    /// The wheel: a text box scrolls, a list moves its cursor by `delta` rows.
    pub(super) fn scroll_by(&mut self, target: ScrollTarget, delta: isize) {
        if let Some(view) = self.scroll_view(target) {
            return view.scroll_by(delta * MOUSE_SCROLL_LINES as isize);
        }
        if target == ScrollTarget::Suggestions {
            if let Some(mode) = self.active_path_input() {
                mode.select_suggestion(delta);
            }
            return;
        }
        let Some((total, state)) = self.scroll_list(target).filter(|(total, _)| *total > 0) else {
            return;
        };
        let row = Self::moved_row(state.selected().unwrap_or(0), delta, total);
        state.select(Some(row));
        self.set_list_cursor(target, row);
    }

    pub(super) fn moved_row(row: usize, delta: isize, count: usize) -> usize {
        row.saturating_add_signed(delta).min(count.saturating_sub(1))
    }
}
