//! The saved folder of the games the launcher starts.
//!
//! The game looks for paks in three places: `Content/Paks`,
//! `Engine/Content/Paks` and the `Paks` of its saved folder,
//! `%LOCALAPPDATA%\RogueCompany\Saved`. The launcher starts it with
//! `-saveddirsuffix=RogueRevival`, which makes that folder
//! `Saved_RogueRevival`: the server's pak goes in the `Paks` there, where a
//! game started any other way (the official one, from Steam) never looks.
//!
//! The rest of the player's saved folder must not change with the server:
//! their settings, their key bindings, the logs. Those folders of
//! `Saved_RogueRevival` are junctions to the ones of `Saved`. What the game
//! keeps of a service (`PersistentDownloadDir`: its Discovery answer, its
//! lobby pictures) is not shared, so that neither side falls back on the
//! other's.

use std::path::{Path, PathBuf};

const SUFFIX: &str = "RogueRevival";

/// The folders both share.
const SHARED: [&str; 4] = ["Config", "Logs", "Crashes", "Demos"];

/// The game's switch for the folder.
pub fn launch_arg() -> String {
    format!("-saveddirsuffix={SUFFIX}")
}

/// The game's folder in the player's local data (`-homedir=RogueCompany`).
pub fn game_data() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|local| PathBuf::from(local).join("RogueCompany"))
}

fn folder(game_data: &Path) -> PathBuf {
    game_data.join(format!("Saved_{SUFFIX}"))
}

/// Where the server's pak goes.
pub fn paks(game_data: &Path) -> PathBuf {
    folder(game_data).join("Paks")
}

/// `path` in the saved folder of the launcher's games, or in the official
/// game's while the former has none (no game started yet).
pub fn find(game_data: &Path, path: &str) -> PathBuf {
    let ours = folder(game_data).join(path);
    if ours.exists() {
        ours
    } else {
        game_data.join("Saved").join(path)
    }
}

/// Makes the saved folder before a game starts. A folder that cannot be
/// shared (a disk without junctions) is left to the game, which makes its
/// own: the player's settings then start from the defaults here.
pub fn prepare(game_data: &Path) -> std::io::Result<()> {
    let folder = folder(game_data);
    std::fs::create_dir_all(&folder)?;
    for name in SHARED {
        let theirs = game_data.join("Saved").join(name);
        // Also for a junction whose folder was deleted since.
        std::fs::create_dir_all(&theirs)?;
        let ours = folder.join(name);
        if std::fs::symlink_metadata(&ours).is_err() {
            let _ = junction::create(&theirs, &ours);
        }
    }
    Ok(())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn the_settings_are_shared_and_the_paks_are_not() {
        let data = std::env::temp_dir().join(format!("rr-launcher-saved-\u{e9}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let settings = data.join(r"Saved\Config\WindowsNoEditor");
        std::fs::create_dir_all(&settings).unwrap();
        std::fs::write(settings.join("Input.ini"), "official").unwrap();
        const INPUT: &str = r"Config\WindowsNoEditor\Input.ini";
        // Before the first game: the official game's.
        assert_eq!(find(&data, INPUT), settings.join("Input.ini"));

        prepare(&data).unwrap();
        let ours = data.join("Saved_RogueRevival");
        assert_eq!(find(&data, INPUT), ours.join(INPUT));
        assert_eq!(std::fs::read_to_string(ours.join(INPUT)).unwrap(), "official");
        // What the launcher's game writes is there for the official one.
        std::fs::write(ours.join(INPUT), "changed").unwrap();
        std::fs::write(ours.join(r"Logs\RogueCompany.log"), "log").unwrap();
        assert_eq!(std::fs::read_to_string(settings.join("Input.ini")).unwrap(), "changed");
        assert!(data.join(r"Saved\Logs\RogueCompany.log").exists());

        // The paks and the service's downloads are not.
        std::fs::create_dir_all(paks(&data)).unwrap();
        std::fs::write(paks(&data).join("RogueServer_9999_P.pak"), "pak").unwrap();
        std::fs::create_dir_all(ours.join("PersistentDownloadDir")).unwrap();
        assert!(!data.join(r"Saved\Paks").exists());
        assert!(!data.join(r"Saved\PersistentDownloadDir").exists());

        // Again, the player having deleted a folder of theirs meanwhile.
        std::fs::remove_dir_all(data.join(r"Saved\Logs")).unwrap();
        prepare(&data).unwrap();
        std::fs::write(ours.join(r"Logs\RogueCompany.log"), "again").unwrap();
        assert!(data.join(r"Saved\Logs\RogueCompany.log").exists());

        // Deleting the launcher's folder leaves the player's.
        std::fs::remove_dir_all(&ours).unwrap();
        assert_eq!(std::fs::read_to_string(settings.join("Input.ini")).unwrap(), "changed");
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn a_folder_of_its_own_stays() {
        let data = std::env::temp_dir().join(format!("rr-launcher-own-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let own = data.join(r"Saved_RogueRevival\Config");
        std::fs::create_dir_all(&own).unwrap();
        std::fs::write(own.join("Input.ini"), "own").unwrap();
        prepare(&data).unwrap();
        assert_eq!(std::fs::read_to_string(own.join("Input.ini")).unwrap(), "own");
        assert!(!data.join(r"Saved\Config\Input.ini").exists());
        let _ = std::fs::remove_dir_all(&data);
    }
}
