use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

/// Set while the TUI owns the terminal; stderr logging is dropped then so it can't corrupt the screen.
pub static TUI_ACTIVE: AtomicBool = AtomicBool::new(false);

pub fn log_file_path() -> Option<PathBuf> {
    let exe_path = std::fs::canonicalize(std::env::current_exe().ok()?).ok()?;
    let dir = exe_path.parent()?;
    Some(dir.join("uzdoom-loader.log"))
}

pub fn init_log_file() -> Option<(PathBuf, std::sync::Mutex<std::fs::File>)> {
    let path = log_file_path()?;
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .ok()?;
    let mutex = std::sync::Mutex::new(file);

    {
        let mut guard = mutex.lock().ok()?;
        writeln!(guard, "[===== New Session =====]").ok();
    }

    Some((path, mutex))
}

/// Where the launched game's stdout/stderr is written (and followed by the Console tab):
/// `$XDG_STATE_HOME/uzdoom-loader/game.log`, falling back to `~/.local/state`, then the temp dir.
pub fn game_log_path() -> PathBuf {
    let state_dir = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
        .unwrap_or_else(std::env::temp_dir);
    state_dir.join("uzdoom-loader").join("game.log")
}

/// Log writer for stderr that discards output while `TUI_ACTIVE` is set.
pub struct StderrUnlessTui;

impl Write for StderrUnlessTui {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if TUI_ACTIVE.load(Ordering::Relaxed) {
            Ok(buf.len())
        } else {
            io::stderr().write(buf)
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        io::stderr().flush()
    }
}
