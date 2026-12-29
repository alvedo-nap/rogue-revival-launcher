//! The launcher's own files, replaced in one step.

use std::io::Write;
use std::path::Path;

/// Writes `text` at `path` through another file, so that a crash or a power
/// cut leaves the old text or the new one, never an empty file.
pub fn replace(path: &Path, text: &str) -> std::io::Result<()> {
    let staging = path.with_extension("tmp");
    let mut file = std::fs::File::create(&staging)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&staging, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_replaced_whole_or_not_at_all() {
        let folder = std::env::temp_dir().join(format!("rr-launcher-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let settings = folder.join("settings.json");
        replace(&settings, "one").unwrap();
        replace(&settings, "two").unwrap();
        assert_eq!(std::fs::read_to_string(&settings).unwrap(), "two");
        assert!(!folder.join("settings.tmp").exists());
        // The write fails: the settings stay.
        std::fs::create_dir(folder.join("settings.tmp")).unwrap();
        assert!(replace(&settings, "three").is_err());
        assert_eq!(std::fs::read_to_string(&settings).unwrap(), "two");
        let _ = std::fs::remove_dir_all(&folder);
    }
}
