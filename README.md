# Rogue Revival launcher

Plays Rogue Company on community servers. It starts your own Steam install
with launch arguments only: no patched files, no hosts file, no certificate,
no administrator rights. To play on the official servers, start the game from
Steam as usual.

- **Home**: the server you play on, Play, your playtime there, the state of
  your game and the latest patch notes.
- **Servers**: save servers and pick the one Home plays on
  (`rcps.duckdns.org` by default).
- **Patch notes**: the notes of each launcher release, from this repository's
  GitHub releases. The launcher also tells you when a newer version is out.

While the game runs, the launcher keeps a tunnel to the server's relay, so
the matches you host need no open port.

The server's content pak (its new items) is checked against the server
owner's signature, then goes in `%LOCALAPPDATA%\RogueCompany\Saved_RogueRevival`,
a folder only the games this launcher starts read: the official game never
loads it. Your settings and key bindings stay the same in both. Versions before
0.2.0 put it in the game's own folder: the launcher removes what they left
there as soon as it opens (once the game is closed).

A server can have an anti-cheat, a program of its own whose source is not
public. The launcher downloads it from the server at Play, refuses it without
the server owner's signature, and lets it start the game. It has no driver,
installs nothing, asks for no administrator rights and closes with the game.
The game then runs without the mods of your install, which stay where they are
for the official servers: they are left out of a temporary folder next to the
game, made of links to its files (it takes no disk space).

## Build

Needs Node 20+, Rust and the [Tauri prerequisites](https://tauri.app/start/prerequisites/).

```sh
npm ci
npm run tauri dev                    # run it
npm run tauri build -- --no-bundle   # src-tauri/target/release/rogue-revival.exe
cd src-tauri && cargo test           # tests
```

`src-tauri/relay` (the relay tunnel) and `src-tauri/signing` (the signature
of what the server hands out) are shared with the server.

## Release

Bump the version in `package.json`, `src-tauri/Cargo.toml` and
`src-tauri/tauri.conf.json`, build, then publish a GitHub release tagged
`vX.Y.Z` with the exe attached and the patch notes as its description: the
launcher reads both.
