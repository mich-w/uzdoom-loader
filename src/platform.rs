//! What differs between Linux and Windows: the user's folders, how a program is found, how command
//! lines are split and quoted, and how a running game (with everything it started) is stopped.

use std::path::{is_separator, Path, PathBuf};
use std::process::{Child, Command};

/// The user's home folder: `$HOME`, on Windows `%USERPROFILE%`.
pub fn home_dir() -> Option<PathBuf> {
    env_dir(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
}

/// Folder for settings: `$XDG_CONFIG_HOME`, else `~/.config`, on Windows `%APPDATA%`.
pub fn config_home() -> Option<PathBuf> {
    base_dir("XDG_CONFIG_HOME", "APPDATA", ".config")
}

/// Folder for logs and history: `$XDG_STATE_HOME`, else `~/.local/state`, on Windows `%LOCALAPPDATA%`.
pub fn state_home() -> Option<PathBuf> {
    base_dir("XDG_STATE_HOME", "LOCALAPPDATA", ".local/state")
}

fn base_dir(xdg: &str, windows: &str, in_home: &str) -> Option<PathBuf> {
    env_dir(xdg)
        .filter(|p| p.is_absolute())
        .or_else(|| env_dir(windows).filter(|_| cfg!(windows)))
        .or_else(|| home_dir().map(|h| h.join(in_home)))
}

/// The folder an environment variable names, if it is set and not empty.
pub fn env_dir(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// `path` with symlinks resolved. On Windows without the `\\?\` prefix, which games and people don't expect.
pub fn canonicalize(path: &Path) -> std::io::Result<PathBuf> {
    let path = std::fs::canonicalize(path)?;
    Ok(match path.to_str().filter(|_| cfg!(windows)).and_then(without_verbatim_prefix) {
        Some(plain) => PathBuf::from(plain),
        None => path,
    })
}

/// `\\?\C:\x` as `C:\x` and `\\?\UNC\server\x` as `\\server\x`; `None` if the prefix has to stay
/// (paths too long without it) or isn't there.
pub fn without_verbatim_prefix(path: &str) -> Option<String> {
    const MAX_PATH: usize = 260;
    let rest = path.strip_prefix(r"\\?\")?;
    let plain = match rest.strip_prefix(r"UNC\") {
        Some(share) => format!(r"\\{}", share),
        None if rest.as_bytes().get(1) == Some(&b':') => rest.to_string(),
        None => return None,
    };
    (plain.encode_utf16().count() < MAX_PATH).then_some(plain)
}

/// Whether a program or IWAD is given as a path (`./gzdoom`, `C:\Doom\gzdoom.exe`) rather than a bare name.
pub fn is_path(name: &str) -> bool {
    name.contains(is_separator)
}

/// The executable file `path` stands for: itself, or on Windows with an extension of `%PATHEXT%` added.
pub fn executable_file(path: &Path) -> Option<PathBuf> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        path.metadata()
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            .then(|| path.to_path_buf())
    }
    #[cfg(windows)]
    {
        let extensions = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_string());
        let mut extensions = extensions.split(';').filter(|e| !e.is_empty());
        let has_one = path.extension().is_some_and(|own| {
            extensions.clone().any(|e| e.trim_start_matches('.').eq_ignore_ascii_case(&own.to_string_lossy()))
        });
        if has_one && path.is_file() {
            return Some(path.to_path_buf());
        }
        extensions.find_map(|e| {
            let mut name = path.file_name()?.to_os_string();
            name.push(e.to_lowercase());
            Some(path.with_file_name(name)).filter(|p| p.is_file())
        })
    }
}

/// Split a command line into arguments like the system's shell, or `None` when a quote isn't closed.
pub fn split(line: &str) -> Option<Vec<String>> {
    if cfg!(windows) { split_windows(line) } else { shlex::split(line) }
}

/// Quote one argument so that `split` reads it back.
pub fn quote(arg: &str) -> String {
    if cfg!(windows) {
        quote_windows(arg)
    } else {
        shlex::try_quote(arg).map(|q| q.into_owned()).unwrap_or_else(|_| arg.to_string())
    }
}

/// `text` with lines that go on in the next one joined: they end with `\`, on Windows with `^`.
pub fn join_continued_lines(text: &str) -> String {
    let mark = if cfg!(windows) { '^' } else { '\\' };
    text.replace(&format!("{mark}\r\n"), " ").replace(&format!("{mark}\n"), " ")
}

/// Windows arguments: separated by blanks, `"..."` keeps blanks, `""` inside quotes is a quote. A
/// backslash is always itself, because it is what paths are made of (`"C:\Doom\"` is a whole argument).
pub fn split_windows(line: &str) -> Option<Vec<String>> {
    let mut args = Vec::new();
    let mut current: Option<String> = None;
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                current.get_or_insert_default().push('"');
            }
            '"' => {
                quoted = !quoted;
                current.get_or_insert_default();
            }
            c if c.is_whitespace() && !quoted => args.extend(current.take()),
            c => current.get_or_insert_default().push(c),
        }
    }
    args.extend(current);
    (!quoted).then_some(args)
}

pub fn quote_windows(arg: &str) -> String {
    let plain = !arg.is_empty() && !arg.contains(|c: char| c.is_whitespace() || "\"&|;<>^".contains(c));
    if plain { arg.to_string() } else { format!("\"{}\"", arg.replace('"', "\"\"")) }
}

/// Date and time of day (year, month, day, hour, minute) of a Unix time, in the local time zone.
pub fn local_time(secs: u64) -> Option<[i32; 5]> {
    let t = secs as libc::time_t;
    // SAFETY: only writes the tm we pass; a zeroed tm is a valid value.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    #[cfg(unix)]
    let ok = unsafe { !libc::localtime_r(&t, &mut tm).is_null() };
    #[cfg(windows)]
    let ok = unsafe { libc::localtime_s(&mut tm, &t) == 0 };
    ok.then_some([tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday, tm.tm_hour, tm.tm_min])
}

/// Start `command` so that it doesn't get the terminal's Ctrl+C, and can be stopped with all it starts.
pub fn detach(command: &mut Command) {
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(command, 0);
    #[cfg(windows)]
    {
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x200;
        std::os::windows::process::CommandExt::creation_flags(command, CREATE_NEW_PROCESS_GROUP);
    }
}

/// Stop a process started with `detach`, wrappers and anything they started included. First politely (SIGTERM;
/// on Windows its windows are asked to close), or with `force` right away.
pub fn stop(child: &mut Child, force: bool) {
    #[cfg(unix)]
    {
        // It leads its own process group, so the group id is its pid.
        // SAFETY: only sends a signal; a group that no longer exists gives ESRCH, which is fine.
        unsafe { libc::killpg(child.id() as libc::pid_t, if force { libc::SIGKILL } else { libc::SIGTERM }) };
    }
    #[cfg(windows)]
    {
        use std::process::Stdio;
        let system = env_dir("SystemRoot").map(|r| r.join("System32")).unwrap_or_default();
        let mut taskkill = Command::new(system.join("taskkill.exe"));
        taskkill.args(["/PID", &child.id().to_string(), "/T"]).args(force.then_some("/F"));
        let done = taskkill.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
        if force && !done.is_ok_and(|s| s.success()) {
            let _ = child.kill();
        }
    }
}

/// Whether something a process started is still running after it ended (on Windows that isn't known: no).
pub fn group_alive(child: &Child) -> bool {
    #[cfg(unix)]
    // SAFETY: signal 0 only checks that the group exists and may be signalled.
    return unsafe { libc::killpg(child.id() as libc::pid_t, 0) == 0 };
    #[cfg(windows)]
    {
        let _ = child;
        false
    }
}

/// Run `command` in place of this process; only returns when it can't be started. Windows can't replace a
/// process: there it is started and this one ends.
pub fn exec(mut command: Command) -> std::io::Error {
    #[cfg(unix)]
    return std::os::unix::process::CommandExt::exec(&mut command);
    #[cfg(windows)]
    match command.spawn() {
        Ok(_) => std::process::exit(0),
        Err(e) => e,
    }
}

/// A path from the bytes the system stores it as.
pub fn path_from_bytes(bytes: Vec<u8>) -> PathBuf {
    #[cfg(unix)]
    return PathBuf::from(<std::ffi::OsString as std::os::unix::ffi::OsStringExt>::from_vec(bytes));
    #[cfg(windows)]
    PathBuf::from(String::from_utf8_lossy(&bytes).into_owned())
}
