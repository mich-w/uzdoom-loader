//! Import a setup from a game launch command (typed, pasted or in a script) or from an engine log.
//!
//! A command like `prime-run flatpak run org.zdoom.UZDoom -iwad doom2.wad -file a.pk3 b.pk3 +map MAP01`
//! gives the executable, pre args, IWAD, skill, warp, the addons in load order, and post args. An engine
//! log (the Console's `game.log`, or GZDoom's own `+logfile`) lists every loaded file as
//! `adding <path>, <n> lumps`: the IWAD, then the addons; the engine's own files are skipped.

use std::path::{Path, PathBuf};

use crate::engine::{flatpak_engine, FLATPAK_PREFIX};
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

/// Read `input`: an existing file (a script with a launch command, or an engine log) or a command.
/// Relative paths are taken from `cwd`.
pub fn parse_source(input: &str, cwd: &Path) -> Result<Imported, String> {
    let input = input.trim();
    if input.is_empty() {
        return Err("Nothing to import: type a launch command or the path of a script or log".to_string());
    }
    let path = crate::input::expand_path(input);
    if !input.contains('\n') && path.is_file() {
        let bytes = std::fs::read(&path).map_err(|e| format!("Can't read {}: {}", path.display(), e))?;
        let text = String::from_utf8_lossy(&bytes);
        let dir = path.parent().unwrap_or(cwd);
        return parse_log(&text).map_or_else(|| parse_command(&text, dir), Ok);
    }
    parse_command(input, cwd)
}

/// The setup in an engine log, or `None` when it lists no loaded files.
pub fn parse_log(text: &str) -> Option<Imported> {
    let loaded: Vec<PathBuf> = text
        .lines()
        .map(crate::ansi::strip)
        .filter_map(|line| {
            let rest = line.trim().strip_prefix("adding ")?;
            let (path, lumps) = rest.rsplit_once(", ")?;
            lumps.strip_suffix(" lumps").filter(|n| n.parse::<u64>().is_ok())?;
            Some(PathBuf::from(path))
        })
        .collect();
    let engine_dir = loaded.first()?.parent().map(Path::to_path_buf);
    // Files before the IWAD are the engine's own (and resources it loads for that IWAD).
    let iwad_index = loaded.iter().position(|p| is_iwad_name(p));
    let after_iwad = iwad_index.map_or(0, |i| i + 1);
    let files = loaded[after_iwad..]
        .iter()
        .filter(|p| p.parent().map(Path::to_path_buf) != engine_dir)
        .cloned()
        .collect();
    Some(Imported {
        source: "engine log".to_string(),
        iwad: iwad_index.map(|i| loaded[i].to_string_lossy().into_owned()),
        files,
        ..Imported::default()
    })
}

fn is_iwad_name(path: &Path) -> bool {
    crate::iwad::is_iwad(path) || crate::iwad::is_known_iwad_name(path)
}

/// The setup in a launch command. In a script, the last line that runs an engine is used (`\` line
/// continuations are joined; a leading `exec`, `$ ` or `[FAKE] ` is skipped).
pub fn parse_command(text: &str, cwd: &Path) -> Result<Imported, String> {
    let joined = text.replace("\\\r\n", " ").replace("\\\n", " ");
    let line = joined
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .rfind(|l| shlex::split(l).is_some_and(|tokens| engine_index(&tokens).is_some()))
        .or_else(|| joined.lines().map(str::trim).find(|l| !l.is_empty()))
        .ok_or("Nothing to import")?;
    let line = line.strip_prefix("$ ").unwrap_or(line);
    let line = line.strip_prefix("[FAKE] ").unwrap_or(line);
    let mut tokens = shlex::split(line).ok_or_else(|| format!("Can't split the command (unmatched quote?): {}", line))?;
    while tokens.first().is_some_and(|t| t == "exec" || t == "env") {
        tokens.remove(0);
    }

    let Some(engine) = engine_index(&tokens) else {
        return Err(format!("No game executable found in: {}", line));
    };
    let pre: Vec<&String> = tokens[..engine].iter().collect();
    let (executable, args_start) = if tokens[engine] == "flatpak" {
        // flatpak run [--options] <app id> args...
        let mut i = engine + 1;
        while i < tokens.len() && (tokens[i] == "run" || tokens[i].starts_with("--")) {
            i += 1;
        }
        let app_id = tokens.get(i).ok_or("flatpak run without an app id")?;
        (format!("{}{}", FLATPAK_PREFIX, app_id), i + 1)
    } else {
        (tokens[engine].clone(), engine + 1)
    };

    let mut imported = Imported {
        source: "launch command".to_string(),
        executable: Some(executable),
        pre_args: Some(join(pre)),
        iwad: Some(String::new()),
        skill: Some(None),
        warp: Some(String::new()),
        base_dir: Some(cwd.to_path_buf()),
        ..Imported::default()
    };
    // `~` and absolute paths as they are; relative ones from `cwd` (the script's folder).
    let resolve = |s: &str| -> PathBuf {
        if s.starts_with('~') || Path::new(s).is_absolute() {
            crate::input::expand_path(s)
        } else {
            cwd.join(s)
        }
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
                let iwad = resolve(values[0]);
                imported.iwad = Some(if iwad.exists() { iwad.to_string_lossy().into_owned() } else { values[0].clone() });
                // Anything else after the IWAD name is loaded like -file.
                imported.files.extend(values[1..].iter().map(|v| resolve(v)));
            }
            "-file" => imported.files.extend(values.iter().map(|v| resolve(v))),
            "-skill" if !values.is_empty() => {
                imported.skill = Some(values[0].parse::<u8>().ok().filter(|s| (1..=5).contains(s)));
            }
            "-warp" if !values.is_empty() => {
                imported.warp = Some(values.iter().take(2).map(|v| v.as_str()).collect::<Vec<_>>().join(" "));
            }
            _ if !is_option(arg) => {
                // Bare files load like -file.
                imported.files.push(resolve(arg));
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

/// Index of the game executable in `tokens`: `flatpak` (followed by `run`), a known engine name or
/// path, or a Flatpak app id of one; else the last program before the first option.
fn engine_index(tokens: &[String]) -> Option<usize> {
    let is_engine = |t: &String| {
        let name = Path::new(t).file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        let name = name.strip_suffix(".exe").unwrap_or(&name).to_string();
        KNOWN_ENGINES.contains(&name.as_str()) || flatpak_engine(t).is_some()
    };
    if let Some(i) = tokens
        .iter()
        .enumerate()
        .position(|(i, t)| (t == "flatpak" && tokens.get(i + 1).is_some_and(|n| n == "run")) || is_engine(t))
    {
        return Some(i);
    }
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
    let quote = |t: &str| shlex::try_quote(t).map(|q| q.into_owned()).unwrap_or_else(|_| t.to_string());
    tokens
        .iter()
        .map(|t| match t.split_once('=') {
            Some((name, value)) if is_env_assignment(t) => format!("{}={}", name, quote(value)),
            _ => quote(t),
        })
        .collect::<Vec<_>>()
        .join(" ")
}
