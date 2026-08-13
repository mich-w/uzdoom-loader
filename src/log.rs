use std::fs::OpenOptions;
use std::path::PathBuf;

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
        use std::io::Write;
        writeln!(guard, "[===== New Session =====]").ok();
    }
    
    Some((path, mutex))
}
