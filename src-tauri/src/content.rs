//! The server's content pak: the assets of its new items (titles, outfits),
//! which the game shows only with the pak mounted. The launcher downloads it
//! into its cache when the server's differs (on its own when it sees an
//! update, or at Play), and Play copies it into the `Paks` of the saved
//! folder that only the games it starts read ([`crate::saved`]).
//!
//! The pak has to carry the operator's signature (`rcserver_signing`): the
//! launcher takes no other, whatever the server or somebody on the way says.
//! The server's anti-cheat ([`crate::anticheat`]) comes the same way.

use rcserver_signing::{verify, File, ANTI_CHEAT, CONTENT_PAK};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The folder of the game's paks where the launcher put the pak before it
/// had a saved folder of its own: the official game read it too when it was
/// still there.
const OLD_DIR: &str = "~rcps";

/// The key the server's pak is signed with.
fn key() -> [u8; 32] {
    #[cfg(test)]
    return rcserver_signing::public_key(&tests::SECRET);
    #[cfg(not(test))]
    rcserver_signing::PUBLIC_KEY
}

/// Something the server hands out: what it is under `GET /rcps/<path>`, its
/// bytes under `GET /rcps/<path>/<name>`.
pub struct Source {
    path: &'static str,
    /// What its signature is for.
    kind: &'static str,
    extension: &'static str,
    /// In the messages.
    what: &'static str,
    /// The largest one the launcher takes: rcserver hands out no larger one.
    max: u64,
}

pub const PAK: Source = Source {
    path: "content",
    kind: CONTENT_PAK,
    extension: ".pak",
    what: "content pak",
    max: 256 * 1024 * 1024,
};

pub const PROGRAM: Source = Source {
    path: "anticheat",
    kind: ANTI_CHEAT,
    extension: ".exe",
    what: "anti-cheat",
    max: 32 * 1024 * 1024,
};

/// What `GET /rcps/content` answers.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub name: String,
    pub size: u64,
    pub sha256: String,
    /// The operator's; none from a server whose pak has none.
    #[serde(default)]
    pub signature: Option<String>,
}

impl Manifest {
    fn signed(&self, kind: &str) -> bool {
        let file = File { kind, name: &self.name, size: self.size, sha256: &self.sha256 };
        self.signature.as_deref().is_some_and(|signature| verify(&key(), &file, signature))
    }
}

/// A download that receives nothing for this long has failed (the PC slept,
/// its network changed): waiting longer would hold Play.
const STALLED: Duration = Duration::from_secs(20);

/// The `source` the server at `base` hands out; none: it has none.
pub fn fetch_manifest(source: &Source, base: &str) -> Result<Option<Manifest>, String> {
    let what = source.what;
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(5))
        .timeout(Duration::from_secs(8))
        .build();
    match agent.get(&format!("{base}/rcps/{}", source.path)).call() {
        Ok(response) => {
            let manifest: Manifest = response
                .into_json()
                .map_err(|_| format!("the server's {what} is unreadable"))?;
            let plain = manifest.name.ends_with(source.extension)
                && manifest
                    .name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'.');
            if !plain {
                return Err(format!("the server's {what} has a bad name"));
            }
            if manifest.size > source.max {
                return Err(format!("the server's {what} is too large"));
            }
            if !manifest.signed(source.kind) {
                return Err(format!(
                    "the server's {what} does not have the server owner's signature: the launcher refuses it"
                ));
            }
            Ok(Some(manifest))
        }
        // An older server, or none uploaded.
        Err(ureq::Error::Status(404, _)) => Ok(None),
        Err(e) => Err(format!("the server's {what} cannot be read ({e})")),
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

/// The server's `source` in `cache`, downloaded when the cached copy differs;
/// `progress` hears (bytes received, bytes in all) along the way.
pub fn cached(
    source: &Source,
    cache: &Path,
    base: &str,
    manifest: &Manifest,
    progress: impl FnMut(u64, u64),
) -> Result<PathBuf, String> {
    let path = cache.join(&manifest.name);
    // The bytes themselves, not the hash kept next to them: this copy goes
    // into the game.
    if sha256_of(&path).as_deref() == Some(manifest.sha256.as_str()) {
        return Ok(path);
    }
    let failed = |e: String| format!("the server's {} could not be downloaded ({e})", source.what);
    let url = format!("{base}/rcps/{}/{}", source.path, manifest.name);
    let pak = download(&url, manifest.size, STALLED, progress).map_err(failed)?;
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
        .map_err(|e| {
            // A full disk: the half written copy must not stay on it.
            let _ = std::fs::remove_file(&staging);
            failed(e.to_string())
        })?;
    Ok(path)
}

/// The `size` bytes at `url`; an error when they stop coming for `stalled`.
fn download(
    url: &str,
    size: u64,
    stalled: Duration,
    mut progress: impl FnMut(u64, u64),
) -> Result<Vec<u8>, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(5))
        .timeout_read(stalled)
        .build();
    let response = agent.get(url).call().map_err(|e| e.to_string())?;
    let mut reader = response.into_reader().take(size + 1);
    let mut pak = Vec::with_capacity(size as usize);
    let mut chunk = vec![0u8; 256 * 1024];
    progress(0, size);
    loop {
        let read = reader.read(&mut chunk).map_err(|e| match e.kind() {
            std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => "the server stopped answering".to_string(),
            _ => e.to_string(),
        })?;
        if read == 0 {
            return Ok(pak);
        }
        pak.extend_from_slice(&chunk[..read]);
        progress(pak.len() as u64, size);
    }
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

/// Whether `dir`, the games' folder for it, holds `manifest`'s pak: none when
/// it holds none, else whether that one is the server's.
pub fn installed_state(dir: &Path, manifest: &Manifest) -> Option<bool> {
    let installed = dir.join(&manifest.name);
    if !installed.is_file() {
        return None;
    }
    let size = std::fs::metadata(&installed).map(|m| m.len()).ok();
    Some(size == Some(manifest.size) && sha256_of(&installed).as_deref() == Some(manifest.sha256.as_str()))
}

/// The game takes this long at most to show up in the process list after
/// Play.
pub const GAME_START: Duration = Duration::from_secs(30);

/// One change of the games' folder at a time.
static CHANGING: Mutex<()> = Mutex::new(());

fn changing() -> MutexGuard<'static, ()> {
    CHANGING.lock().unwrap_or_else(|e| e.into_inner())
}

/// Puts `pak` in `dir`, the games' folder for it, with a copy of one of the
/// game's own signature files (from `paks`, the game's Paks folder): the game
/// mounts no pak without one. Nothing else stays in there. The same pak
/// already there does (a running game has it open); another one can only be
/// replaced once no game uses it.
pub fn install(dir: &Path, paks: &Path, pak: &Path) -> Result<(), String> {
    let _one = changing();
    let name = pak.file_name().ok_or("bad content pak path")?;
    let installed = dir.join(name);
    let sig = installed.with_extension("sig");
    let keep = same_file(&installed, pak);
    clear(dir, |path| (keep && path == installed) || path == sig).map_err(|_| {
        "the previous content pak is still in use: close the game (or let the antivirus finish), then try again"
    })?;
    put(paks, pak, &installed, &sig).map_err(|e| {
        // Nothing half installed stays (a full disk).
        let _ = std::fs::remove_dir_all(dir);
        format!("the server's content pak could not be installed ({e})")
    })
}

/// Empties `dir` but for the files `keep` wants.
fn clear(dir: &Path, keep: impl Fn(&Path) -> bool) -> std::io::Result<()> {
    match std::fs::symlink_metadata(dir) {
        Ok(found) if found.is_dir() => {}
        // Nothing yet.
        Err(_) => return Ok(()),
        // A link to somewhere else: its files are not the launcher's.
        Ok(_) => return remove(dir),
    }
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if !(path.is_file() && keep(&path)) {
            remove(&path)?;
        }
    }
    Ok(())
}

/// Removes the file or the folder at `path`; of a link, the link only, never
/// what it leads to.
fn remove(path: &Path) -> std::io::Result<()> {
    let found = std::fs::symlink_metadata(path)?.file_type();
    if found.is_dir() {
        std::fs::remove_dir_all(path)
    } else if found.is_symlink() {
        // A link to a folder goes as a folder.
        std::fs::remove_dir(path).or_else(|_| std::fs::remove_file(path))
    } else {
        std::fs::remove_file(path)
    }
}

/// Copies `pak` and a signature file of `paks` to `installed` and `sig`,
/// each only if it is not there yet.
fn put(paks: &Path, pak: &Path, installed: &Path, sig: &Path) -> std::io::Result<()> {
    if let Some(dir) = installed.parent() {
        std::fs::create_dir_all(dir)?;
    }
    if !installed.is_file() {
        // Under another name until it is whole: the game mounts every .pak.
        let staging = installed.with_extension("part");
        std::fs::copy(pak, &staging)?;
        std::fs::rename(&staging, installed)?;
    }
    let game_sig = std::fs::read_dir(paks).ok().and_then(|entries| {
        entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .find(|p| p.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("sig")))
    });
    if let Some(game_sig) = game_sig {
        if !same_file(&game_sig, sig) {
            std::fs::copy(game_sig, sig)?;
        }
    }
    Ok(())
}

/// Seconds since 1970.
pub fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Removes the pak of `dir`, the games' folder for it: the next game's server
/// has none.
pub fn uninstall(dir: &Path) {
    let _one = changing();
    let _ = remove(dir);
}

/// Removes the pak an earlier launcher left in `paks`, the game's own Paks
/// folder. No game may run.
pub fn remove_old(paks: &Path) {
    let old = paks.join(OLD_DIR);
    if old.exists() {
        let _ = remove(&old);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) const SECRET: [u8; 32] = [5; 32];

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("rr-launcher-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn manifest_of(bytes: &[u8]) -> Manifest {
        let mut manifest = Manifest {
            name: "RogueServer_P.pak".into(),
            size: bytes.len() as u64,
            sha256: hex(&Sha256::digest(bytes)),
            signature: None,
        };
        let file = File {
            kind: CONTENT_PAK,
            name: &manifest.name,
            size: manifest.size,
            sha256: &manifest.sha256,
        };
        manifest.signature = rcserver_signing::sign(&SECRET, &file);
        manifest
    }

    fn files(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(folder)
            .map(|entries| entries.map(|e| e.unwrap().file_name().into_string().unwrap()).collect())
            .unwrap_or_default();
        names.sort();
        names
    }

    /// A game's Paks folder, a cached pak and the folder the launcher's games
    /// read, in `root`.
    fn install_folders(root: &Path) -> (PathBuf, PathBuf, PathBuf) {
        let exe = root.join(r"Rogue Company\RogueCompany\Binaries\Win64\RogueCompany.exe");
        let paks = paks_dir(&exe).unwrap();
        assert_eq!(paks, root.join(r"Rogue Company\RogueCompany\Content\Paks"));
        std::fs::create_dir_all(&paks).unwrap();
        std::fs::write(paks.join("pakchunk0-WindowsNoEditor.sig"), b"sig").unwrap();
        let pak = root.join("RogueServer_P.pak");
        std::fs::write(&pak, b"pak").unwrap();
        (paks, pak, root.join("Jeux vid\u{e9}o").join("Paks"))
    }

    #[test]
    fn the_pak_goes_in_the_launchers_folder_and_not_in_the_game() {
        let root = folder("content");
        let (paks, pak, dir) = install_folders(&root);
        assert_eq!(installed_state(&dir, &manifest_of(b"pak")), None);
        install(&dir, &paks, &pak).unwrap();
        assert_eq!(std::fs::read(dir.join("RogueServer_P.pak")).unwrap(), b"pak");
        assert_eq!(std::fs::read(dir.join("RogueServer_P.sig")).unwrap(), b"sig");
        assert_eq!(installed_state(&dir, &manifest_of(b"pak")), Some(true));
        assert_eq!(files(&paks), ["pakchunk0-WindowsNoEditor.sig"]);

        // An update replaces it.
        std::fs::write(&pak, b"pak v2").unwrap();
        assert_eq!(installed_state(&dir, &manifest_of(b"pak v2")), Some(false));
        install(&dir, &paks, &pak).unwrap();
        assert_eq!(std::fs::read(dir.join("RogueServer_P.pak")).unwrap(), b"pak v2");
        assert_eq!(installed_state(&dir, &manifest_of(b"pak v2")), Some(true));

        uninstall(&dir);
        assert!(!dir.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn nothing_else_stays_in_the_launchers_folder() {
        let root = folder("others");
        let (paks, pak, dir) = install_folders(&root);
        std::fs::create_dir_all(dir.join("~mods")).unwrap();
        for name in ["no recoil_P.pak", "no recoil_P.sig", r"~mods\rapid fire.pak"] {
            std::fs::write(dir.join(name), b"cheat").unwrap();
        }
        // The server's own pak and signature file, changed.
        std::fs::write(dir.join("RogueServer_P.pak"), b"kap").unwrap();
        std::fs::write(dir.join("RogueServer_P.sig"), b"gis").unwrap();
        install(&dir, &paks, &pak).unwrap();
        assert_eq!(files(&dir), ["RogueServer_P.pak", "RogueServer_P.sig"]);
        assert_eq!(std::fs::read(dir.join("RogueServer_P.pak")).unwrap(), b"pak");
        assert_eq!(std::fs::read(dir.join("RogueServer_P.sig")).unwrap(), b"sig");

        std::fs::write(dir.join("no recoil_P.pak"), b"cheat").unwrap();
        install(&dir, &paks, &pak).unwrap();
        assert_eq!(files(&dir), ["RogueServer_P.pak", "RogueServer_P.sig"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    #[cfg(windows)]
    fn a_link_goes_and_what_it_leads_to_stays() {
        let root = folder("links");
        let (paks, pak, dir) = install_folders(&root);
        let mods = root.join("mods");
        std::fs::create_dir_all(&mods).unwrap();
        std::fs::write(mods.join("skin_P.pak"), b"skin").unwrap();
        std::fs::create_dir_all(&dir).unwrap();
        junction::create(&mods, dir.join("mods")).unwrap();
        install(&dir, &paks, &pak).unwrap();
        assert_eq!(files(&dir), ["RogueServer_P.pak", "RogueServer_P.sig"]);

        // The whole folder made a link.
        for by_install in [true, false] {
            std::fs::remove_dir_all(&dir).unwrap();
            junction::create(&mods, &dir).unwrap();
            if by_install {
                install(&dir, &paks, &pak).unwrap();
                assert_eq!(files(&dir), ["RogueServer_P.pak", "RogueServer_P.sig"]);
            } else {
                uninstall(&dir);
                assert!(!dir.exists());
            }
        }
        assert_eq!(files(&mods), ["skin_P.pak"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_pak_an_earlier_launcher_left_in_the_game_goes() {
        let root = folder("old");
        let (paks, ..) = install_folders(&root);
        std::fs::create_dir_all(paks.join("~rcps")).unwrap();
        std::fs::write(paks.join(r"~rcps\RogueServer_9999_P.pak"), b"pak").unwrap();
        std::fs::create_dir_all(paks.join("~mods")).unwrap();
        remove_old(&paks);
        remove_old(&paks);
        assert_eq!(files(&paks), ["pakchunk0-WindowsNoEditor.sig", "~mods"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_pak_without_the_owners_signature_is_refused() {
        let ours = manifest_of(b"pak");
        let theirs = File { kind: CONTENT_PAK, name: &ours.name, size: ours.size, sha256: &ours.sha256 };
        let refused = [
            // An older server.
            Manifest { signature: None, ..ours.clone() },
            // Another pak behind the signature of ours.
            Manifest { signature: ours.signature.clone(), ..manifest_of(b"kap") },
            Manifest { signature: rcserver_signing::sign(&[6; 32], &theirs), ..ours.clone() },
        ];
        let ask = |manifest: &Manifest| {
            let answer: &'static [u8] = serde_json::to_vec(manifest).unwrap().leak();
            fetch_manifest(&PAK, &serve(answer, answer.len(), Duration::ZERO))
        };
        for manifest in &refused {
            assert!(ask(manifest).unwrap_err().contains("signature"), "{manifest:?}");
        }
        assert_eq!(ask(&ours).unwrap().unwrap().sha256, ours.sha256);

        // The anti-cheat's own signature, not the one of a pak.
        let mut program = Manifest { name: "AntiCheat.exe".into(), ..ours };
        for (kind, taken) in [(CONTENT_PAK, false), (ANTI_CHEAT, true)] {
            let file = File { kind, name: &program.name, size: program.size, sha256: &program.sha256 };
            program.signature = rcserver_signing::sign(&SECRET, &file);
            let answer: &'static [u8] = serde_json::to_vec(&program).unwrap().leak();
            let got = fetch_manifest(&PROGRAM, &serve(answer, answer.len(), Duration::ZERO));
            assert_eq!(got.is_ok(), taken, "{got:?}");
        }
    }

    #[test]
    fn a_cached_pak_with_the_right_hash_is_not_downloaded_again() {
        let cache = std::env::temp_dir().join(format!("rr-launcher-cache-{}", std::process::id()));
        std::fs::create_dir_all(&cache).unwrap();
        std::fs::write(cache.join("RogueServer_P.pak"), b"pak").unwrap();
        let manifest = manifest_of(b"pak");
        // No server at this address: the cached copy must do.
        let got = cached(&PAK, &cache, "http://127.0.0.1:9", &manifest, |_, _| {}).unwrap();
        assert_eq!(got, cache.join("RogueServer_P.pak"));
        let state = cached_state(&cache, &manifest);
        assert!(state.current);
        assert!(state.downloaded_at.is_some());
        // The server's pak changed: the cached copy is no longer current.
        let update = manifest_of(b"pak v2");
        assert!(!cached_state(&cache, &update).current);
        assert!(cached(&PAK, &cache, "http://127.0.0.1:9", &update, |_, _| {}).is_err());
        let _ = std::fs::remove_dir_all(&cache);
    }

    /// A server at 127.0.0.1 that answers one request with `body`, of the
    /// `length` bytes it announces, and holds the connection for `hold`.
    fn serve(body: &'static [u8], length: usize, hold: Duration) -> String {
        use std::io::Write;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.read(&mut [0u8; 4096]);
            let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {length}\r\n\r\n");
            let _ = stream.write_all(body);
            std::thread::sleep(hold);
        });
        base
    }

    #[test]
    fn a_damaged_cached_pak_is_downloaded_again() {
        let cache = folder("damaged");
        let manifest = manifest_of(b"pak");
        // The right size and the right hash next to it, but other bytes: the
        // power went out before the disk had them.
        std::fs::write(cache.join("RogueServer_P.pak"), [0u8; 3]).unwrap();
        std::fs::write(cache.join("RogueServer_P.sha256"), &manifest.sha256).unwrap();
        let got = cached(&PAK, &cache, &serve(b"pak", 3, Duration::ZERO), &manifest, |_, _| {}).unwrap();
        assert_eq!(std::fs::read(got).unwrap(), b"pak");
        assert_eq!(files(&cache), ["RogueServer_P.pak", "RogueServer_P.sha256"]);
        let _ = std::fs::remove_dir_all(&cache);
    }

    #[test]
    fn a_download_cut_in_the_middle_leaves_nothing() {
        let cache = folder("cut");
        let cut = cached(&PAK, &cache, &serve(b"pa", 3, Duration::ZERO), &manifest_of(b"pak"), |_, _| {});
        assert!(cut.unwrap_err().contains("could not be downloaded"));
        let other = cached(&PAK, &cache, &serve(b"kap", 3, Duration::ZERO), &manifest_of(b"pak"), |_, _| {});
        assert!(other.unwrap_err().contains("damaged"));
        assert!(files(&cache).is_empty());
        let _ = std::fs::remove_dir_all(&cache);
    }

    #[test]
    fn a_download_that_stalls_fails() {
        let base = serve(b"pa", 3, Duration::from_secs(30));
        let start = std::time::Instant::now();
        let stalled = download(&base, 3, Duration::from_millis(300), |_, _| {});
        assert_eq!(stalled.unwrap_err(), "the server stopped answering");
        assert!(start.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn a_pak_larger_than_a_server_takes_is_refused() {
        let answer = br#"{"name":"RogueServer_P.pak","size":1152921504606846976,"sha256":"00"}"#;
        let refused = fetch_manifest(&PAK, &serve(answer, answer.len(), Duration::ZERO));
        assert_eq!(refused.unwrap_err(), "the server's content pak is too large");
    }

    #[test]
    fn a_failed_install_leaves_nothing() {
        let root = folder("failed");
        let (paks, pak, dir) = install_folders(&root);
        // The cached pak is gone (an antivirus took it).
        std::fs::remove_file(&pak).unwrap();
        assert!(install(&dir, &paks, &pak).is_err());
        assert!(!dir.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    #[cfg(windows)]
    fn a_pak_in_use_cannot_be_replaced() {
        use std::os::windows::fs::OpenOptionsExt;
        let root = folder("in-use");
        let (paks, pak, dir) = install_folders(&root);
        install(&dir, &paks, &pak).unwrap();
        let installed = dir.join("RogueServer_P.pak");
        // As the game opens it: others may only read (FILE_SHARE_READ).
        let game = std::fs::OpenOptions::new().read(true).share_mode(1).open(&installed).unwrap();
        // The same pak for a second game: fine.
        install(&dir, &paks, &pak).unwrap();
        std::fs::write(&pak, b"pak v2").unwrap();
        assert!(install(&dir, &paks, &pak).unwrap_err().contains("still in use"));
        assert_eq!(std::fs::read(&installed).unwrap(), b"pak");
        drop(game);
        install(&dir, &paks, &pak).unwrap();
        assert_eq!(std::fs::read(&installed).unwrap(), b"pak v2");
        let _ = std::fs::remove_dir_all(&root);
    }
}
