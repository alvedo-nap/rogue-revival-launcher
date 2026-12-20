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
the matches you host need no open port. The server's content pak (its new
items) is the one file it adds to the game, and only while the game runs.

## Build

Needs Node 20+, Rust and the [Tauri prerequisites](https://tauri.app/start/prerequisites/).

```sh
npm ci
npm run tauri dev                    # run it
npm run tauri build -- --no-bundle   # src-tauri/target/release/rogue-revival.exe
cd src-tauri && cargo test           # tests
```

`src-tauri/relay` is the relay tunnel shared with the server.

## Release

Bump the version in `package.json`, `src-tauri/Cargo.toml` and
`src-tauri/tauri.conf.json`, build, then publish a GitHub release tagged
`vX.Y.Z` with the exe attached and the patch notes as its description: the
launcher reads both.
