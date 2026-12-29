//! The RCPS server a player connects to: the address they typed, and what
//! the server says about itself (`GET /rcps/info`).

use serde::{Deserialize, Serialize};
use std::net::{SocketAddr, ToSocketAddrs};
use std::time::Duration;

/// The HTTP port of a server address typed without one: the one the
/// server's Compose stack publishes.
const DEFAULT_PORT: u16 = 8090;

/// What `GET /rcps/info` answers.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Info {
    pub name: String,
    #[serde(default)]
    pub motd: String,
    pub game_build: String,
    #[serde(default)]
    pub players_online: u64,
    #[serde(default)]
    pub server_version: String,
    /// The UDP port of the server's relay for hosted matches (none: the
    /// server has no relay).
    #[serde(default)]
    pub relay_port: Option<u16>,
    /// When the server started, in seconds since 1970 (newer servers only).
    #[serde(default)]
    pub started_at: Option<u64>,
}

/// The relay's tunnel address: the host of the server at `base`, on `port`.
pub fn relay_addr(base: &str, port: u16) -> Result<SocketAddr, String> {
    let host = host_of(base).ok_or("bad server address")?;
    let found: Vec<SocketAddr> = (host.as_str(), port)
        .to_socket_addrs()
        .map_err(|e| format!("the relay cannot be found ({e})"))?
        .collect();
    found
        .iter()
        .find(|addr| addr.is_ipv4())
        .or(found.first())
        .copied()
        .ok_or_else(|| "the relay cannot be found".to_string())
}

/// The host of a base URL, without an IPv6 address's brackets.
fn host_of(base: &str) -> Option<String> {
    let rest = base.split_once("://").map_or(base, |(_, rest)| rest);
    let authority = rest.split('/').next()?;
    let host = match authority.strip_prefix('[') {
        Some(v6) => v6.split(']').next()?,
        None => authority.rsplit_once(':').map_or(authority, |(host, _)| host),
    };
    (!host.is_empty()).then(|| host.to_string())
}

/// The base URL of the address a player typed: `host[:port]` (plain HTTP,
/// port [`DEFAULT_PORT`] unless given) or a full `http(s)://` URL, without
/// the trailing slash.
pub fn base_url(address: &str) -> Result<String, String> {
    let address = address.trim();
    if address.is_empty() {
        return Err("enter the server's address".to_string());
    }
    if address.contains(char::is_whitespace) {
        return Err("the address cannot contain spaces".to_string());
    }
    let (scheme, rest, typed_scheme) = match address.split_once("://") {
        Some((scheme, rest)) => {
            let scheme = scheme.to_ascii_lowercase();
            if scheme != "http" && scheme != "https" {
                return Err("use an http:// or https:// address".to_string());
            }
            (scheme, rest, true)
        }
        None => ("http".to_string(), address, false),
    };
    let rest = rest.trim_end_matches('/');
    let authority = rest.split('/').next().unwrap_or_default();
    let path = &rest[authority.len()..];
    // The port follows the last colon, outside an IPv6 address's brackets.
    let host_end = authority.rfind(']').map_or(0, |i| i + 1);
    let has_port = authority[host_end..].contains(':');
    let host = match has_port {
        true => &authority[..host_end.max(authority.rfind(':').unwrap_or(0))],
        false => authority,
    };
    if host.is_empty() || host == "[]" {
        return Err("the address has no host".to_string());
    }
    // A bare host gets the default port; a typed scheme implies its own.
    let port = match has_port || typed_scheme {
        true => String::new(),
        false => format!(":{DEFAULT_PORT}"),
    };
    Ok(format!("{scheme}://{authority}{port}{path}"))
}

/// What the server at `base` says about itself.
pub fn fetch_info(base: &str) -> Result<Info, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(5))
        .timeout(Duration::from_secs(8))
        .build();
    let response = agent.get(&format!("{base}/rcps/info")).call().map_err(|e| match e {
        ureq::Error::Status(404, _) => "this address answers, but it is not an RCPS server".to_string(),
        ureq::Error::Status(code, _) => format!("the server answered with an error ({code})"),
        ureq::Error::Transport(t) => format!("the server cannot be reached ({})", transport_reason(&t)),
    })?;
    let info: Info =
        response.into_json().map_err(|_| "this address answers, but it is not an RCPS server".to_string())?;
    if !valid_build(&info.game_build) {
        return Err("the server names a game build that cannot be".to_string());
    }
    Ok(info)
}

/// A build such as "3.6.4948". It goes on the game's command line, which
/// Unreal reads as one text: a space would let the server add arguments.
fn valid_build(build: &str) -> bool {
    (1..=32).contains(&build.len()) && build.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

/// Uploads the key bindings `profile` to the server at `base` for the next
/// login; the key the game's API base carries. None when the server takes
/// none (an older server, or an error): the game then keeps the profile the
/// server has.
pub fn post_bindings(base: &str, profile: &std::collections::BTreeMap<u32, String>) -> Option<String> {
    #[derive(Deserialize)]
    struct Answer {
        key: String,
    }
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(5))
        .timeout(Duration::from_secs(8))
        .build();
    let request = agent.post(&format!("{base}/rcps/bindings"));
    let answer: Answer = request.send_json(serde_json::json!({ "bindings": profile })).ok()?.into_json().ok()?;
    let key = answer.key;
    (key.len() == 32 && key.bytes().all(|b| b.is_ascii_hexdigit())).then_some(key)
}

fn transport_reason(error: &ureq::Transport) -> String {
    use ureq::ErrorKind::*;
    match error.kind() {
        Dns => "unknown host".to_string(),
        ConnectionFailed => "connection refused or timed out".to_string(),
        InvalidUrl | UnknownScheme => "bad address".to_string(),
        Io => "the connection dropped".to_string(),
        _ => error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_addresses_become_base_urls() {
        let ok = |typed: &str| base_url(typed).unwrap();
        assert_eq!(ok("203.0.113.7"), "http://203.0.113.7:8090");
        assert_eq!(ok(" 203.0.113.7:9090 "), "http://203.0.113.7:9090");
        assert_eq!(ok("rc.example.com"), "http://rc.example.com:8090");
        assert_eq!(ok("https://rc.example.com/"), "https://rc.example.com");
        assert_eq!(ok("HTTP://203.0.113.7:8080"), "http://203.0.113.7:8080");
        assert_eq!(ok("[2001:db8::1]"), "http://[2001:db8::1]:8090");
        assert_eq!(ok("[2001:db8::1]:8081"), "http://[2001:db8::1]:8081");
        assert_eq!(ok("203.0.113.7/rcps/"), "http://203.0.113.7:8090/rcps");
        assert_eq!(ok("https://rc.example.com/rcps"), "https://rc.example.com/rcps");
        assert!(base_url("").is_err());
        assert!(base_url("rc example.com").is_err());
        assert!(base_url("ftp://rc.example.com").is_err());
        assert!(base_url("http://").is_err());
        assert!(base_url(":8080").is_err());
    }

    #[test]
    fn the_info_of_an_rcps_server_reads() {
        let info: Info = serde_json::from_str(
            r#"{"name":"RCPS","motd":"Welcome","game_build":"3.6.4948","players_online":3,"server_version":"0.1.0"}"#,
        )
        .unwrap();
        assert_eq!(info.name, "RCPS");
        assert_eq!(info.players_online, 3);
        assert_eq!(info.game_build, "3.6.4948");
        assert_eq!(info.relay_port, None, "a server without a relay");
        assert_eq!(info.started_at, None, "an older server");
        let info: Info =
            serde_json::from_str(r#"{"name":"RCPS","game_build":"3.6.4948","relay_port":7700,"started_at":1766000000}"#)
                .unwrap();
        assert_eq!(info.relay_port, Some(7700));
        assert_eq!(info.started_at, Some(1766000000));
    }

    #[test]
    fn the_relay_is_on_the_servers_host() {
        assert_eq!(relay_addr("http://203.0.113.7:8080", 7700).unwrap(), "203.0.113.7:7700".parse().unwrap());
        assert_eq!(relay_addr("https://203.0.113.7/rcps", 7700).unwrap(), "203.0.113.7:7700".parse().unwrap());
        assert_eq!(relay_addr("http://[2001:db8::1]:8080", 7700).unwrap(), "[2001:db8::1]:7700".parse().unwrap());
        assert!(relay_addr("http://", 7700).is_err());
    }

    #[test]
    fn a_build_adds_nothing_to_the_games_command_line() {
        assert!(valid_build("3.6.4948"));
        assert!(valid_build("3.6.4948.16"));
        assert!(!valid_build(""));
        assert!(!valid_build("3.6.4948 -ExecCmds=quit"));
        assert!(!valid_build("3.6.4948\" -log"));
        assert!(!valid_build("../3.6"));
    }
}
