//! The server's anti-cheat, for the servers that have one: a program of its
//! own that checks the game's files, starts the game and stays with it until
//! it closes. The launcher takes it from the server, signed by the server's
//! owner like the content pak ([`crate::content`]), and hands it what Play
//! needs; its messages go to the player as they are.

use crate::content::{self, PROGRAM};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::channel;
use std::time::Duration;

/// Checking the game's files takes this long at most, on a slow disk.
const CHECKED: Duration = Duration::from_secs(180);

/// What the program needs to start the game, on its standard input.
#[derive(Debug, Serialize)]
pub struct Order<'a> {
    /// The player's game executable.
    pub exe: &'a Path,
    /// The server's base URL.
    pub server: &'a str,
    /// The game build the server speaks.
    pub build: &'a str,
    /// The key of the key bindings uploaded for this game.
    pub bindings: Option<&'a str>,
}

/// What it answers, one JSON object on a line.
#[derive(Debug, Deserialize)]
#[serde(tag = "event", rename_all = "lowercase")]
enum Answer {
    Started { pid: u32 },
    Refused { message: String },
}

/// The anti-cheat of the server at `base`, downloaded into `cache` when it is
/// not there; none: the server has none.
pub fn fetch(cache: &Path, base: &str) -> Result<Option<PathBuf>, String> {
    let Some(manifest) = content::fetch_manifest(&PROGRAM, base)? else {
        return Ok(None);
    };
    // Each version in a folder of its own: the one of a running game is in use.
    let all = cache.join("anticheat");
    let version = manifest.sha256.get(..16).ok_or("the server's anti-cheat is unreadable")?;
    let own = all.join(version);
    for other in std::fs::read_dir(&all).into_iter().flatten().flatten() {
        if other.path() != own {
            let _ = std::fs::remove_dir_all(other.path());
        }
    }
    content::cached(&PROGRAM, &own, base, &manifest, |_, _| {}).map(Some)
}

/// Has `program` start the game; the game's process id.
pub fn start(program: &Path, order: &Order) -> Result<u32, String> {
    ask(Command::new(program), order, CHECKED)
}

fn ask(mut program: Command, order: &Order, wait: Duration) -> Result<u32, String> {
    let blocked = |e: std::io::Error| {
        format!("the server's anti-cheat could not be started ({e}): the antivirus may have blocked it")
    };
    let mut child = program
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(blocked)?;
    let mut line = serde_json::to_string(order).map_err(|e| e.to_string())?;
    line.push('\n');
    // It reads its order first; when it does not, its answer tells.
    if let Some(mut input) = child.stdin.take() {
        let _ = input.write_all(line.as_bytes());
    }
    let (said, heard) = channel();
    if let Some(output) = child.stdout.take() {
        std::thread::spawn(move || {
            let mut line = String::new();
            let _ = BufReader::new(output).read_line(&mut line);
            let _ = said.send(line);
        });
    }
    let answer = heard.recv_timeout(wait).map_err(|_| {
        let _ = child.kill();
        "the server's anti-cheat did not answer: try again".to_string()
    })?;
    match serde_json::from_str(&answer) {
        Ok(Answer::Started { pid }) => Ok(pid),
        Ok(Answer::Refused { message }) => Err(message),
        Err(_) => {
            let _ = child.kill();
            Err("the server's anti-cheat stopped before the game started: the antivirus may have blocked it".into())
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    fn order(exe: &Path) -> Order<'_> {
        Order {
            exe,
            server: "http://203.0.113.7:8090",
            build: "3.6.4948",
            bindings: None,
        }
    }

    /// A program that reads its order and then runs `then`.
    fn program(then: &str) -> Command {
        let mut command = Command::new("powershell");
        let script = format!("$order = [Console]::In.ReadLine() | ConvertFrom-Json; {then}");
        command.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
        command
    }

    #[test]
    fn the_anti_cheat_starts_the_game_or_tells_why_not() {
        let exe = Path::new(r"C:\Jeux vid\u{e9}o\RogueCompany.exe");
        let ask = |then: &str, secs: u64| super::ask(program(then), &order(exe), Duration::from_secs(secs));
        // It got the order, and stays after its answer.
        let started = r#"if ($order.build -eq '3.6.4948') { '{"event":"started","pid":42}' }; Start-Sleep 2"#;
        assert_eq!(ask(started, 60), Ok(42));
        let refused = r#"'{"event":"refused","message":"Verify the game in Steam."}'"#;
        assert_eq!(ask(refused, 60), Err("Verify the game in Steam.".into()));
        assert!(ask("exit 1", 60).unwrap_err().contains("stopped before"));
        assert!(ask("Start-Sleep 20", 1).unwrap_err().contains("did not answer"));
        let missing = super::ask(Command::new(r"C:\missing\AntiCheat.exe"), &order(exe), Duration::from_secs(1));
        assert!(missing.unwrap_err().contains("could not be started"));
    }
}
