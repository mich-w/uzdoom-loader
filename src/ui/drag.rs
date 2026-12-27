//! Drag and drop in the addon list: a folder between other folders, an addon anywhere in the load order (outside
//! its folder it gets a header of its own). Nothing changes before the button is released; a line in the list and
//! the bottom border show where it would land.

use super::*;

/// The left button went down on `item` and hasn't been released.
pub(super) struct TreeDrag {
    item: TreeItem,
    /// Its row in the tree (`get_tree_items`), which doesn't change during a drag.
    source: usize,
    /// Screen row of the pointer, and where the button went down.
    row: u16,
    start_row: u16,
    /// The pointer has left its first row: a drag, not a click.
    active: bool,
    target: Option<DropTarget>,
    last_scroll: Instant,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct DropTarget {
    /// The drop line is drawn before this row of the tree.
    line: usize,
    to: DropTo,
    /// What releasing the button does, for the bottom border.
    tip: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DropTo {
    /// `Config::move_run_to`.
    Run { run: usize, gap: usize },
    /// `Config::move_addon_to`: before this place in the load order.
    Place(usize),
}

impl TreeDrag {
    pub(super) fn is_active(&self) -> bool {
        self.active
    }
}

/// Name of a tree item in the drag texts: the folder's own name, not its path.
fn short_name(item: &TreeItem) -> String {
    match item {
        TreeItem::File { label, .. } => label.clone(),
        TreeItem::Folder { name, .. } => {
            Path::new(name).file_name().map_or_else(|| name.clone(), |n| n.to_string_lossy().into_owned())
        }
    }
}

/// Where the item at `source` lands when it is dropped on `hover`: past it in the direction of the drag.
/// `None` where dropping changes nothing.
fn drop_target(config: &Config, items: &[TreeItem], source: usize, hover: usize) -> Option<DropTarget> {
    if config.order_view {
        return order_view_target(config, items, source, hover);
    }
    let is_header = |i: &usize| matches!(items[*i], TreeItem::Folder { .. });
    let headers: Vec<usize> = (0..items.len()).filter(is_header).collect();
    let run_of = |index: usize| headers.partition_point(|h| *h <= index).checked_sub(1);
    let (run, hover_run) = (run_of(source)?, run_of(hover)?);
    let after = hover > source;
    let side = if after { "after" } else { "before" };
    let TreeItem::File { name, label, .. } = &items[source] else {
        if run == hover_run {
            return None;
        }
        let gap = if after { hover_run + 1 } else { hover_run };
        return Some(DropTarget {
            line: headers.get(gap).copied().unwrap_or(items.len()),
            to: DropTo::Run { run, gap },
            tip: format!("move {} {} {}", short_name(&items[source]), side, short_name(&items[headers[hover_run]])),
        });
    };

    // An addon goes anywhere in the load order. Each header is one of the runs.
    let runs = config.folder_runs();
    let place_of = |key: &String| config.addon_order.iter().position(|k| k == key);
    let from = place_of(name)?;
    let place = match &items[hover] {
        TreeItem::File { name, .. } => place_of(name)? + usize::from(after),
        // Past a collapsed folder as a whole; an open one is entered row by row.
        TreeItem::Folder { expanded: false, .. } if after => runs.get(hover_run)?.1.end,
        TreeItem::Folder { .. } => runs.get(hover_run)?.1.start,
    };
    if place == from || place == from + 1 {
        return None;
    }

    // Between two folders it joins the one it belongs to, or gets a header of its own there.
    let own = &runs.get(run)?.0;
    let is_own = |run: Option<usize>| run.and_then(|r| runs.get(r)).is_some_and(|(folder, _)| folder == own);
    let next = runs.partition_point(|(_, range)| range.start < place);
    let previous = next.checked_sub(1);
    let next_header = headers.get(next).copied().unwrap_or(items.len());
    let inside = previous.filter(|r| place < runs[*r].1.end);
    let line = match inside {
        Some(run) => headers[run] + 1 + place - runs[run].1.start,
        None if !is_own(previous) && is_own(Some(next)) => next_header + 1,
        None => next_header,
    };
    let beside = |line: usize| short_name(&items[if after { line - 1 } else { line }]);
    let folder = |run: usize| short_name(&items[headers[run]]);
    let tip = match inside {
        _ if is_own(inside) => format!("move {} {} {}", label, side, beside(line)),
        Some(run) => format!("load {} {} {}, splitting {}", label, side, beside(line), folder(run)),
        None if is_own(previous) => format!("move {} after {}", label, short_name(&items[line - 1])),
        None if is_own(Some(next)) => format!("move {} before {}", label, short_name(&items[line])),
        None => {
            let neighbour = if after { previous? } else { next };
            format!("load {} {} {} (the file stays in {})", label, side, folder(neighbour), folder(run))
        }
    };
    Some(DropTarget { line, to: DropTo::Place(place), tip })
}

/// `drop_target` in the load order view, where every row is an addon.
fn order_view_target(config: &Config, items: &[TreeItem], source: usize, hover: usize) -> Option<DropTarget> {
    let (TreeItem::File { label, .. }, TreeItem::File { name: other, label: other_label, .. }) = (&items[source], &items[hover])
    else {
        return None;
    };
    let after = hover > source;
    (hover != source).then_some(())?;
    let place = config.addon_order.iter().position(|k| k == other)? + usize::from(after);
    Some(DropTarget {
        line: hover + usize::from(after),
        to: DropTo::Place(place),
        tip: format!("load {} {} {}", label, if after { "after" } else { "before" }, other_label),
    })
}

impl App {
    /// The button went down on tree row `source`: a drag starts if the pointer moves to another row.
    pub(super) fn start_tree_drag(&mut self, item: TreeItem, source: usize, row: u16) {
        self.tree_drag = Some(TreeDrag {
            item,
            source,
            row,
            start_row: row,
            active: false,
            target: None,
            last_scroll: Instant::now(),
        });
    }

    /// An addon or folder is being dragged (not just clicked).
    pub(super) fn is_dragging(&self) -> bool {
        self.tree_drag.as_ref().is_some_and(TreeDrag::is_active)
    }

    /// The pointer moved to screen row `row` with the button held.
    pub(super) fn drag_tree_to(&mut self, row: u16) {
        let Some(drag) = self.tree_drag.as_mut() else {
            return;
        };
        drag.row = row;
        if !drag.active {
            if row == drag.start_row {
                return;
            }
            if self.refuse_reorder_while_filtering() {
                self.tree_drag = None;
                return;
            }
            self.last_mouse_click = None;
            if let Some(drag) = self.tree_drag.as_mut() {
                drag.active = true;
            }
        }
        self.retarget_drag();
    }

    /// Work out the drop target from the pointer and what is on the screen (the drop line included).
    fn retarget_drag(&mut self) {
        let items = self.get_tree_items();
        let offset = self.list_state.offset();
        let (Some(drag), Some(area)) = (self.tree_drag.as_mut(), self.list_rect) else {
            return;
        };
        if area.height == 0 || items.get(drag.source).is_none() {
            return;
        }
        let row = drag.row.clamp(area.y, area.bottom() - 1);
        let mut index = (row - area.y) as usize + offset;
        if let Some(target) = &drag.target {
            if index == target.line {
                return; // on the drop line itself
            }
            index -= usize::from(index > target.line);
        }
        drag.target = drop_target(&self.config, &items, drag.source, index.min(items.len() - 1));
    }

    /// Scroll the list by `delta` rows under the drag, which keeps the cursor's row out of it.
    pub(super) fn scroll_drag(&mut self, delta: isize) {
        let height = self.list_rect.map_or(0, |r| r.height as usize);
        let line = usize::from(self.tree_drag.as_ref().is_some_and(|d| d.target.is_some()));
        let max = (self.get_tree_items().len() + line).saturating_sub(height);
        let offset = self.list_state.offset();
        let new = offset.saturating_add_signed(delta).min(max);
        if new != offset {
            *self.list_state.offset_mut() = new;
            self.retarget_drag();
        }
    }

    /// Every frame: scroll while the pointer is at (or past) the top or bottom row; drop a drag that
    /// something else interrupted.
    pub(super) fn update_drag(&mut self) {
        if self.popup.is_some() || self.current_tab != Tab::Addons {
            self.tree_drag = None;
        }
        let (Some(drag), Some(area)) = (self.tree_drag.as_mut().filter(|d| d.active), self.list_rect) else {
            return;
        };
        let delta = if drag.row <= area.y {
            -1
        } else if drag.row.saturating_add(1) >= area.bottom() {
            1
        } else {
            return;
        };
        if drag.last_scroll.elapsed() >= Duration::from_millis(DRAG_SCROLL_MS) {
            drag.last_scroll = Instant::now();
            self.scroll_drag(delta);
        }
    }

    /// The button was released: move the dragged item to the drop line, if there is one.
    pub(super) fn finish_tree_drag(&mut self) {
        let Some(TreeDrag { item, source, active: true, target: Some(target), .. }) = self.tree_drag.take() else {
            return;
        };
        if self.popup.is_some() || self.get_tree_items().get(source) != Some(&item) {
            return;
        }
        self.remember(format!("move {}", short_name(&item)));
        match (&item, target.to) {
            (TreeItem::Folder { .. }, DropTo::Run { run, gap }) => {
                if let Some(run) = self.config.move_run_to(run, gap) {
                    self.select_run(run);
                }
            }
            (TreeItem::File { name, .. }, DropTo::Place(place)) => {
                let anchor = self.cursor_anchor();
                self.config.move_addon_to(name, place);
                self.reselect(anchor);
            }
            _ => {}
        }
    }

    /// Drawing: the tree row the drop line goes before, and the dragged row.
    pub(super) fn drag_rows(&self) -> Option<(Option<usize>, usize)> {
        let drag = self.tree_drag.as_ref().filter(|d| d.active)?;
        Some((drag.target.as_ref().map(|t| t.line), drag.source))
    }

    /// What releasing the button would do, for the bottom border of the list.
    pub(super) fn drag_tip(&self) -> Option<String> {
        let drag = self.tree_drag.as_ref().filter(|d| d.active)?;
        let name = short_name(&drag.item);
        Some(match (&drag.target, &drag.item) {
            (Some(target), _) => format!(" Release to {}. [Esc]Cancel ", target.tip),
            (None, TreeItem::Folder { .. }) => format!(" Drag {} onto another folder to move it there. [Esc]Cancel ", name),
            (None, TreeItem::File { .. }) => format!(" Drag {} up or down to where it should load. [Esc]Cancel ", name),
        })
    }
}
