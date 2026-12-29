//! Rogue Revival launcher: starts the player's own Rogue Company install
//! against a community server, with launch arguments only. No patch, no hosts file, no
//! certificate, no administrator rights. While a game runs, it keeps a
//! tunnel to the server's relay, through which the other players join the
//! matches this player hosts: no port to open. The server's content pak
//! (its new items) goes in a folder only the games it starts read
//! ([`saved`]): the game's own install is left as it is.

mod anticheat;
mod bindings;
mod content;
mod files;
mod game;
mod instances;
mod saved;
mod server;
mod updates;

use instances::{Instance, Running};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;
use tauri::{Emitter, Manager};

/// The tunnel to the server's relay, from the first Play until the last
/// game closes. The games share it: the relay reaches the one that hosts.
static TUNNEL: Mutex<Option<Tunnel>> = Mutex::new(None);

struct Tunnel {
    /// It follows the PC from one network to another by itself.
    agent: rcserver_relay::Agent,
    /// The relay it reaches.
    relay: SocketAddr,
    /// The last Play that used it.
    started: Instant,
}

/// The games the launcher started (loaded from `instances.json` on first use).
static TRACKED: Mutex<Option<Vec<Instance>>> = Mutex::new(None);

/// When `instances.json` was last written: the games' `last_seen` moves at
/// every poll, the file once a minute.
static TRACKED_SAVED: Mutex<u64> = Mutex::new(0);

/// One Play at a time, so that two clicks cannot start one account twice.
static PLAYING: Mutex<()> = Mutex::new(());

/// One content download at a time.
static DOWNLOADING: Mutex<()> = Mutex::new(());

/// The server a new install starts with.
const DEFAULT_SERVER: &str = "rcps.duckdns.org";

/// A server the player saved.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct SavedServer {
    /// As the player typed it.
    address: String,
    /// Its name, as it last answered.
    name: String,
}

/// What the launcher remembers between runs.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    /// The game executable chosen by hand; none: the Steam install's.
    game_path: Option<String>,
    /// The address of the server Home plays on.
    server: String,
    /// The player's servers.
    servers: Vec<SavedServer>,
    /// The server's content pak downloads as soon as it changes.
    auto_download: bool,
    /// A content update flashes the launcher in the taskbar.
    notify: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            game_path: None,
            server: DEFAULT_SERVER.to_string(),
            servers: vec![SavedServer { address: DEFAULT_SERVER.to_string(), name: "Rogue Revival".to_string() }],
            auto_download: true,
            notify: true,
        }
    }
}

fn config_file(app: &tauri::AppHandle, name: &str) -> Result<PathBuf, String> {
    let dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.join(name))
}

#[tauri::command]
fn load_settings(app: tauri::AppHandle) -> Settings {
    config_file(&app, "settings.json")
        .ok()
        .and_then(|file| std::fs::read_to_string(file).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

#[tauri::command]
fn save_settings(app: tauri::AppHandle, settings: Settings) -> Result<(), String> {
    let text = serde_json::to_string_pretty(&settings).map_err(|e| e.to_string())?;
    files::replace(&config_file(&app, "settings.json")?, &text).map_err(|e| e.to_string())
}

/// The state Play depends on.
#[derive(Serialize)]
struct Status {
    /// The game executable Play starts.
    exe: Option<String>,
    /// Whether the player chose the game's folder (else Steam's install).
    chosen: bool,
    steam_installed: bool,
    steam_running: bool,
    /// The running games: the launcher's in the order they started, then
    /// the others.
    games: Vec<Running>,
    /// The relay tunnel; none: not started (no game, or no relay).
    relay: Option<RelayStatus>,
}

#[derive(Serialize)]
struct RelayStatus {
    /// The relay answers.
    connected: bool,
    /// A game hosts a match (listens for players).
    hosting: bool,
    /// The players in the hosted match through the relay.
    players: usize,
}

/// The tunnel's state, after closing it if its games are gone (or none
/// started in time).
fn relay_status(game_running: bool) -> Option<RelayStatus> {
    let mut tunnel = TUNNEL.lock().unwrap_or_else(|e| e.into_inner());
    if !game_running && tunnel.as_ref().is_some_and(|t| t.started.elapsed() > content::GAME_START) {
        *tunnel = None;
    }
    tunnel.as_ref().map(|t| RelayStatus {
        connected: t.agent.connected(),
        hosting: t.agent.listen_port().is_some(),
        players: t.agent.players(),
    })
}

fn load_tracked(file: Option<&Path>) -> Vec<Instance> {
    file.map(instances::load::<Vec<Instance>>).unwrap_or_default()
}

/// The running games, after forgetting the launcher's that closed and
/// adding their time to `playtime.json`.
fn running_games(app: &tauri::AppHandle, processes: &[(u32, String)]) -> Vec<Running> {
    let file = config_file(app, "instances.json").ok();
    let mut tracked = TRACKED.lock().unwrap_or_else(|e| e.into_inner());
    let tracked = tracked.get_or_insert_with(|| load_tracked(file.as_deref()));
    let now = content::now_secs();
    let (running, closed) = instances::reconcile(tracked, &game::game_pids(processes), now);
    if !closed.is_empty() {
        if let Ok(playtime_file) = config_file(app, "playtime.json") {
            let mut playtime: instances::Playtime = instances::load(&playtime_file);
            instances::add(&mut playtime, &closed);
            instances::save(&playtime_file, &playtime);
        }
    }
    let mut saved = TRACKED_SAVED.lock().unwrap_or_else(|e| e.into_inner());
    if !closed.is_empty() || (!tracked.is_empty() && now >= *saved + 60) {
        if let Some(file) = &file {
            instances::save(file, tracked.as_slice());
            *saved = now;
        }
    }
    running
}

fn track(app: &tauri::AppHandle, instance: Instance) {
    let file = config_file(app, "instances.json").ok();
    let mut tracked = TRACKED.lock().unwrap_or_else(|e| e.into_inner());
    let tracked = tracked.get_or_insert_with(|| load_tracked(file.as_deref()));
    tracked.retain(|known| known.pid != instance.pid);
    tracked.push(instance);
    if let Some(file) = &file {
        instances::save(file, tracked.as_slice());
    }
}

/// The time played on each server, the server played last first.
#[tauri::command]
fn playtime(app: tauri::AppHandle) -> Result<Vec<instances::PlayedOn>, String> {
    let playtime: instances::Playtime = instances::load(&config_file(&app, "playtime.json")?);
    let tracked = TRACKED.lock().unwrap_or_else(|e| e.into_inner());
    Ok(instances::summary(&playtime, tracked.as_deref().unwrap_or(&[])))
}

/// The launcher's releases, and whether a newer one is out.
#[derive(Serialize)]
struct Updates {
    current: String,
    /// Latest first.
    releases: Vec<updates::Release>,
    /// The latest release is newer than this launcher.
    available: bool,
}

#[tauri::command]
async fn check_updates() -> Result<Updates, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let releases = updates::releases()?;
        let current = env!("CARGO_PKG_VERSION").to_string();
        let available = releases.first().is_some_and(|latest| updates::newer(&latest.version, &current));
        Ok(Updates { current, releases, available })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Opens a web page in the player's browser.
#[tauri::command]
fn open_url(app: tauri::AppHandle, url: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    if !url.starts_with("https://") {
        return Err("only https links open".to_string());
    }
    app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
}

/// The executable to start: the chosen one, else the Steam install's.
fn game_exe(game_path: Option<&str>) -> Option<PathBuf> {
    match game_path.filter(|path| !path.trim().is_empty()) {
        Some(path) => game::exe_in(Path::new(path)),
        None => game::detect(),
    }
}

#[tauri::command]
async fn status(app: tauri::AppHandle, game_path: Option<String>) -> Status {
    tauri::async_runtime::spawn_blocking(move || {
        let processes = game::process_list();
        let chosen = game_path.as_deref().is_some_and(|path| !path.trim().is_empty());
        let games = running_games(&app, &processes);
        let exe = game_exe(game_path.as_deref());
        if games.is_empty() {
            // What the launcher left there before 0.2.0.
            if let Some(paks) = exe.as_deref().and_then(content::paks_dir) {
                content::remove_old(&paks);
            }
        }
        Status {
            exe: exe.map(|exe| exe.display().to_string()),
            chosen,
            steam_installed: game::steam_dir().is_some(),
            steam_running: processes.iter().any(|(_, name)| name == "steam.exe"),
            relay: relay_status(!games.is_empty()),
            games,
        }
    })
    .await
    .unwrap_or(Status {
        exe: None,
        chosen: false,
        steam_installed: false,
        steam_running: false,
        games: Vec::new(),
        relay: None,
    })
}

/// The game executable in a folder (or next to a file) the player picked.
#[tauri::command]
fn game_in(path: String) -> Result<String, String> {
    game::exe_in(Path::new(&path))
        .map(|exe| exe.display().to_string())
        .ok_or_else(|| "Rogue Company is not in this folder".to_string())
}

/// A server that answered.
#[derive(Serialize)]
struct ServerCheck {
    base: String,
    info: server::Info,
}

#[tauri::command]
async fn check_server(address: String) -> Result<ServerCheck, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = server::base_url(&address)?;
        let info = server::fetch_info(&base)?;
        Ok(ServerCheck { base, info })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn start_steam() -> Result<(), String> {
    game::start_steam()
}

/// The server's anti-cheat in the launcher's cache; none: it has none.
fn fetch_anticheat(app: &tauri::AppHandle, base: &str) -> Result<Option<PathBuf>, String> {
    let cache = app.path().app_cache_dir().map_err(|e| e.to_string())?;
    let _one = DOWNLOADING.lock().unwrap_or_else(|e| e.into_inner());
    anticheat::fetch(&cache, base)
}

/// How far a content download got.
#[derive(Clone, Serialize)]
struct Progress {
    received: u64,
    total: u64,
}

/// The server's pak in the launcher's cache, downloaded if the cached copy
/// is not the server's; the window hears the download's progress.
fn fetch_pak(app: &tauri::AppHandle, base: &str, manifest: &content::Manifest) -> Result<PathBuf, String> {
    let cache = app.path().app_cache_dir().map_err(|e| e.to_string())?;
    let _one = DOWNLOADING.lock().unwrap_or_else(|e| e.into_inner());
    content::cached(&content::PAK, &cache, base, manifest, |received, total| {
        let _ = app.emit("content-progress", Progress { received, total });
    })
}

/// Starts the game against the server at `address`; its process id.
#[tauri::command]
async fn play(app: tauri::AppHandle, game_path: Option<String>, address: String) -> Result<u32, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _one = PLAYING.lock().unwrap_or_else(|e| e.into_inner());
        let exe = game_exe(game_path.as_deref()).ok_or("Rogue Company was not found: choose its folder")?;
        let processes = game::process_list();
        if !processes.iter().any(|(_, name)| name == "steam.exe") {
            return Err("Steam is not running: start it and sign in first".to_string());
        }
        let base = server::base_url(&address)?;
        let running = running_games(&app, &processes);
        if let Some(refusal) = instances::refusal(&running) {
            return Err(refusal);
        }
        let info = server::fetch_info(&base)?;
        let paks = content::paks_dir(&exe).ok_or("bad game path")?;
        let pak = match content::fetch_manifest(&content::PAK, &base)? {
            Some(manifest) => Some(fetch_pak(&app, &base, &manifest)?),
            None => None,
        };
        let anticheat = fetch_anticheat(&app, &base)?;
        // The tunnel first, so the relay knows it by the time a game hosts.
        // Without it the game still plays; only the matches this player
        // hosts would need their port open.
        let relay = info.relay_port.and_then(|port| server::relay_addr(&base, port).ok());
        {
            let mut tunnel = TUNNEL.lock().unwrap_or_else(|e| e.into_inner());
            match tunnel.as_mut() {
                // The running games' tunnel: it stays.
                Some(current) if relay == Some(current.relay) => current.started = Instant::now(),
                _ => {
                    *tunnel = relay.and_then(|relay| {
                        rcserver_relay::Agent::start(relay, game::listen_port)
                            .ok()
                            .map(|agent| Tunnel { agent, relay, started: Instant::now() })
                    });
                }
            }
        }
        let game_data = saved::game_data().ok_or("the game's settings folder was not found")?;
        saved::prepare(&game_data).map_err(|e| format!("the game's settings folder could not be made ({e})"))?;
        // The key bindings of the player's Input.ini, which the game would
        // otherwise reset to the server's profile.
        let bindings = bindings::read().and_then(|profile| server::post_bindings(&base, &profile));
        // The server's new items.
        let session = saved::paks(&game_data);
        match &pak {
            Some(pak) => content::install(&session, &paks, pak)?,
            None => content::uninstall(&session),
        }
        content::remove_old(&paks);
        let launch = game::Launch { bindings };
        let pid = match &anticheat {
            Some(program) => {
                let order = anticheat::Order {
                    exe: &exe,
                    server: &base,
                    build: &info.game_build,
                    bindings: launch.bindings.as_deref(),
                };
                anticheat::start(program, &order)?
            }
            None => game::launch(&exe, &base, &info.game_build, &launch)?,
        };
        let now = content::now_secs();
        track(&app, Instance { pid, server: base, name: info.name.clone(), started_at: now, last_seen: now });
        Ok(pid)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Ends a running game.
#[tauri::command]
async fn stop_game(pid: u32) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || game::stop(pid))
        .await
        .map_err(|e| e.to_string())?
}

/// The server's content pak and the launcher's copy of it.
#[derive(Serialize)]
struct ContentState {
    /// The server's pak; none: it hands out none.
    manifest: Option<content::Manifest>,
    /// The launcher's copy of it.
    cached: Option<content::Cached>,
    /// The copy the launcher's running game reads: none when none runs, else
    /// whether it is the server's.
    installed: Option<bool>,
}

fn content_state_of(app: &tauri::AppHandle, manifest: Option<content::Manifest>) -> Result<ContentState, String> {
    let cache = app.path().app_cache_dir().map_err(|e| e.to_string())?;
    // The launcher's own game: the others do not read that folder.
    let playing = running_games(app, &game::process_list()).iter().any(|game| game.instance.is_some());
    let session = saved::game_data().filter(|_| playing).map(|data| saved::paks(&data));
    Ok(ContentState {
        cached: manifest.as_ref().map(|m| content::cached_state(&cache, m)),
        installed: manifest.as_ref().zip(session).and_then(|(m, dir)| content::installed_state(&dir, m)),
        manifest,
    })
}

#[tauri::command]
async fn content_state(app: tauri::AppHandle, address: String) -> Result<ContentState, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = server::base_url(&address)?;
        let manifest = content::fetch_manifest(&content::PAK, &base)?;
        content_state_of(&app, manifest)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Downloads the server's content pak into the launcher's cache (the
/// window hears `content-progress`); the games get it at their next start.
#[tauri::command]
async fn download_content(app: tauri::AppHandle, address: String) -> Result<ContentState, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = server::base_url(&address)?;
        let manifest = content::fetch_manifest(&content::PAK, &base)?;
        if let Some(manifest) = &manifest {
            fetch_pak(&app, &base, manifest)?;
        }
        content_state_of(&app, manifest)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Opens one of the folders the player may want to look into: the game's
/// logs, the game's install, or the launcher's content cache.
#[tauri::command]
fn open_folder(app: tauri::AppHandle, which: String, game_path: Option<String>) -> Result<(), String> {
    let folder = match which.as_str() {
        "logs" => saved::game_data()
            .map(|data| saved::find(&data, "Logs"))
            .ok_or("the logs folder cannot be found")?,
        "game" => game_exe(game_path.as_deref())
            .and_then(|exe| Some(exe.parent()?.parent()?.parent()?.parent()?.to_path_buf()))
            .ok_or("Rogue Company was not found")?,
        "content" => app.path().app_cache_dir().map_err(|e| e.to_string())?,
        _ => return Err("unknown folder".to_string()),
    };
    if !folder.is_dir() {
        return Err(format!("{} does not exist yet", folder.display()));
    }
    // By its path: by its name alone, an explorer.exe next to the launcher
    // (the Downloads folder) would start instead.
    let explorer = std::env::var_os("SystemRoot").map_or_else(|| "explorer".into(), |dir| PathBuf::from(dir).join("explorer.exe"));
    std::process::Command::new(explorer)
        .arg(&folder)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Opened twice: the first window comes to the front. Two launchers
        // would write over each other's settings and games.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _dir| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            load_settings,
            save_settings,
            status,
            game_in,
            check_server,
            start_steam,
            play,
            stop_game,
            content_state,
            download_content,
            open_folder,
            playtime,
            check_updates,
            open_url,
        ])
        .run(tauri::generate_context!())
        .expect("error while running the Rogue Revival launcher");
}
