use std::fs::{self, File, OpenOptions, TryLockError};
use std::path::Path;

// The OS releases the lock when the handle closes, including after a crash.
pub fn acquire_instance_lock(directory: &Path) -> Result<File, TryLockError> {
    fs::create_dir_all(directory).map_err(TryLockError::Error)?;
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(directory.join("app.lock"))
        .map_err(TryLockError::Error)?;
    file.try_lock()?;
    Ok(file)
}

#[test]
fn instance_lock_releases_without_removing_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let first = acquire_instance_lock(dir.path()).unwrap();
    assert!(matches!(
        acquire_instance_lock(dir.path()),
        Err(TryLockError::WouldBlock)
    ));
    drop(first);
    assert!(acquire_instance_lock(dir.path()).is_ok());
}
