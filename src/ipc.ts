// The launcher's Rust commands (src-tauri/src/lib.rs).
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

/** A server the player saved. */
export type SavedServer = {
  /** As the player typed it. */
  address: string;
  /** Its name, as it last answered. */
  name: string;
};

export type Settings = {
  /** The game executable chosen by hand; null: the Steam install's. */
  game_path: string | null;
  /** The address of the server Home plays on. */
  server: string;
  /** The player's servers. */
  servers: SavedServer[];
  /** The server's content pak downloads as soon as it changes. */
  auto_download: boolean;
  /** A content update flashes the launcher in the taskbar. */
  notify: boolean;
};

/** A game the launcher started. */
export type Instance = {
  pid: number;
  /** The base URL of the server it plays on. */
  server: string;
  /** Seconds since 1970. */
  started_at: number;
};

/** A running game; `instance` null: the launcher did not start it. */
export type RunningGame = { pid: number; instance: Instance | null };

export type Status = {
  exe: string | null;
  chosen: boolean;
  steam_installed: boolean;
  steam_running: boolean;
  games: RunningGame[];
  /** The tunnel to the server's relay; null: not started. */
  relay: RelayStatus | null;
};

export type RelayStatus = {
  /** The relay answers. */
  connected: boolean;
  /** The game hosts a match. */
  hosting: boolean;
  /** The players in the hosted match through the relay. */
  players: number;
};

export type ServerInfo = {
  name: string;
  motd: string;
  game_build: string;
  players_online: number;
  server_version: string;
  /** The UDP port of the server's relay; null: no relay. */
  relay_port: number | null;
  /** When the server started, in seconds since 1970 (newer servers only). */
  started_at?: number;
};

export type ServerCheck = { base: string; info: ServerInfo };

export type Manifest = { name: string; size: number; sha256: string };

export type ContentState = {
  /** The server's pak; null: it hands out none. */
  manifest: Manifest | null;
  /** The launcher's copy of it. */
  cached: { current: boolean; downloaded_at: number | null } | null;
  /** The copy in the game's folder (there while the game runs): null when
   * there is none, else whether it is the server's. */
  installed: boolean | null;
};

export type Progress = { received: number; total: number };

/** A launcher release on GitHub. */
export type Release = {
  version: string;
  title: string;
  /** ISO 8601. */
  date: string;
  /** Markdown. */
  notes: string;
  url: string;
  /** Its exe, else its page. */
  download: string;
};

export type Updates = {
  current: string;
  /** Latest first. */
  releases: Release[];
  /** The latest release is newer than this launcher. */
  available: boolean;
};

/** The time played on a server, the running game included. */
export type PlayedOn = {
  /** Its base URL. */
  server: string;
  name: string;
  seconds: number;
  /** Seconds since 1970. */
  last_played: number;
  /** The game plays there now. */
  playing: boolean;
};

export type Folder = "logs" | "game" | "content";

export const loadSettings = () => invoke<Settings>("load_settings");
export const saveSettings = (settings: Settings) => invoke<void>("save_settings", { settings });
export const status = (gamePath: string | null) => invoke<Status>("status", { gamePath });
export const gameIn = (path: string) => invoke<string>("game_in", { path });
export const checkServer = (address: string) => invoke<ServerCheck>("check_server", { address });
export const startSteam = () => invoke<void>("start_steam");
export const play = (gamePath: string | null, address: string) => invoke<number>("play", { gamePath, address });
export const stopGame = (pid: number) => invoke<void>("stop_game", { pid });
export const contentState = (gamePath: string | null, address: string) =>
  invoke<ContentState>("content_state", { gamePath, address });
export const downloadContent = (gamePath: string | null, address: string) =>
  invoke<ContentState>("download_content", { gamePath, address });
export const openFolder = (which: Folder, gamePath: string | null) => invoke<void>("open_folder", { which, gamePath });
export const playtime = () => invoke<PlayedOn[]>("playtime");
export const checkUpdates = () => invoke<Updates>("check_updates");
export const openUrl = (url: string) => invoke<void>("open_url", { url });

/** Calls `handler` with each step of a content download; resolves to the unsubscribe. */
export const onContentProgress = (handler: (progress: Progress) => void) =>
  listen<Progress>("content-progress", (event) => handler(event.payload));

/** The message of a failed command. */
export const message = (error: unknown) => {
  const text = String(error);
  return text.charAt(0).toUpperCase() + text.slice(1);
};
