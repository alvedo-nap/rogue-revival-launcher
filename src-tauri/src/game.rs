//! The player's Rogue Company install: finding it through Steam, telling
//! whether Steam and the game run, and starting the game against a server.
//!
//! The game is started by launch arguments only, the way the EasyAntiCheat
//! bootstrapper starts it, plus the two that point it at the server:
//! `-servicediscoveryurl` (the Discovery request) and `-hirezapi` (the base
//! of the login API), and the one that gives it a saved folder of its own
//! ([`crate::saved`]). The executable, the hosts file and the certificate
//! store are left untouched.

use std::path::{Path, PathBuf};

/// Rogue Company's Steam app id.
pub const STEAM_APP_ID: &str = "872200";

/// The game executable, relative to the install folder.
const EXE_IN_INSTALL: &str = r"RogueCompany\Binaries\Win64\RogueCompany.exe";

/// The game executable of the Steam install, if Steam has one.
pub fn detect() -> Option<PathBuf> {
    let steam = steam_dir()?;
    libraries(&steam).into_iter().find_map(|library| {
        let apps = library.join("steamapps");
        let manifest = apps.join(format!("appmanifest_{STEAM_APP_ID}.acf"));
        let install_dir = std::fs::read_to_string(manifest)
            .ok()
            .and_then(|text| vdf_values(&text, "installdir").into_iter().next())
            .unwrap_or_else(|| "Rogue Company".to_string());
        let exe = apps.join("common").join(install_dir).join(EXE_IN_INSTALL);
        exe.is_file().then_some(exe)
    })
}

/// The game executable in `path` (the install folder, its `RogueCompany`
/// folder or the `Win64` folder) or next to it (a file in one of them).
pub fn exe_in(path: &Path) -> Option<PathBuf> {
    let folder = if path.is_file() { path.parent()? } else { path };
    [EXE_IN_INSTALL, r"Binaries\Win64\RogueCompany.exe", "RogueCompany.exe"]
        .iter()
        .map(|relative| folder.join(relative))
        // The install folder's own RogueCompany.exe is the anti-cheat
        // bootstrapper, not the game: only take one that sits in Win64.
        .find(|exe| {
            exe.is_file()
                && exe
                    .parent()
                    .and_then(Path::file_name)
                    .is_some_and(|dir| dir.eq_ignore_ascii_case("win64"))
        })
}

/// Steam's folder, from the registry.
pub fn steam_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
        use winreg::RegKey;
        let value = |root, key: &str, name: &str| {
            RegKey::predef(root).open_subkey(key).ok()?.get_value::<String, _>(name).ok()
        };
        value(HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath")
            .or_else(|| value(HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath"))
            .or_else(|| value(HKEY_LOCAL_MACHINE, r"SOFTWARE\Valve\Steam", "InstallPath"))
            .map(PathBuf::from)
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Steam's library folders: its own, then each one `libraryfolders.vdf` lists.
fn libraries(steam: &Path) -> Vec<PathBuf> {
    let mut libraries = vec![steam.to_path_buf()];
    let listed = std::fs::read_to_string(steam.join(r"steamapps\libraryfolders.vdf"));
    for path in listed.map(|text| vdf_values(&text, "path")).unwrap_or_default() {
        let path = PathBuf::from(path);
        if !libraries.contains(&path) {
            libraries.push(path);
        }
    }
    libraries
}

/// The values of `key` in a Valve KeyValues text (`"key" "value"` pairs,
/// backslash escapes).
fn vdf_values(text: &str, key: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '"' {
            continue;
        }
        let mut token = String::new();
        while let Some(c) = chars.next() {
            match c {
                '"' => break,
                '\\' => token.extend(chars.next()),
                c => token.push(c),
            }
        }
        tokens.push(token);
    }
    tokens
        .windows(2)
        .filter(|pair| pair[0].eq_ignore_ascii_case(key))
        .map(|pair| pair[1].clone())
        .collect()
}

/// The process ids of the running games.
pub fn game_pids(processes: &[(u32, String)]) -> Vec<u32> {
    processes
        .iter()
        .filter(|(_, name)| name == "roguecompany.exe")
        .map(|(pid, _)| *pid)
        .collect()
}

/// The running processes: (process id, lowercase image name).
pub fn process_list() -> Vec<(u32, String)> {
    processes()
}

/// Ends the game process `pid` (refused for any other process).
pub fn stop(pid: u32) -> Result<(), String> {
    if !game_pids(&processes()).contains(&pid) {
        return Err("this game is not running".to_string());
    }
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
        let process = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if process.is_null() {
            return Err("the game cannot be stopped from here".to_string());
        }
        let ended = TerminateProcess(process, 1);
        CloseHandle(process);
        if ended == 0 {
            return Err("the game cannot be stopped from here".to_string());
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        Err("not supported here".to_string())
    }
}

/// The running processes: (process id, lowercase image name).
fn processes() -> Vec<(u32, String)> {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
            TH32CS_SNAPPROCESS,
        };
        let mut processes = Vec::new();
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return processes;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snapshot, &mut entry);
        while more != 0 {
            let name = &entry.szExeFile;
            let len = name.iter().position(|&c| c == 0).unwrap_or(name.len());
            let name = String::from_utf16_lossy(&name[..len]).to_ascii_lowercase();
            processes.push((entry.th32ProcessID, name));
            more = Process32NextW(snapshot, &mut entry);
        }
        CloseHandle(snapshot);
        processes
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// The ports the game listens on for players when it hosts a match:
/// Unreal's default, or the next free one when that is taken.
const LISTEN_PORTS: std::ops::Range<u16> = 7777..7877;

/// The UDP port the running game listens on for players (it hosts a
/// match), if any.
pub fn listen_port() -> Option<u16> {
    let games: Vec<u32> = processes()
        .into_iter()
        .filter(|(_, name)| name == "roguecompany.exe")
        .map(|(pid, _)| pid)
        .collect();
    if games.is_empty() {
        return None;
    }
    udp_ports()
        .into_iter()
        .filter(|(pid, port)| games.contains(pid) && LISTEN_PORTS.contains(port))
        .map(|(_, port)| port)
        .min()
}

/// (owning process id, local port) of each IPv4 UDP socket.
fn udp_ports() -> Vec<(u32, u16)> {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::NetworkManagement::IpHelper::{
            GetExtendedUdpTable, MIB_UDPTABLE_OWNER_PID, UDP_TABLE_OWNER_PID,
        };
        use windows_sys::Win32::Networking::WinSock::AF_INET;
        let family = u32::from(AF_INET);
        let mut size = 0u32;
        GetExtendedUdpTable(std::ptr::null_mut(), &mut size, 0, family, UDP_TABLE_OWNER_PID, 0);
        // Room for a few sockets opened between the two calls; u32s keep the
        // table aligned.
        let mut table = vec![0u32; size as usize / 4 + 64];
        let mut size = (table.len() * 4) as u32;
        let failed = GetExtendedUdpTable(table.as_mut_ptr().cast(), &mut size, 0, family, UDP_TABLE_OWNER_PID, 0);
        if failed != 0 {
            return Vec::new();
        }
        let table = &*table.as_ptr().cast::<MIB_UDPTABLE_OWNER_PID>();
        std::slice::from_raw_parts(table.table.as_ptr(), table.dwNumEntries as usize)
            .iter()
            // The port is in network order, in the low 16 bits.
            .map(|row| (row.dwOwningPid, u16::from_be(row.dwLocalPort as u16)))
            .collect()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Starts Steam (it signs the player in and hands the game its session ticket).
pub fn start_steam() -> Result<(), String> {
    let steam = steam_dir().map(|dir| dir.join("steam.exe")).filter(|exe| exe.is_file());
    let Some(steam) = steam else {
        return Err("Steam is not installed".to_string());
    };
    std::process::Command::new(steam).spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// The game drops the first character of the `-servicediscoveryurl=` value,
/// so the URL comes one character late. Without it the request goes to
/// `ttp://...`, fails, and the game uses the Discovery data it cached last
/// time.
const DISCOVERY_URL_PAD: char = '_';

/// How a game starts.
#[derive(Debug, Clone, Default)]
pub struct Launch {
    /// The key of the key bindings uploaded for this game (see
    /// [`crate::bindings`]), which its login hands the server.
    pub bindings: Option<String>,
}

/// The game's API base for `launch` on the server at `base`: the game puts
/// its paths after the whole value (`/users/v1/login`...), the key
/// bindings' key first.
pub fn api_base(base: &str, launch: &Launch) -> String {
    match &launch.bindings {
        Some(key) => format!("{base}/kb/{key}"),
        None => base.to_string(),
    }
}

/// The arguments that start the game against the server at `base` (an
/// `http(s)://host[:port]` URL) speaking build `build`.
pub fn launch_args(base: &str, build: &str, launch: &Launch) -> Vec<String> {
    vec![
        "-oss=steam".to_string(),
        "-hirezenv=RETAIL".to_string(),
        "-homedir=RogueCompany".to_string(),
        crate::saved::launch_arg(),
        // Player data over MCTS, as on the official service.
        "-nomfuncapi".to_string(),
        format!("-servicediscoveryurl={DISCOVERY_URL_PAD}{base}/Discovery/RogueCompany/PC/{build}?sandbox=RETAIL"),
        format!("-hirezapi={}", api_base(base, launch)),
    ]
}

/// Starts the game at `exe` against the server at `base`; its process id.
pub fn launch(exe: &Path, base: &str, build: &str, launch: &Launch) -> Result<u32, String> {
    let dir = exe.parent().ok_or("bad game path")?;
    std::process::Command::new(exe)
        .current_dir(dir)
        .args(launch_args(base, build, launch))
        .env("SteamAppId", STEAM_APP_ID)
        .env("SteamGameId", STEAM_APP_ID)
        .spawn()
        .map(|child| child.id())
        .map_err(|e| format!("could not start the game: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_folders_and_install_dir_are_read() {
        let folders = r#"
"libraryfolders"
{
	"0"
	{
		"path"		"C:\\Program Files (x86)\\Steam"
		"label"		""
		"apps"
		{
			"228980"		"423994087"
		}
	}
	"1"
	{
		"path"		"D:\\SteamLibrary"
		"apps"
		{
			"872200"		"30000000000"
		}
	}
}"#;
        assert_eq!(
            vdf_values(folders, "path"),
            [r"C:\Program Files (x86)\Steam", r"D:\SteamLibrary"]
        );
        let manifest = "\"AppState\"\n{\n\t\"appid\"\t\t\"872200\"\n\t\"installdir\"\t\t\"Rogue Company\"\n}";
        assert_eq!(vdf_values(manifest, "installdir"), ["Rogue Company"]);
    }

    #[test]
    fn the_launch_arguments_point_the_game_at_the_server() {
        let args = launch_args("http://203.0.113.7:8080", "3.6.4948", &Launch::default());
        assert!(args.contains(&"-oss=steam".to_string()));
        assert!(args.contains(&"-saveddirsuffix=RogueRevival".to_string()));
        assert!(args.contains(&"-hirezapi=http://203.0.113.7:8080".to_string()));
        assert!(!args.contains(&"-windowed".to_string()));
        let discovery = args.iter().find_map(|a| a.strip_prefix("-servicediscoveryurl=")).unwrap();
        // What the game keeps: the value past its 22-character skip.
        let switch = "-servicediscoveryurl=".len();
        assert_eq!(switch, 21);
        assert_eq!(
            &discovery[22 - switch..],
            "http://203.0.113.7:8080/Discovery/RogueCompany/PC/3.6.4948?sandbox=RETAIL"
        );
    }

    #[test]
    fn the_key_bindings_key_goes_in_the_api_base() {
        let key = "0123456789abcdef0123456789abcdef".to_string();
        let launch = Launch { bindings: Some(key) };
        let base = "http://203.0.113.7:8090";
        assert_eq!(api_base(base, &launch), format!("{base}/kb/0123456789abcdef0123456789abcdef"));
        assert_eq!(api_base(base, &Launch::default()), base);
    }

    #[test]
    fn udp_sockets_are_listed_with_their_process() {
        // A socket of this process shows up, with its port.
        let socket = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let port = socket.local_addr().unwrap().port();
        assert!(udp_ports().contains(&(std::process::id(), port)));
    }

    #[test]
    fn the_game_is_found_from_any_of_its_folders() {
        let root = std::env::temp_dir().join(format!("rcps-launcher-test-{}", std::process::id()));
        let win64 = root.join(r"RogueCompany\Binaries\Win64");
        std::fs::create_dir_all(&win64).unwrap();
        std::fs::write(win64.join("RogueCompany.exe"), b"").unwrap();
        // The bootstrapper next to the install's folders is not the game.
        std::fs::write(root.join("RogueCompany.exe"), b"").unwrap();
        let exe = win64.join("RogueCompany.exe");
        assert_eq!(exe_in(&root), Some(exe.clone()));
        assert_eq!(exe_in(&root.join("RogueCompany")), Some(exe.clone()));
        assert_eq!(exe_in(&win64), Some(exe.clone()));
        assert_eq!(exe_in(&exe), Some(exe.clone()));
        assert_eq!(exe_in(&root.join("RogueCompany.exe")), Some(exe.clone()));
        assert_eq!(exe_in(&root.join("missing")), None);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
