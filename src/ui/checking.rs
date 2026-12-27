//! Reading the addons before a check against a savegame: in threads, with a popup when it takes a moment.
//! What was read is remembered (`savegame::addon_scripts`), so mostly there is nothing to read.

use super::*;
use std::sync::atomic::AtomicUsize;

/// Addons being read.
#[derive(Debug)]
pub struct Checking {
    /// Finished files, of `total`.
    done: Arc<AtomicUsize>,
    total: usize,
    finished: mpsc::Receiver<()>,
    then: AfterReading,
}

/// What the addons are read for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AfterReading {
    /// Launch, or warn that the newest save won't load.
    Launch,
    /// Open the inspector for the save selected on the Saves tab.
    InspectSave,
    /// Play that save, or show in the inspector why it can't be.
    PlaySave,
}

impl App {
    /// Do `then` once the addons (and the files in `more`) are read: right away when that takes no time, else
    /// a popup shows the progress until `check_reading` goes on.
    pub(super) fn after_reading(&mut self, then: AfterReading, more: Vec<PathBuf>) {
        let addons = self.config.addons.values().map(|a| PathBuf::from(&a.path));
        let unread = crate::savegame::unread_scripts(addons.chain(more));
        if unread.is_empty() {
            return self.go_on(then);
        }
        let done = Arc::new(AtomicUsize::new(0));
        let total = unread.len();
        let (tx, finished) = mpsc::channel();
        let counter = Arc::clone(&done);
        thread::spawn(move || {
            crate::savegame::read_scripts(&unread, &counter);
            let _ = tx.send(());
        });
        match finished.recv_timeout(Duration::from_millis(CHECKING_GRACE_MS)) {
            Err(mpsc::RecvTimeoutError::Timeout) => {
                self.popup = Some(Popup::Checking(Checking { done, total, finished, then }));
            }
            _ => self.go_on(then),
        }
    }

    fn go_on(&mut self, then: AfterReading) {
        match then {
            AfterReading::Launch => self.launch_or_warn_now(),
            AfterReading::InspectSave => self.inspect_save_now(false),
            AfterReading::PlaySave => self.inspect_save_now(true),
        }
    }

    pub fn is_checking(&self) -> bool {
        matches!(self.popup, Some(Popup::Checking(_)))
    }

    /// Go on when the addons are read (the event loop calls this every frame).
    pub fn check_reading(&mut self) {
        let Some(Popup::Checking(checking)) = &self.popup else {
            return;
        };
        if matches!(checking.finished.try_recv(), Err(mpsc::TryRecvError::Empty)) {
            return;
        }
        let then = checking.then;
        self.popup = None;
        self.go_on(then);
    }

    /// `Esc` gives up what was going to happen; what is read by then stays remembered.
    pub(super) fn handle_checking_key(&mut self, key: KeyCode) {
        if key == KeyCode::Esc {
            self.popup = None;
        }
    }

    pub(super) fn render_checking(&mut self, f: &mut Frame) {
        let Some(Popup::Checking(checking)) = &self.popup else {
            return;
        };
        let what = match checking.then {
            AfterReading::Launch => "Checking whether your last save loads with these addons…",
            AfterReading::InspectSave | AfterReading::PlaySave => "Checking which addons the save needs…",
        };
        let progress = format!("{} of {} addons read", checking.done.load(Ordering::SeqCst), checking.total);
        let rect = f.area().centered(Constraint::Length(CHECKING_WIDTH), Constraint::Length(4));
        f.render_widget(ClearRect::new(rect), rect);
        self.add_click(f.area(), ClickTarget::Backdrop { closes: false });
        let title = Self::styled_title(" Checking - [Esc]Cancel ");
        self.add_hint_clicks(&title, rect.x + 1, rect.y, rect.right().saturating_sub(1));
        let block = Block::default().borders(Borders::ALL).title(title);
        f.render_widget(Paragraph::new(format!(" {}\n {}", what, progress)).block(block), rect);
    }
}
