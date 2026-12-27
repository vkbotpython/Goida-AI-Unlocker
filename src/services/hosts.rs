use std::collections::HashMap;
use std::fs;
use std::io::{self, Write};
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::http_client::{self, MAX_HOSTS_BODY};
use crate::core::constants::{
    COLOR_ERROR, COLOR_SUCCESS, HOSTS_BACKUP_PREFIX, hosts_backup_dir, hosts_path, hosts_source_url,
};
use crate::core::{localization, logging};
use crate::platform::run_command;

const MAX_BACKUPS: usize = 10;
const BACKUP_HEADER: &str = "# Goida AI Unlocker hosts backup\n";

fn extract_update_line(content: &[u8]) -> (String, String) {
    let text = String::from_utf8_lossy(content);
    for line in text.trim_start_matches('\u{feff}').lines().take(10) {
        for prefix in ["Последнее обновление:", "Last updated:"] {
            if let Some((_, date)) = line.split_once(prefix) {
                return (line.trim().to_owned(), date.trim().to_owned());
            }
        }
    }
    Default::default()
}

fn remote_update_line(provider: &str) -> (String, String) {
    type Cache = HashMap<String, (Instant, (String, String))>;
    static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(Mutex::default);
    let now = Instant::now();
    if let Ok(cache) = CACHE.lock()
        && let Some((ts, val)) = cache.get(provider)
        && now.duration_since(*ts) < Duration::from_secs(60)
    {
        return val.clone();
    }
    let result = http_client::fetch_prefix(hosts_source_url(provider))
        .as_deref()
        .map(extract_update_line)
        .unwrap_or_default();
    if let Ok(mut cache) = CACHE.lock() {
        cache.insert(provider.to_owned(), (now, result.clone()));
    }
    result
}

#[derive(Clone, Copy, Debug)]
pub enum RestoreMode {
    Backup,
    Clean,
}

#[derive(Clone, Debug)]
pub struct HostsStatusResult {
    pub key: String,
    pub color: String,
    pub date: String,
}

struct CachedHosts {
    modified: SystemTime,
    size: u64,
    text: String,
    provider: Option<&'static str>,
}

pub struct HostsManager {
    path: PathBuf,
    backup_dirs: Vec<PathBuf>,
    cache: Mutex<Option<CachedHosts>>,
}

fn normalize(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

pub fn backup_body(text: &str) -> &str {
    text.strip_prefix(BACKUP_HEADER)
        .and_then(|body| body.split_once("\n\n"))
        .map(|(_, entries)| entries)
        .unwrap_or(text)
}

fn installed_provider(text: &str) -> Option<&'static str> {
    let mut result = None;
    for line in text
        .lines()
        .map(str::trim)
        .filter(|line| !line.starts_with('#'))
    {
        if line.contains("dns.geohide.ru") {
            return Some("geohide");
        }
        if line.contains("dns.malw.link") {
            result = Some("dns.malw.link");
        }
    }
    result
}

fn has_mapping(text: &str) -> bool {
    text.trim_start_matches('\u{feff}').lines().any(|line| {
        let mut parts = line
            .split('#')
            .next()
            .unwrap_or_default()
            .split_whitespace();
        parts.next().is_some_and(|ip| ip.parse::<IpAddr>().is_ok()) && parts.next().is_some()
    })
}

fn list_backups(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            name.starts_with(HOSTS_BACKUP_PREFIX)
                && name.ends_with(".txt")
                && entry.file_type().is_ok_and(|t| t.is_file())
        })
        .map(|entry| entry.path())
        .collect()
}

fn newest_first(path: &Path) -> std::cmp::Reverse<SystemTime> {
    std::cmp::Reverse(
        path.metadata()
            .and_then(|m| m.modified())
            .unwrap_or(UNIX_EPOCH),
    )
}

impl HostsManager {
    pub fn new() -> Self {
        let mut backup_dirs = vec![hosts_backup_dir()];
        // On Unix the system temporary directory can be shared by unrelated users.
        #[cfg(windows)]
        backup_dirs.push(std::env::temp_dir().join("goida-ai-unlocker-backups"));
        for var in ["LOCALAPPDATA", "APPDATA"] {
            if let Some(base) = std::env::var_os(var).filter(|base| !base.is_empty()) {
                let dir = PathBuf::from(base)
                    .join("goida-ai-unlocker")
                    .join("hosts-backups");
                if !backup_dirs.contains(&dir) {
                    backup_dirs.push(dir);
                }
            }
        }
        Self {
            path: hosts_path().clone(),
            backup_dirs,
            cache: Mutex::new(None),
        }
    }

    fn cached<T: Default>(&self, read: impl FnOnce(&CachedHosts) -> T) -> T {
        let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        let Ok(meta) = self.path.metadata() else {
            return T::default();
        };
        let modified = meta.modified().unwrap_or(UNIX_EPOCH);
        if let Some(item) = cache
            .as_ref()
            .filter(|item| item.modified == modified && item.size == meta.len())
        {
            return read(item);
        }
        let bytes = match fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(e) => {
                logging::error(format!("Reading Hosts: {e}"));
                return T::default();
            }
        };
        let text = normalize(&String::from_utf8_lossy(&bytes));
        let provider = installed_provider(&text);
        read(cache.insert(CachedHosts {
            modified,
            size: meta.len(),
            text,
            provider,
        }))
    }

    pub fn read(&self) -> String {
        self.cached(|entry| entry.text.clone())
    }

    pub fn is_installed(&self, provider: &str) -> bool {
        self.cached(|entry| entry.provider == Some(provider))
    }

    pub fn check_status(&self, provider: &str) -> HostsStatusResult {
        if !self.is_installed(provider) {
            return HostsStatusResult {
                key: "not_installed".into(),
                color: COLOR_ERROR.into(),
                date: String::new(),
            };
        }
        let (local, _) = extract_update_line(self.read().as_bytes());
        let (remote, date) = remote_update_line(provider);
        let current = local.starts_with('#') && local == remote;
        HostsStatusResult {
            key: if current { "up_to_date" } else { "outdated" }.into(),
            color: if current { COLOR_SUCCESS } else { COLOR_ERROR }.into(),
            date,
        }
    }

    pub fn get_backups_list(&self) -> Vec<PathBuf> {
        let mut paths: Vec<_> = self
            .backup_dirs
            .iter()
            .flat_map(|dir| list_backups(dir))
            .collect();
        paths.sort_by_cached_key(|path| newest_first(path));
        paths
    }

    fn backup(&self, action: &str) -> io::Result<PathBuf> {
        let data = match fs::read(&self.path) {
            Ok(data) => data,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                Self::default_hosts_content().into_bytes()
            }
            Err(e) => return Err(e),
        };
        let now = chrono::Local::now();
        let name = format!(
            "{HOSTS_BACKUP_PREFIX}{action}_{}.txt",
            now.format("%Y%m%d_%H%M%S_%6f")
        );
        let mut last = io::Error::other("No backup directory");
        for dir in &self.backup_dirs {
            let path = dir.join(&name);
            let save = || -> io::Result<()> {
                fs::create_dir_all(dir)?;
                let mut file = tempfile::NamedTempFile::new_in(dir)?;
                writeln!(
                    file,
                    "{BACKUP_HEADER}# action {action}\n# created_at {}\n# source {}\n",
                    now.format("%Y-%m-%d %H:%M:%S"),
                    self.path.display()
                )?;
                file.write_all(&data)?;
                file.as_file().sync_all()?;
                file.persist_noclobber(&path)?;
                Ok(())
            };
            if let Err(error) = save() {
                last = error;
                continue;
            }
            let mut files = list_backups(dir);
            files.retain(|file| file != &path);
            files.sort_by_cached_key(|file| newest_first(file));
            for old in files.into_iter().skip(MAX_BACKUPS - 1) {
                let _ = fs::remove_file(old);
            }
            return Ok(path);
        }
        Err(last)
    }

    fn default_hosts_content() -> String {
        if cfg!(windows) {
            "# localhost name resolution is handled within DNS itself.\n#   127.0.0.1       localhost\n#   ::1             localhost\n".into()
        } else {
            "127.0.0.1       localhost\n::1             localhost\n".into()
        }
    }

    fn clean_backup(&self) -> Option<String> {
        self.get_backups_list().into_iter().find_map(|path| {
            let raw = normalize(&fs::read_to_string(path).ok()?);
            let text = backup_body(&raw);
            (!text.trim().is_empty()
                && installed_provider(text).is_none()
                && (has_mapping(text) || comments_only(text)))
            .then(|| text.to_owned())
        })
    }

    pub fn update(&self, provider: &str) -> Result<bool, String> {
        let content = http_client::fetch_text(hosts_source_url(provider), 10, true);
        if !has_mapping(&content) {
            return Err("No valid Hosts mappings in the downloaded file".into());
        }
        self.apply(&content, "install")
    }

    pub fn restore(&self, mode: RestoreMode) -> Result<bool, String> {
        let original = match mode {
            RestoreMode::Clean => None,
            RestoreMode::Backup => self.clean_backup(),
        };
        self.apply(
            &original.unwrap_or_else(Self::default_hosts_content),
            "uninstall",
        )
    }

    pub fn apply(&self, content: &str, action: &str) -> Result<bool, String> {
        self.apply_with(content, action, write_system_hosts)
    }

    fn apply_with(
        &self,
        content: &str,
        action: &str,
        write: impl FnOnce(&Path, &Path) -> Result<(), String>,
    ) -> Result<bool, String> {
        if content.trim().is_empty()
            || content.len() > MAX_HOSTS_BODY
            || content.contains('\0')
            || !(has_mapping(content) || comments_only(content))
        {
            return Err("Hosts content validation failed".into());
        }
        self.backup(action)
            .map_err(|_| localization::tr("backup_warning"))?;
        let mut temp = tempfile::NamedTempFile::new().map_err(|e| e.to_string())?;
        temp.write_all(content.as_bytes())
            .map_err(|e| e.to_string())?;
        let temp = temp.into_temp_path();
        write(&temp, &self.path)?;
        *self.cache.lock().unwrap_or_else(|e| e.into_inner()) = None;
        if self.read() != normalize(content) {
            return Err("Hosts write verification failed".into());
        }
        Ok(true)
    }
}

fn comments_only(text: &str) -> bool {
    text.lines()
        .all(|line| line.trim().is_empty() || line.trim_start().starts_with('#'))
}

#[cfg(windows)]
fn write_system_hosts(source: &Path, destination: &Path) -> Result<(), String> {
    if crate::platform::is_elevated() {
        fs::copy(source, destination).map_err(|e| e.to_string())?;
    } else {
        let src = source.to_string_lossy().replace('\'', "''");
        let dst = destination.to_string_lossy().replace('\'', "''");
        let command = format!(
            "Copy-Item -LiteralPath '{src}' -Destination '{dst}' -ErrorAction Stop; Clear-DnsClientCache"
        );
        if !crate::platform::run_elevated_ps(&command, "Hosts", 120)? {
            return Err("Windows could not write Hosts".into());
        }
        return Ok(());
    }
    run_command(&["ipconfig", "/flushdns"], 10);
    Ok(())
}

#[cfg(target_os = "linux")]
fn write_system_hosts(source: &Path, destination: &Path) -> Result<(), String> {
    let launcher = if crate::platform::command_exists("pkexec") {
        "pkexec"
    } else {
        "sudo"
    };
    let (code, message) = run_command(
        &[
            launcher,
            "/bin/cp",
            "--",
            &source.to_string_lossy(),
            &destination.to_string_lossy(),
        ],
        120,
    );
    if code != 0 {
        return Err(message);
    }
    run_command(&["resolvectl", "flush-caches"], 15);
    Ok(())
}

#[cfg(target_os = "macos")]
fn write_system_hosts(source: &Path, destination: &Path) -> Result<(), String> {
    let script = r#"on run argv
        do shell script "/bin/cp " & quoted form of (item 1 of argv) & " " & quoted form of (item 2 of argv) & " && /usr/bin/dscacheutil -flushcache && /usr/bin/killall -HUP mDNSResponder" with administrator privileges
    end run"#;
    let (code, message) = run_command(
        &[
            "osascript",
            "-e",
            script,
            &source.to_string_lossy(),
            &destination.to_string_lossy(),
        ],
        120,
    );
    if code != 0 {
        return Err(message);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_header_handles_bom_and_both_languages() {
        assert_eq!(
            extract_update_line("\u{feff}# Последнее обновление: 23 мая\r\n".as_bytes()).1,
            "23 мая"
        );
        assert_eq!(
            extract_update_line(b"# Hosts\n# Last updated: 23 May\n").1,
            "23 May"
        );
        assert_eq!(extract_update_line(b"::1 localhost"), Default::default());
    }

    #[test]
    fn backup_roundtrip_preserves_original_and_skips_installed_provider() {
        let dir = tempfile::tempdir().unwrap();
        let manager = HostsManager {
            path: dir.path().join("hosts"),
            backup_dirs: vec![dir.path().join("backups")],
            cache: Mutex::new(None),
        };
        let original = "# test\r\n127.0.0.1 localhost\r\n";
        fs::write(&manager.path, original).unwrap();
        let backup = manager.backup("install").unwrap();
        assert_eq!(backup_body(&fs::read_to_string(backup).unwrap()), original);
        fs::write(&manager.path, "192.0.2.1 dns.geohide.ru").unwrap();
        manager.backup("uninstall").unwrap();
        assert_eq!(manager.get_backups_list().len(), 2);
        assert_eq!(manager.clean_backup(), Some(normalize(original)));
        assert!(manager.is_installed("geohide"));
    }

    #[test]
    fn manual_save_requires_backup_and_verifies_written_file() {
        let dir = tempfile::tempdir().unwrap();
        let mut manager = HostsManager {
            path: dir.path().join("hosts"),
            backup_dirs: vec![],
            cache: Mutex::new(None),
        };
        let original = "# original\n";
        let edited = "::1 localhost\n";
        fs::write(&manager.path, original).unwrap();
        assert!(
            manager
                .apply_with(edited, "manual", |_, _| panic!("missing backup"))
                .is_err()
        );
        manager.backup_dirs.push(dir.path().join("backups"));
        assert!(manager.apply_with(edited, "manual", |_, _| Ok(())).is_err());
        assert_eq!(manager.read(), original);
        manager
            .apply_with(edited, "manual", |src, dst| {
                fs::copy(src, dst).map(|_| ()).map_err(|e| e.to_string())
            })
            .unwrap();
        assert_eq!(manager.read(), edited);
        assert_eq!(manager.clean_backup().as_deref(), Some(original));
    }

    #[test]
    fn mappings_and_default_hosts_are_distinct() {
        assert!(!has_mapping("# 127.0.0.1 localhost"));
        assert!(!has_mapping("999.0.0.1 example.invalid"));
        assert!(!has_mapping("<html>not found</html>"));
        assert!(has_mapping("::1 localhost"));
        let default = HostsManager::default_hosts_content();
        assert!(has_mapping(&default) || comments_only(&default));
        assert_eq!(
            installed_provider("# dns.malw.link\n127.0.0.1 localhost"),
            None
        );
    }
}
