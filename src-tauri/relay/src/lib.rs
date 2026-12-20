//! Player-hosted matches without port forwarding.
//!
//! A player who hosts a match runs it as a listen server on their own
//! machine (UDP 7777). The other players cannot reach that port behind the
//! host's router, so they connect to the [`Relay`] on the server instead,
//! each match on its own UDP port. The host's launcher keeps an outbound
//! tunnel to the relay (the [`Agent`]), and the relay passes each player's
//! datagrams through it to the listen server, and the answers back. Nothing
//! reaches the host from outside, so every router and carrier-grade NAT lets
//! it through. The game itself is unchanged: it sees a game server at the
//! relay's address.
//!
//! Standard library only (threads and blocking sockets), so the launcher
//! links the same code as the server.

pub mod agent;
pub mod proto;
pub mod relay;

pub use agent::Agent;
pub use relay::Relay;
