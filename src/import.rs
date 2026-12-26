//! Import a setup from a game launch command (typed, pasted or in a script) or from an engine log.
//!
//! A command like `prime-run flatpak run org.zdoom.UZDoom -iwad doom2.wad -file a.pk3 b.pk3 +map MAP01`
//! gives the executable, pre args, IWAD, skill, warp, the addons in load order, and post args. An engine
//! log (the Console's `game.log`, or GZDoom's own `+logfile`) lists every loaded file as
//! `adding <path>, <n> lumps`: the IWAD, then the addons; the engine's own files are skipped.

use std::path::{Path, PathBuf};

use crate::engine::{flatpak_engine, FLATPAK_PREFIX};
use crate::platform;
use crate::utils::KNOWN_ENGINES;

/// A setup read from a command or a log. `None` fields are not part of the source and stay as they are.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Imported {
    /// What the setup was read from ("launch command", "engine log").
    pub source: String,
    pub executable: Option<String>,
    pub pre_args: Option<String>,
    pub post_args: Option<String>,
    pub iwad: Option<String>,
    pub skill: Option<Option<u8>>,
    pub warp: Option<String>,
    /// Addon files in load order.
    pub files: Vec<PathBuf>,
    /// The folder a command's relative paths were resolved from (the script's folder or the current
    /// directory); `None` for a log, which has absolute paths.
    pub base_dir: Option<PathBuf>,
    /// Relative paths that weren't in `base_dir` and were found elsewhere
    /// (`Config::locate_imported_files`).
    pub located: Vec<Located>,
}

/// A relative path of a command found among the addons or under the scan paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Located {
    /// The path as the command gave it.
    pub given: String,
    /// The file used: a known addon first, else the first file found.
    pub path: PathBuf,
    /// How many files matched.
    pub matches: usize,
}

/// Read `input`: an existing file (a script with a launch command, or an engine log; the path may be
/// shell-quoted) or a command. Relative paths are taken from `cwd`.
pub fn parse_source(input: &str, cwd: &Path) -> Result<Imported, String> {
    let input = input.trim();
    if input.is_empty() {
        return Err("Nothing to import: type a launch command or the path of a script or log".to_string());
    }
    let file = (!input.contains('\n'))
        .then(|| match platform::split(input).as_deref() {
            Some([one]) => Some(crate::input::expand_path(one)),
            _ => None,
        })
        .flatten()
        .or_else(|| Some(crate::input::expand_path(input)))
        .filter(|p| !input.contains('\n') && p.is_file());
    if let Some(path) = file {
        let bytes = std::fs::read(&path).map_err(|e| format!("Can't read {}: {}", path.display(), e))?;
        let text = String::from_utf8_lossy(&bytes);
        let dir = path.parent().unwrap_or(cwd);
        return parse_log(&text).map_or_else(|| parse_command(&text, dir), Ok);
    }
    parse_command(input, cwd)
}

/// Files an engine loads itself: its own resource files (in a Flatpak, everything under `/app`) and
/// autoload folders. They aren't addons.
fn is_engine_file(path: &Path) -> bool {
    const RESOURCES: [&str; 5] = ["lights.pk3", "brightmaps.pk3", "game_support.pk3", "game_widescreen_gfx.pk3", "zd_extra.pk3"];
    let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    path.starts_with("/app")
        || RESOURCES.contains(&name.as_str())
        || KNOWN_ENGINES.iter().any(|e| name == format!("{}.pk3", e))
        || path.components().any(|c| c.as_os_str().eq_ignore_ascii_case("autoload"))
}

/// The setup in an engine log, or `None` when it lists no loaded files. Files a Flatpak engine got
/// through the document portal are mapped back to their real paths when the portal knows them.
pub fn parse_log(text: &str) -> Option<Imported> {
    let mut loaded: Vec<PathBuf> = text
        .lines()
        .map(crate::ansi::strip)
        .filter_map(|line| {
            if let Some(patch) = line.trim().strip_prefix("Adding dehacked patch ") {
                return Some(PathBuf::from(patch));
            }
            let rest = line.trim().strip_prefix("adding ")?;
            let (path, lumps) = rest.rsplit_once(", ")?;
            lumps.strip_suffix(" lumps").filter(|n| n.parse::<u64>().is_ok())?;
            Some(PathBuf::from(path))
        })
        .collect();
    if loaded.is_empty() {
        return None;
    }
    let ids: Vec<String> = loaded.iter().filter_map(|p| crate::engine::portal_doc_id(p)).collect();
    let host = crate::engine::portal_host_paths(&ids);
    for path in loaded.iter_mut() {
        if let Some(real) = crate::engine::portal_doc_id(path).and_then(|id| host.get(&id)) {
            *path = real.clone();
        }
        if cfg!(windows) {
            // The engine writes `C:/Doom/a.pk3`: the same spelling as everywhere else here.
            *path = path.components().collect();
        }
    }
    // Files before the IWAD are the engine's own (and resources it loads for that IWAD).
    let iwad_index = loaded.iter().position(|p| is_iwad_name(p));
    let after_iwad = iwad_index.map_or(0, |i| i + 1);
    let files = loaded[after_iwad..].iter().filter(|p| !is_engine_file(p)).cloned().collect();
    // An IWAD inside a Flatpak (`/app/...`) only exists there: the engine finds it by its name.
    let iwad = iwad_index.map(|i| &loaded[i]).map(|p| match p.starts_with("/app") {
        true => p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        false => p.to_string_lossy().into_owned(),
    });
    Some(Imported { source: "engine log".to_string(), iwad, files, ..Imported::default() })
}

fn is_iwad_name(path: &Path) -> bool {
    crate::iwad::is_iwad(path) || crate::iwad::is_known_iwad_name(path)
}

/// The shell statements in `text`: lines (`\` continuations joined, comments and a leading `$ ` or
/// `[FAKE] ` dropped) split at `;`, `&&`, `||`, `|` and `&`, without leading shell keywords. A line
/// that can't be split (unmatched quote) is an `Err` with its text.
fn statements(text: &str) -> Vec<Result<Vec<String>, String>> {
    let joined = platform::join_continued_lines(text);
    let mut out = Vec::new();
    for line in joined.lines().map(str::trim) {
        let line = line.strip_prefix("$ ").unwrap_or(line);
        let line = line.strip_prefix("[FAKE] ").unwrap_or(line);
        if line.is_empty() || is_comment(line) {
            continue;
        }
        let Some(tokens) = platform::split(line) else {
            out.push(Err(line.to_string()));
            continue;
        };
        let mut current: Vec<String> = Vec::new();
        for token in tokens {
            let (word, ends) = match token.as_str() {
                ";" | "&&" | "||" | "|" | "&" => (None, true),
                t if t.len() > 1 && t.ends_with(';') => (Some(t[..t.len() - 1].to_string()), true),
                _ => (Some(token), false),
            };
            current.extend(word);
            if ends {
                out.push(Ok(std::mem::take(&mut current)));
            }
        }
        out.push(Ok(current));
    }
    out.into_iter()
        .map(|s| {
            s.map(|mut tokens| {
                const SKIP: [&str; 9] = ["then", "do", "else", "{", "(", "exec", "env", "command", "builtin"];
                while tokens.first().is_some_and(|t| SKIP.contains(&t.as_str())) {
                    tokens.remove(0);
                }
                if cfg!(windows) {
                    drop_start(&mut tokens);
                }
                tokens
            })
        })
        .filter(|s| s.as_ref().map_or(true, |t| !t.is_empty()))
        .collect()
}

fn is_comment(line: &str) -> bool {
    let batch = || {
        let line = line.trim_start_matches('@').to_ascii_lowercase();
        line.starts_with("::") || line == "rem" || line.starts_with("rem ")
    };
    line.starts_with('#') || cfg!(windows) && batch()
}

/// Drop `call` and `start "title" /options` before the program of a Windows command.
fn drop_start(tokens: &mut Vec<String>) {
    let is = |t: &String, word: &str| t.trim_start_matches('@').eq_ignore_ascii_case(word);
    if tokens.first().is_some_and(|t| is(t, "call")) {
        tokens.remove(0);
    }
    if tokens.first().is_some_and(|t| is(t, "start")) {
        let options = tokens[1..].iter().take_while(|t| t.is_empty() || t.starts_with('/')).count();
        let program = known_engine_index(tokens).unwrap_or(1 + options);
        tokens.drain(..program);
    }
}

/// A batch file's `%~dp0` (its own folder) and `%NAME%` variables replaced; unknown ones stay.
pub fn expand_batch_variables(text: &str, dir: &Path) -> String {
    let text = text.replace("%~dp0", &format!("{}\\", dir.display()));
    let mut parts = text.split('%');
    let mut out = parts.next().unwrap_or_default().to_string();
    // Whether the text before `part` ended with a `%` that can open a name.
    let mut opens = true;
    for part in parts {
        match std::env::var(part).ok().filter(|_| opens && !part.is_empty()) {
            Some(value) => {
                out.push_str(&value);
                opens = false;
            }
            None => {
                if opens {
                    out.push('%');
                }
                out.push_str(part);
                opens = true;
            }
        }
    }
    out
}

/// Several lines as one: each line re-quoted on its own (so a comment can't swallow the next line),
/// joined with ` ; `; comment and blank lines dropped. `parse_command` reads it back as statements.
pub fn script_to_line(text: &str) -> String {
    let joined = platform::join_continued_lines(text);
    joined
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !is_comment(l))
        .map(|line| match platform::split(line) {
            Some(tokens) => tokens
                .iter()
                .map(|t| match t.as_str() {
                    ";" | "&&" | "||" | "|" | "&" => t.clone(),
                    _ => platform::quote(t),
                })
                .collect::<Vec<_>>()
                .join(" "),
            None => line.to_string(),
        })
        .collect::<Vec<_>>()
        .join(" ; ")
}

/// The setup in a launch command. In a script, the last statement that runs a known engine (or
/// `flatpak run`) is used, else the last one that loads files, else the last one; `cd` before it
/// changes where relative paths are read from.
pub fn parse_command(text: &str, cwd: &Path) -> Result<Imported, String> {
    let expanded = if cfg!(windows) { expand_batch_variables(text, cwd) } else { text.to_string() };
    let statements = statements(&expanded);
    let loads_files = |t: &Vec<String>| {
        t.iter().any(|a| {
            let a = a.to_ascii_lowercase();
            a == "-file" || a == "-iwad" || a.ends_with(".wad") || a.ends_with(".pk3")
        })
    };
    let chosen = statements
        .iter()
        .rposition(|s| s.as_ref().is_ok_and(|t| known_engine_index(t).is_some()))
        .or_else(|| statements.iter().rposition(|s| s.as_ref().is_ok_and(loads_files)))
        .or_else(|| statements.len().checked_sub(1))
        .ok_or("Nothing to import")?;
    let tokens = match &statements[chosen] {
        Ok(tokens) => tokens.clone(),
        Err(line) => return Err(format!("Can't split the command (unmatched quote?): {}", line)),
    };
    let line = tokens.iter().map(|t| platform::quote(t)).collect::<Vec<_>>().join(" ");
    let Some(engine) = known_engine_index(&tokens).or_else(|| fallback_engine_index(&tokens)) else {
        return Err(format!("No game executable found in: {}", line));
    };

    // `cd` before the command: relative paths are read from there.
    let mut dir = cwd.to_path_buf();
    for tokens in statements[..chosen].iter().flatten() {
        if !matches!(tokens.first().map(String::as_str), Some("cd" | "pushd")) {
            continue;
        }
        // `cd /d D:\Games` on Windows.
        match tokens[1..].iter().map(String::as_str).find(|t| !(cfg!(windows) && t.eq_ignore_ascii_case("/d"))) {
            None | Some("~") => dir = crate::input::expand_path("~"),
            // cd "$(dirname "$0")" and the like: the script's folder.
            Some(t) if t.contains("$0") || t.contains("${0") => dir = cwd.to_path_buf(),
            Some(t) if t.contains('$') || t == "-" => {}
            Some(t) => dir = resolve(t, &dir),
        }
    }

    let (executable, args_start) = if is_flatpak(&tokens[engine]) {
        let (app_id, next) = flatpak_app_id(&tokens, engine).ok_or("flatpak run without an app id")?;
        (format!("{}{}", FLATPAK_PREFIX, app_id), next)
    } else {
        (resolve_program(&tokens[engine], &dir), engine + 1)
    };
    let pre: Vec<String> = tokens[..engine]
        .iter()
        .map(|t| if is_env_assignment(t) { t.clone() } else { resolve_program(t, &dir) })
        .collect();

    let mut imported = Imported {
        source: "launch command".to_string(),
        executable: Some(executable),
        pre_args: Some(join(pre.iter().collect())),
        iwad: Some(String::new()),
        skill: Some(None),
        warp: Some(String::new()),
        base_dir: Some(dir.clone()),
        ..Imported::default()
    };
    let args: Vec<&String> = tokens[args_start..].iter().filter(|t| !t.starts_with("@@")).collect();
    let is_option = |t: &str| t.starts_with('-') || t.starts_with('+');
    let mut post: Vec<&String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        let values: Vec<&String> = args[i + 1..].iter().take_while(|t| !is_option(t)).copied().collect();
        match arg.to_ascii_lowercase().as_str() {
            "-iwad" if !values.is_empty() => {
                let iwad = resolve(values[0], &dir);
                imported.iwad = Some(if iwad.exists() { iwad.to_string_lossy().into_owned() } else { values[0].clone() });
                // Anything else after the IWAD name is loaded like -file.
                imported.files.extend(values[1..].iter().map(|v| resolve(v, &dir)));
            }
            "-file" => imported.files.extend(values.iter().map(|v| resolve(v, &dir))),
            // Patches are addons here; ones the loader wouldn't take as an addon stay post args.
            "-deh" | "-bex" if values.iter().all(|v| crate::utils::has_extension(Path::new(v), crate::types::PATCH_EXTENSIONS)) => {
                imported.files.extend(values.iter().map(|v| resolve(v, &dir)));
            }
            "-skill" if !values.is_empty() => {
                imported.skill = Some(values[0].parse::<u8>().ok().filter(|s| (1..=5).contains(s)));
            }
            "-warp" if !values.is_empty() => {
                imported.warp = Some(values.iter().take(2).map(|v| v.as_str()).collect::<Vec<_>>().join(" "));
            }
            _ if !is_option(arg) => {
                // Bare files load like -file.
                imported.files.push(resolve(arg, &dir));
                i += 1;
                continue;
            }
            _ => {
                post.push(args[i]);
                post.extend(values.iter());
            }
        }
        i += 1 + values.len();
    }
    imported.post_args = Some(join(post));
    Ok(imported)
}

/// A path from a command: `~`, `$HOME` and absolute paths as they are, relative ones from `dir`.
fn resolve(s: &str, dir: &Path) -> PathBuf {
    let s = match s.strip_prefix("$HOME").or_else(|| s.strip_prefix("${HOME}")) {
        Some(rest) if rest.is_empty() || rest.starts_with(std::path::is_separator) => format!("~{}", rest),
        _ => s.to_string(),
    };
    if s.starts_with('~') || Path::new(&s).is_absolute() {
        crate::input::expand_path(&s)
    } else {
        // Joining keeps `./`; collecting the components drops it.
        dir.join(s).components().collect()
    }
}

/// A program: a relative path (`./gzdoom`, `bin/run`) from `dir`; a bare name stays for `PATH`.
fn resolve_program(program: &str, dir: &Path) -> String {
    if platform::is_path(program) && !program.starts_with('-') {
        resolve(program, dir).to_string_lossy().into_owned()
    } else {
        program.to_string()
    }
}

fn is_flatpak(token: &str) -> bool {
    Path::new(token).file_name().is_some_and(|n| n == "flatpak")
}

/// The app id of `flatpak [options] run [options] <app id>` starting at `flatpak`, and the index after it.
fn flatpak_app_id(tokens: &[String], flatpak: usize) -> Option<(String, usize)> {
    // `flatpak run` options that take a separate value (`--branch stable`).
    const WITH_VALUE: [&str; 30] = [
        "--arch", "--branch", "--command", "--cwd", "--runtime", "--runtime-version", "--commit", "--runtime-commit",
        "--app-path", "--usr-path", "--instance-id-fd", "--parent-pid", "--env", "--unset-env", "--env-fd",
        "--filesystem", "--nofilesystem", "--socket", "--nosocket", "--device", "--nodevice", "--share",
        "--unshare", "--talk-name", "--no-talk-name", "--own-name", "--system-talk-name", "--persist",
        "--add-policy", "--remove-policy",
    ];
    let run = flatpak + 1 + tokens[flatpak + 1..].iter().position(|t| t == "run")?;
    let mut i = run + 1;
    while let Some(t) = tokens.get(i).filter(|t| t.starts_with('-')) {
        i += if WITH_VALUE.contains(&t.as_str()) { 2 } else { 1 };
    }
    tokens.get(i).map(|id| (id.clone(), i + 1))
}

/// Index of a known game executable in `tokens`: `flatpak ... run`, a known engine name or path, or a
/// Flatpak app id of one.
fn known_engine_index(tokens: &[String]) -> Option<usize> {
    let is_engine = |t: &String| {
        let name = Path::new(t).file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        let name = name.strip_suffix(".exe").unwrap_or(&name).to_string();
        KNOWN_ENGINES.contains(&name.as_str()) || flatpak_engine(t).is_some()
    };
    tokens
        .iter()
        .enumerate()
        .position(|(i, t)| (is_flatpak(t) && tokens[i + 1..].iter().any(|n| n == "run")) || is_engine(t))
}

/// For an unknown engine: the last program before the first option.
fn fallback_engine_index(tokens: &[String]) -> Option<usize> {
    let programs = tokens
        .iter()
        .take_while(|t| !t.starts_with('-') && !t.starts_with('+'))
        .filter(|t| !is_env_assignment(t) && !t.ends_with(".wad") && !t.ends_with(".pk3"))
        .count();
    let env = tokens.iter().take_while(|t| is_env_assignment(t)).count();
    (programs > 0).then(|| env + programs - 1)
}
fn is_env_assignment(token: &str) -> bool {
    token.split_once('=').is_some_and(|(name, _)| {
        let mut chars = name.chars();
        chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

/// Tokens back into one shell-quoted string (`NAME=value` keeps its name unquoted).
fn join(tokens: Vec<&String>) -> String {
    let quote = platform::quote;
    tokens
        .iter()
        .map(|t| match t.split_once('=') {
            Some((name, value)) if is_env_assignment(t) => format!("{}={}", name, quote(value)),
            _ => quote(t),
        })
        .collect::<Vec<_>>()
        .join(" ")
}
