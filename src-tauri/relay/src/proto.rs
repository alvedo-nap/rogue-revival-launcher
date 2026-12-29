//! The tunnel protocol between a host's [`crate::Agent`] and the
//! [`crate::Relay`], over UDP.
//!
//! Every message is [`MAGIC`], a kind byte, then its body (integers little
//! endian):
//!
//! | Kind | Direction | Body |
//! |---|---|---|
//! | 1 `HELLO` | agent to relay, every 2 s | session `u64`, the game's listen port `u16` (0: not hosting) |
//! | 2 `WELCOME` | relay to agent, for each HELLO | none |
//! | 3 `DATA` | both ways | match port `u16`, player slot `u16`, one game datagram |
//!
//! The session is a random number the agent draws at start: it names the
//! tunnel even if the host's router gives it a new outside address, or the
//! agent opens another socket on another network. A DATA from the relay
//! carries what the player in `slot` of the match on `port` sent; a DATA from
//! the agent carries what the listen server answered them.

/// The first bytes of every tunnel message (protocol version 1).
pub const MAGIC: [u8; 4] = *b"RCR1";

const HELLO: u8 = 1;
const WELCOME: u8 = 2;
const DATA: u8 = 3;

/// The largest UDP payload: receive buffers this size never truncate one.
pub const MAX_DATAGRAM: usize = 65_535;

/// One tunnel message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Msg<'a> {
    Hello {
        session: u64,
        listen_port: u16,
    },
    Welcome,
    Data {
        port: u16,
        slot: u16,
        payload: &'a [u8],
    },
}

impl<'a> Msg<'a> {
    /// The message's bytes, in `out` (cleared first).
    pub fn encode(&self, out: &mut Vec<u8>) {
        out.clear();
        out.extend_from_slice(&MAGIC);
        match *self {
            Msg::Hello {
                session,
                listen_port,
            } => {
                out.push(HELLO);
                out.extend_from_slice(&session.to_le_bytes());
                out.extend_from_slice(&listen_port.to_le_bytes());
            }
            Msg::Welcome => out.push(WELCOME),
            Msg::Data {
                port,
                slot,
                payload,
            } => {
                out.push(DATA);
                out.extend_from_slice(&port.to_le_bytes());
                out.extend_from_slice(&slot.to_le_bytes());
                out.extend_from_slice(payload);
            }
        }
    }

    /// The message in `bytes`; None for anything else.
    pub fn decode(bytes: &'a [u8]) -> Option<Msg<'a>> {
        let rest = bytes.strip_prefix(&MAGIC)?;
        let (&kind, body) = rest.split_first()?;
        let u16_at = |at: usize| Some(u16::from_le_bytes(body.get(at..at + 2)?.try_into().ok()?));
        match kind {
            HELLO if body.len() == 10 => Some(Msg::Hello {
                session: u64::from_le_bytes(body[..8].try_into().ok()?),
                listen_port: u16_at(8)?,
            }),
            WELCOME if body.is_empty() => Some(Msg::Welcome),
            DATA if body.len() >= 4 => Some(Msg::Data {
                port: u16_at(0)?,
                slot: u16_at(2)?,
                payload: &body[4..],
            }),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_round_trip() {
        let mut buf = Vec::new();
        for msg in [
            Msg::Hello {
                session: 0x0102_0304_0506_0708,
                listen_port: 7777,
            },
            Msg::Welcome,
            Msg::Data {
                port: 7701,
                slot: 3,
                payload: b"datagram",
            },
            Msg::Data {
                port: 7701,
                slot: 0,
                payload: b"",
            },
        ] {
            msg.encode(&mut buf);
            assert_eq!(Msg::decode(&buf), Some(msg));
        }
    }

    #[test]
    fn the_wire_layout_is_fixed() {
        let mut buf = Vec::new();
        Msg::Hello {
            session: 1,
            listen_port: 0x1e61,
        }
        .encode(&mut buf);
        assert_eq!(buf, b"RCR1\x01\x01\0\0\0\0\0\0\0\x61\x1e");
        Msg::Data {
            port: 0x1e15,
            slot: 2,
            payload: b"x",
        }
        .encode(&mut buf);
        assert_eq!(buf, b"RCR1\x03\x15\x1e\x02\0x");
    }

    #[test]
    fn anything_else_is_refused() {
        assert_eq!(Msg::decode(b""), None);
        assert_eq!(Msg::decode(b"RCR1"), None);
        assert_eq!(Msg::decode(b"RCR2\x02"), None, "another version");
        assert_eq!(Msg::decode(b"RCR1\x09"), None, "unknown kind");
        assert_eq!(Msg::decode(b"RCR1\x01\x01\x02"), None, "short HELLO");
        assert_eq!(Msg::decode(b"RCR1\x02\x00"), None, "WELCOME with a body");
        assert_eq!(Msg::decode(b"RCR1\x03\x01\x02\x03"), None, "short DATA");
    }
}
