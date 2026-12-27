use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

static LOG_FILE: OnceLock<Mutex<Option<File>>> = OnceLock::new();

pub fn setup_logging() {
    let _ = LOG_FILE.get_or_init(|| Mutex::new(open_log_file()));
}

fn open_log_file() -> Option<File> {
    let dir = super::constants::app_data_dir().join("logs");
    fs::create_dir_all(&dir).ok()?;
    let path = dir.join("app.log");
    rotate_if_needed(&path);
    OpenOptions::new().create(true).append(true).open(path).ok()
}

fn rotate_if_needed(path: &PathBuf) {
    let max = 512 * 1024;
    if let Ok(meta) = fs::metadata(path)
        && meta.len() >= max
    {
        for i in (1..=3).rev() {
            let from = if i == 1 {
                path.clone()
            } else {
                path.with_extension(format!("log.{}", i - 1))
            };
            let to = path.with_extension(format!("log.{}", i));
            if from.exists() {
                let _ = fs::remove_file(&to);
                let _ = fs::rename(from, to);
            }
        }
    }
}

pub fn log(level: &str, message: &str) {
    let line = format!(
        "{} [{}] {}\n",
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
        level,
        message
    );
    let _ = std::io::stdout().write_all(line.as_bytes());
    if let Some(lock) = LOG_FILE.get()
        && let Ok(mut guard) = lock.lock()
    {
        if guard.is_none() {
            *guard = open_log_file();
        }
        if let Some(file) = guard.as_mut() {
            let _ = file.write_all(line.as_bytes());
        }
    }
}

pub fn info(message: impl AsRef<str>) {
    log("INFO", message.as_ref());
}

pub fn warn(message: impl AsRef<str>) {
    log("WARNING", message.as_ref());
}

pub fn error(message: impl AsRef<str>) {
    log("ERROR", message.as_ref());
}

pub fn debug(message: impl AsRef<str>) {
    log("DEBUG", message.as_ref());
}
