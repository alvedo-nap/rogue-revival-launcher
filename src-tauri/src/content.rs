//! The server's content pak: the assets of its new items (titles, outfits),
//! which the game shows only with the pak mounted. The launcher downloads it
//! into its cache when the server's differs (on its own when it sees an
//! update, or at Play), and Play copies it into the game's
//! `Content/Paks/~rcps` folder for the session; it is removed once every
//! game is closed, so the game is stock the rest of the time.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The folder of the game's paks the session's pak goes in.
const SESSION_DIR: &str = "~rcps";

/// What `GET /rcps/content` answers.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub name: String,
    pub size: u64,
    pub sha256: String,
}

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(5))
        .timeout(timeout)
        .build()
}

/// The content pak the server at `base` hands out; none: it has none.
pub fn fetch_manifest(base: &str) -> Result<Option<Manifest>, String> {
    match agent(Duration::from_secs(8)).get(&format!("{base}/rcps/content")).call() {
        Ok(response) => {
            let manifest: Manifest = response
                .into_json()
                .map_err(|_| "the server's content list is unreadable".to_string())?;
            let plain = manifest.name.ends_with(".pak")
                && manifest
                    .name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'.');
            if !plain {
                return Err("the server's content pak has a bad name".into());
            }
            Ok(Some(manifest))
        }
        // An older server, or none uploaded.
        Err(ureq::Error::Status(404, _)) => Ok(None),
        Err(e) => Err(format!("the server's content list cannot be read ({e})")),
    }
}

fn sha256_of(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    Some(hex(&Sha256::digest(bytes)))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The file next to a cached pak that keeps its hash, so that checking for
/// updates does not read the whole pak.
fn hash_file(pak: &Path) -> PathBuf {
    pak.with_extension("sha256")
}

/// The hash of the pak at `path`: the one kept next to it when its size
/// matches `size`, else computed (and kept).
fn known_hash(path: &Path, size: u64) -> Option<String> {
    let actual = std::fs::metadata(path).ok()?.len();
    if actual == size {
        if let Ok(kept) = std::fs::read_to_string(hash_file(path)) {
            return Some(kept.trim().to_string());
        }
    }
    let hash = sha256_of(path)?;
    let _ = std::fs::write(hash_file(path), &hash);
    Some(hash)
}

/// What the launcher has of the server's pak.
#[derive(Debug, Clone, Serialize)]
pub struct Cached {
    /// The cached copy is the server's.
    pub current: bool,
    /// When the cached copy (whichever) was downloaded, in seconds since 1970.
    pub downloaded_at: Option<u64>,
}

/// The cache's copy of `manifest`'s pak.
pub fn cached_state(cache: &Path, manifest: &Manifest) -> Cached {
    let path = cache.join(&manifest.name);
    let downloaded_at = std::fs::metadata(&path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs());
    Cached {
        current: known_hash(&path, manifest.size).as_deref() == Some(manifest.sha256.as_str()),
        downloaded_at,
    }
}

/// The server's pak in `cache`, downloaded when the cached copy differs;
/// `progress` hears (bytes received, bytes in all) along the way.
pub fn cached(
    cache: &Path,
    base: &str,
    manifest: &Manifest,
    mut progress: impl FnMut(u64, u64),
) -> Result<PathBuf, String> {
    let path = cache.join(&manifest.name);
    if known_hash(&path, manifest.size).as_deref() == Some(manifest.sha256.as_str()) {
        return Ok(path);
    }
    let failed = |e: String| format!("the server's content pak could not be downloaded ({e})");
    let response = agent(Duration::from_secs(600))
        .get(&format!("{base}/rcps/content/{}", manifest.name))
        .call()
        .map_err(|e| failed(e.to_string()))?;
    let mut reader = response.into_reader().take(manifest.size + 1);
    let mut pak = Vec::with_capacity(manifest.size as usize);
    let mut chunk = vec![0u8; 256 * 1024];
    progress(0, manifest.size);
    loop {
        let read = reader.read(&mut chunk).map_err(|e| failed(e.to_string()))?;
        if read == 0 {
            break;
        }
        pak.extend_from_slice(&chunk[..read]);
        progress(pak.len() as u64, manifest.size);
    }
    let hash = hex(&Sha256::digest(&pak));
    if hash != manifest.sha256 {
        return Err(failed("it arrived damaged".into()));
    }
    std::fs::create_dir_all(cache).map_err(|e| failed(e.to_string()))?;
    let staging = path.with_extension("part");
    // The old copy's hash goes first: a stale one must never vouch for the new.
    let _ = std::fs::remove_file(hash_file(&path));
    std::fs::write(&staging, &pak)
        .and_then(|()| std::fs::rename(&staging, &path))
        .and_then(|()| std::fs::write(hash_file(&path), &hash))
        .map_err(|e| failed(e.to_string()))?;
    Ok(path)
}

/// The game's Paks folder, from its executable
/// (`<install>\RogueCompany\Binaries\Win64\RogueCompany.exe`).
pub fn paks_dir(exe: &Path) -> Option<PathBuf> {
    let game = exe.parent()?.parent()?.parent()?;
    Some(game.join("Content").join("Paks"))
}

/// The same bytes in both files.
fn same_file(a: &Path, b: &Path) -> bool {
    let len = |p: &Path| std::fs::metadata(p).map(|m| m.len()).ok();
    len(a).is_some() && len(a) == len(b) && sha256_of(a).is_some() && sha256_of(a) == sha256_of(b)
}

/// Whether the game's Paks folder holds `manifest`'s pak: none when it
/// holds no session pak, else whether that one is the server's.
pub fn installed_state(paks: &Path, manifest: &Manifest) -> Option<bool> {
    let installed = paks.join(SESSION_DIR).join(&manifest.name);
    if !installed.is_file() {
        return None;
    }
    let size = std::fs::metadata(&installed).map(|m| m.len()).ok();
    Some(size == Some(manifest.size) && sha256_of(&installed).as_deref() == Some(manifest.sha256.as_str()))
}

/// Puts `pak` in the game's Paks folder for the session, with a copy of
/// one of the game's own signature files, as the game's mod paks have. The
/// same pak already there stays (a running game has it open); another one
/// can only be replaced once no game uses it.
pub fn install(paks: &Path, pak: &Path) -> Result<(), String> {
    let failed = |e: std::io::Error| format!("the server's content pak could not be installed ({e})");
    let dir = paks.join(SESSION_DIR);
    let name = pak.file_name().ok_or("bad content pak path")?;
    let installed = dir.join(name);
    if !same_file(&installed, pak) {
        if dir.exists() && std::fs::remove_dir_all(&dir).is_err() {
            return Err("a running game still uses the previous content pak: close it to install the update".into());
        }
        std::fs::create_dir_all(&dir).map_err(failed)?;
        std::fs::copy(pak, &installed).map_err(failed)?;
    }
    let sig_path = dir.join(Path::new(name).with_extension("sig"));
    if !sig_path.is_file() {
        let sig = std::fs::read_dir(paks).ok().and_then(|entries| {
            entries
                .filter_map(|e| e.ok().map(|e| e.path()))
                .find(|p| p.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("sig")))
        });
        if let Some(sig) = sig {
            std::fs::copy(sig, sig_path).map_err(failed)?;
        }
    }
    Ok(())
}

/// Removes the session's pak from the game's Paks folder.
pub fn uninstall(paks: &Path) {
    let dir = paks.join(SESSION_DIR);
    if dir.exists() {
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_session_pak_goes_next_to_the_game_paks_and_leaves_with_the_session() {
        let root = std::env::temp_dir().join(format!("rcps-launcher-content-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let exe = root.join(r"Rogue Company\RogueCompany\Binaries\Win64\RogueCompany.exe");
        let paks = paks_dir(&exe).unwrap();
        assert_eq!(paks, root.join(r"Rogue Company\RogueCompany\Content\Paks"));
        std::fs::create_dir_all(&paks).unwrap();
        std::fs::write(paks.join("pakchunk0-WindowsNoEditor.sig"), b"sig").unwrap();
        let pak = root.join("RogueServer_P.pak");
        std::fs::write(&pak, b"pak").unwrap();

        let manifest = |bytes: &[u8]| Manifest {
            name: "RogueServer_P.pak".into(),
            size: bytes.len() as u64,
            sha256: hex(&Sha256::digest(bytes)),
        };
        assert_eq!(installed_state(&paks, &manifest(b"pak")), None);
        install(&paks, &pak).unwrap();
        let dir = paks.join(SESSION_DIR);
        assert_eq!(std::fs::read(dir.join("RogueServer_P.pak")).unwrap(), b"pak");
        assert_eq!(std::fs::read(dir.join("RogueServer_P.sig")).unwrap(), b"sig");
        assert_eq!(installed_state(&paks, &manifest(b"pak")), Some(true));
        // The game's own files stay.
        assert!(paks.join("pakchunk0-WindowsNoEditor.sig").exists());

        // The same pak again: nothing to do (a running game may hold it).
        install(&paks, &pak).unwrap();
        // An update replaces it.
        std::fs::write(&pak, b"pak v2").unwrap();
        assert_eq!(installed_state(&paks, &manifest(b"pak v2")), Some(false));
        install(&paks, &pak).unwrap();
        assert_eq!(std::fs::read(dir.join("RogueServer_P.pak")).unwrap(), b"pak v2");
        assert!(dir.join("RogueServer_P.sig").exists());
        assert_eq!(installed_state(&paks, &manifest(b"pak v2")), Some(true));

        uninstall(&paks);
        assert!(!dir.exists());
        assert!(paks.join("pakchunk0-WindowsNoEditor.sig").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_cached_pak_with_the_right_hash_is_not_downloaded_again() {
        let cache = std::env::temp_dir().join(format!("rcps-launcher-cache-{}", std::process::id()));
        std::fs::create_dir_all(&cache).unwrap();
        std::fs::write(cache.join("RogueServer_P.pak"), b"pak").unwrap();
        let manifest = Manifest {
            name: "RogueServer_P.pak".into(),
            size: 3,
            sha256: hex(&Sha256::digest(b"pak")),
        };
        // No server at this address: the cached copy must do.
        let got = cached(&cache, "http://127.0.0.1:9", &manifest, |_, _| {}).unwrap();
        assert_eq!(got, cache.join("RogueServer_P.pak"));
        let state = cached_state(&cache, &manifest);
        assert!(state.current);
        assert!(state.downloaded_at.is_some());
        // The server's pak changed: the cached copy is no longer current.
        let update = Manifest {
            size: 6,
            sha256: hex(&Sha256::digest(b"pak v2")),
            ..manifest.clone()
        };
        assert!(!cached_state(&cache, &update).current);
        assert!(cached(&cache, "http://127.0.0.1:9", &update, |_, _| {}).is_err());
        let _ = std::fs::remove_dir_all(&cache);
    }
}
