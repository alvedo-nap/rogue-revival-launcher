//! The game the launcher started: so that Play does not start it twice, a
//! launcher restarted while it runs still knows it, and the time played on
//! each server adds up.

use crate::files;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// A game the launcher started.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Instance {
    pub pid: u32,
    /// The base URL of the server it plays on.
    pub server: String,
    /// The server's name when the game started.
    #[serde(default)]
    pub name: String,
    /// When it started, in seconds since 1970.
    pub started_at: u64,
    /// When the launcher last saw it running, in seconds since 1970.
    #[serde(default)]
    pub last_seen: u64,
}

impl Instance {
    /// How long it played, as far as the launcher saw.
    pub fn played(&self) -> u64 {
        self.last_seen.saturating_sub(self.started_at)
    }
}

/// A running game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Running {
    pub pid: u32,
    /// None: a game the launcher did not start (Steam's Play button).
    pub instance: Option<Instance>,
}

/// The JSON array or map in `file`, empty when there is none.
pub fn load<T: Default + serde::de::DeserializeOwned>(file: &Path) -> T {
    std::fs::read_to_string(file)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn save<T: Serialize + ?Sized>(file: &Path, value: &T) {
    if let Ok(text) = serde_json::to_string_pretty(value) {
        let _ = files::replace(file, &text);
    }
}

/// The time played on a server, closed games only.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Played {
    pub seconds: u64,
    /// When the last game there closed, in seconds since 1970.
    pub last_played: u64,
    /// The server's name then.
    pub name: String,
}

/// The time played per server base URL.
pub type Playtime = BTreeMap<String, Played>;

/// The time played on a server, the running game included.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlayedOn {
    /// Its base URL.
    pub server: String,
    pub name: String,
    pub seconds: u64,
    /// In seconds since 1970.
    pub last_played: u64,
    /// The game plays there now.
    pub playing: bool,
}

/// Adds the closed games' time.
pub fn add(playtime: &mut Playtime, closed: &[Instance]) {
    for game in closed {
        let entry = playtime.entry(game.server.clone()).or_default();
        entry.seconds += game.played();
        entry.last_played = entry.last_played.max(game.last_seen);
        if !game.name.is_empty() {
            entry.name = game.name.clone();
        }
    }
}

/// The time played on each server, the running games included, the server
/// played last first.
pub fn summary(playtime: &Playtime, tracked: &[Instance]) -> Vec<PlayedOn> {
    let mut all = playtime.clone();
    add(&mut all, tracked);
    let mut list: Vec<PlayedOn> = all
        .into_iter()
        .map(|(server, played)| PlayedOn {
            playing: tracked.iter().any(|i| i.server == server),
            server,
            name: played.name,
            seconds: played.seconds,
            last_played: played.last_played,
        })
        .collect();
    list.sort_by_key(|p| std::cmp::Reverse(p.last_played));
    list
}

/// Drops the tracked games that are gone (`pids`: the running games, seen
/// at `now`), and lists the running games: the launcher's first, then the
/// others. Returns the closed ones too, to count their time.
pub fn reconcile(tracked: &mut Vec<Instance>, pids: &[u32], now: u64) -> (Vec<Running>, Vec<Instance>) {
    let (kept, closed): (Vec<Instance>, Vec<Instance>) = tracked.drain(..).partition(|i| pids.contains(&i.pid));
    *tracked = kept;
    for instance in tracked.iter_mut() {
        instance.last_seen = now;
    }
    let mut running: Vec<Running> = tracked
        .iter()
        .map(|instance| Running { pid: instance.pid, instance: Some(instance.clone()) })
        .collect();
    let others = pids.iter().filter(|pid| !tracked.iter().any(|instance| instance.pid == **pid));
    running.extend(others.map(|&pid| Running { pid, instance: None }));
    (running, closed)
}

/// Why the game cannot start now, if it cannot: it runs once at a time.
pub fn refusal(running: &[Running]) -> Option<String> {
    (!running.is_empty()).then(|| "Rogue Company is already running: close it first".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "http://203.0.113.7:8090";

    fn instance(pid: u32, started_at: u64) -> Instance {
        Instance { pid, server: BASE.to_string(), name: "Test".to_string(), started_at, last_seen: started_at }
    }

    #[test]
    fn closed_games_drop_and_count_their_time() {
        let mut tracked = vec![instance(10, 1_000), instance(20, 1_000)];
        let (running, closed) = reconcile(&mut tracked, &[10, 99], 1_600);
        assert_eq!(running.iter().map(|r| r.pid).collect::<Vec<_>>(), [10, 99]);
        assert!(running[1].instance.is_none());
        // Game 20 was never seen running after its start.
        assert_eq!(closed.iter().map(Instance::played).collect::<Vec<_>>(), [0]);
        assert_eq!(tracked[0].played(), 600);

        let (_, closed) = reconcile(&mut tracked, &[], 1_900);
        assert_eq!(closed[0].played(), 600, "counts up to the last time it was seen");
        let mut playtime = Playtime::new();
        add(&mut playtime, &closed);
        assert_eq!(playtime[BASE], Played { seconds: 600, last_played: 1_600, name: "Test".to_string() });

        // A running game counts in the summary, not in the saved time.
        let mut running = instance(40, 2_000);
        running.last_seen = 2_300;
        let list = summary(&playtime, &[running]);
        assert_eq!(list.len(), 1);
        assert_eq!((list[0].seconds, list[0].last_played, list[0].playing), (900, 2_300, true));
        assert_eq!(playtime[BASE].seconds, 600);

        let file = std::env::temp_dir().join(format!("rr-launcher-instances-{}.json", std::process::id()));
        save(&file, &[instance(1, 5)]);
        assert_eq!(load::<Vec<Instance>>(&file), [instance(1, 5)]);
        let _ = std::fs::remove_file(&file);
        assert!(load::<Vec<Instance>>(&file).is_empty());
    }

    #[test]
    fn the_game_runs_once() {
        let mut tracked = vec![instance(10, 0)];
        let (running, _) = reconcile(&mut tracked, &[10], 5);
        assert!(refusal(&running).unwrap().contains("already running"));
        assert_eq!(refusal(&[]), None);
    }
}
