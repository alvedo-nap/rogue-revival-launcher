// The launcher's state: settings, servers, the game, content and updates,
// shared by the pages.
import { useCallback, useEffect, useRef, useState } from "react";
import { getCurrentWindow, UserAttentionType } from "@tauri-apps/api/window";
import { open } from "@tauri-apps/plugin-dialog";
import * as ipc from "./ipc";
import type { Tone } from "./ui";

export type Check =
  | { state: "idle" }
  | { state: "checking"; address: string }
  | { state: "ok"; address: string; result: ipc.ServerCheck }
  | { state: "error"; address: string; message: string };

export type Toast = { id: number; tone: Tone; text: string; action?: { label: string; run: () => void } };

export type Content = {
  /** The last answer about the selected server's pak. */
  state: ipc.ContentState | null;
  checking: boolean;
  error: string | null;
  /** A download in progress. */
  progress: ipc.Progress | null;
};

export type UpdateCheck =
  | { state: "idle" }
  | { state: "checking" }
  | { state: "ok"; updates: ipc.Updates }
  | { state: "error"; message: string };

/** What keeps Play from working, first thing first. */
export type Blocker = { tone: Tone; text: string; fix?: "folder" | "steam" | "server" };

export const DEFAULT_SERVER: ipc.SavedServer = { address: "rcps.duckdns.org", name: "Rogue Revival" };

const EMPTY: ipc.Settings = {
  game_path: null,
  server: DEFAULT_SERVER.address,
  servers: [DEFAULT_SERVER],
  auto_download: true,
  notify: true,
};
const NO_CONTENT: Content = { state: null, checking: false, error: null, progress: null };
/** The server's content is checked this often, and when the window comes back after a while. */
const CONTENT_EVERY = 5 * 60_000;
const FOCUS_RECHECK = 30_000;
/** The server's player count refreshes this often. */
const SERVER_EVERY = 60_000;

export function useLauncher() {
  const settingsRef = useRef<ipc.Settings>(EMPTY);
  const [settings, setSettings] = useState<ipc.Settings | null>(null);
  const [check, setCheck] = useState<Check>({ state: "idle" });
  const [status, setStatus] = useState<ipc.Status | null>(null);
  const [launching, setLaunching] = useState(false);
  const [content, setContent] = useState<Content>(NO_CONTENT);
  const [playtime, setPlaytime] = useState<ipc.PlayedOn[] | null>(null);
  const [updates, setUpdates] = useState<UpdateCheck>({ state: "idle" });
  const [toasts, setToasts] = useState<Toast[]>([]);

  const server = check.state === "ok" ? check.address : null;
  const serverRef = useRef(server);
  serverRef.current = server;
  const gamePath = settings?.game_path ?? null;
  const gamePathRef = useRef(gamePath);
  gamePathRef.current = gamePath;
  const contentRef = useRef(content);
  contentRef.current = content;
  const downloadingRef = useRef(false);
  const recheckRef = useRef<() => void>(() => {});
  /** The content update last announced (auto-download off). */
  const announcedRef = useRef<string | null>(null);
  const toastId = useRef(0);

  const save = useCallback((patch: Partial<ipc.Settings>) => {
    const next = { ...settingsRef.current, ...patch };
    settingsRef.current = next;
    setSettings(next);
    ipc.saveSettings(next).catch(() => {});
  }, []);

  const dismiss = useCallback((id: number) => setToasts((all) => all.filter((t) => t.id !== id)), []);
  const toast = useCallback(
    (tone: Tone, text: string, action?: Toast["action"]) => {
      const id = ++toastId.current;
      // The same message twice in a row stacks once.
      setToasts((all) => [...all.filter((t) => t.text !== text).slice(-3), { id, tone, text, action }]);
      setTimeout(() => dismiss(id), action ? 15_000 : 6_000);
    },
    [dismiss],
  );

  const openUrl = useCallback(
    (url: string) => ipc.openUrl(url).catch((e) => toast("critical", ipc.message(e))),
    [toast],
  );

  /** The taskbar flashes until the window is back, if the player wants it. */
  const flash = useCallback(() => {
    if (!settingsRef.current.notify || document.hasFocus()) return;
    getCurrentWindow()
      .requestUserAttention(UserAttentionType.Informational)
      .catch(() => {});
  }, []);

  /** Keeps a saved server's name in step with what it answers. */
  const rename = useCallback(
    (address: string, name: string) => {
      const servers = settingsRef.current.servers;
      if (servers.some((s) => s.address === address && s.name !== name)) {
        save({ servers: servers.map((s) => (s.address === address ? { ...s, name } : s)) });
      }
    },
    [save],
  );

  /** Checks the server at `address` and makes it the one Home plays on. */
  const select = useCallback(
    async (address: string, quiet = false) => {
      const target = address.trim();
      if (!target) return;
      if (!quiet) setCheck({ state: "checking", address: target });
      if (settingsRef.current.server !== target) save({ server: target });
      // Only the latest attempt may settle the check.
      const settle = (next: Check) =>
        setCheck((current) =>
          (current.state === "checking" || quiet) && "address" in current && current.address === target
            ? next
            : current,
        );
      try {
        const result = await ipc.checkServer(target);
        settle({ state: "ok", address: target, result });
        rename(target, result.info.name);
      } catch (e) {
        settle({ state: "error", address: target, message: ipc.message(e) });
      }
    },
    [rename, save],
  );

  /** Adds a server after it answered; the error to show, if any. */
  const addServer = useCallback(
    async (address: string): Promise<string | null> => {
      const target = address.trim();
      if (!target) return "Enter the server's address";
      if (settingsRef.current.servers.some((s) => s.address === target)) return "This server is already in your list";
      try {
        const result = await ipc.checkServer(target);
        save({ servers: [...settingsRef.current.servers, { address: target, name: result.info.name }] });
        toast("good", `${result.info.name} was added`);
        return null;
      } catch (e) {
        return ipc.message(e);
      }
    },
    [save, toast],
  );

  const removeServer = useCallback(
    (address: string) => {
      const servers = settingsRef.current.servers.filter((s) => s.address !== address);
      save({ servers });
      if (settingsRef.current.server === address) {
        const next = servers[0]?.address ?? "";
        save({ server: next });
        if (next) select(next);
        else setCheck({ state: "idle" });
      }
    },
    [save, select],
  );

  // The saved settings, then the selected server.
  useEffect(() => {
    ipc
      .loadSettings()
      .catch(() => EMPTY)
      .then((loaded) => {
        const merged = { ...EMPTY, ...loaded };
        settingsRef.current = merged;
        setSettings(merged);
        if (merged.server) select(merged.server);
      });
  }, [select]);

  // The selected server's player count, every minute.
  const selected = settings?.server ?? "";
  useEffect(() => {
    if (!selected) return;
    const timer = setInterval(() => select(selected, true), SERVER_EVERY);
    return () => clearInterval(timer);
  }, [selected, select]);

  // Steam, the game and the running games, every 2 seconds.
  const loaded = settings !== null;
  const pollStatus = useCallback(() => {
    ipc
      .status(gamePathRef.current)
      .then(setStatus)
      .catch(() => {});
  }, []);
  useEffect(() => {
    if (!loaded) return;
    pollStatus();
    const timer = setInterval(pollStatus, 2000);
    return () => clearInterval(timer);
  }, [loaded, gamePath, pollStatus]);

  // The time played per server: at start, when the game starts or stops,
  // and every minute while it runs.
  const running = (status?.games.length ?? 0) > 0;
  useEffect(() => {
    const read = () =>
      ipc
        .playtime()
        .then(setPlaytime)
        .catch(() => setPlaytime(null));
    read();
    if (!running) return;
    const timer = setInterval(read, 60_000);
    return () => clearInterval(timer);
  }, [running]);

  /** Downloads the server's pak; `toastErrors`: a failure toasts. */
  const download = useCallback(
    async (toastErrors: boolean) => {
      const target = serverRef.current;
      if (!target || downloadingRef.current) return;
      downloadingRef.current = true;
      const before = contentRef.current.state;
      const update = before?.cached?.downloaded_at != null;
      setContent((c) => ({ ...c, error: null, progress: { received: 0, total: before?.manifest?.size ?? 0 } }));
      try {
        const state = await ipc.downloadContent(target);
        if (serverRef.current !== target) return;
        // Play may have fetched it meanwhile: news only if this changed something.
        const changed = !before?.cached?.current && !!state.cached?.current;
        setContent((c) => ({ ...c, state, progress: null }));
        if (!changed) return;
        if (update) {
          const restart = state.installed === false ? ": restart the game to use it" : "";
          toast("good", `The server's content was updated${restart}`);
          flash();
        } else {
          toast("good", "The server's content was downloaded");
        }
      } catch (e) {
        if (serverRef.current !== target) return;
        setContent((c) => ({ ...c, progress: null, error: ipc.message(e) }));
        if (toastErrors) toast("critical", ipc.message(e));
      } finally {
        downloadingRef.current = false;
        // Another server was picked meanwhile: its own content waited.
        if (serverRef.current !== target) {
          setContent((c) => ({ ...c, progress: null }));
          recheckRef.current();
        }
      }
    },
    [flash, toast],
  );

  /** Checks the server's content; true when it is up to date (or downloading). */
  const refreshContent = useCallback(async (): Promise<boolean> => {
    const target = serverRef.current;
    if (!target) return false;
    setContent((c) => ({ ...c, checking: true }));
    try {
      const state = await ipc.contentState(target);
      if (serverRef.current !== target) return false;
      setContent((c) => ({ ...c, state, checking: false, error: null }));
      if (!state.manifest || state.cached?.current) return true;
      if (settingsRef.current.auto_download) {
        download(true);
        return true;
      }
      if (announcedRef.current !== state.manifest.sha256) {
        announcedRef.current = state.manifest.sha256;
        toast("info", "New content is available on the server", { label: "Download", run: () => download(true) });
        flash();
      }
      return false;
    } catch (e) {
      if (serverRef.current === target) setContent((c) => ({ ...c, checking: false, error: ipc.message(e) }));
      return false;
    }
  }, [download, flash, toast]);

  recheckRef.current = refreshContent;

  // The server's content: at selection, every 5 minutes, and when the
  // player comes back to the launcher.
  useEffect(() => {
    setContent(NO_CONTENT);
    announcedRef.current = null;
    if (!server) return;
    let last = Date.now();
    const recheck = () => {
      last = Date.now();
      refreshContent();
    };
    recheck();
    const timer = setInterval(recheck, CONTENT_EVERY);
    const onFocus = () => Date.now() - last > FOCUS_RECHECK && recheck();
    window.addEventListener("focus", onFocus);
    return () => {
      clearInterval(timer);
      window.removeEventListener("focus", onFocus);
    };
  }, [server, refreshContent]);

  // Downloads report their progress (Play's too).
  useEffect(() => {
    const off = ipc.onContentProgress((progress) =>
      setContent((c) => ({ ...c, progress: progress.received >= progress.total ? null : progress })),
    );
    return () => {
      off.then((unlisten) => unlisten());
    };
  }, []);

  /** The launcher's releases; `manual`: the player asked, so the answer toasts. */
  const checkUpdates = useCallback(
    async (manual: boolean) => {
      setUpdates({ state: "checking" });
      try {
        const result = await ipc.checkUpdates();
        setUpdates({ state: "ok", updates: result });
        const latest = result.releases[0];
        if (result.available && latest) {
          toast("info", `Rogue Revival ${latest.version} is available`, {
            label: "Download",
            run: () => openUrl(latest.download),
          });
        } else if (manual) {
          toast("good", "The launcher is up to date");
        }
      } catch (e) {
        setUpdates({ state: "error", message: ipc.message(e) });
        if (manual) toast("info", `No launcher update found: ${ipc.message(e).toLowerCase()}`);
      }
    },
    [openUrl, toast],
  );
  useEffect(() => {
    checkUpdates(false);
  }, [checkUpdates]);

  /** Home's Check for updates: the launcher, then the server's content. */
  const checkAll = useCallback(async () => {
    await checkUpdates(true);
    if (serverRef.current && (await refreshContent())) toast("good", "The server's content is up to date");
  }, [checkUpdates, refreshContent, toast]);

  const play = useCallback(async () => {
    const target = serverRef.current;
    if (!target) return;
    setLaunching(true);
    try {
      await ipc.play(gamePathRef.current, target);
      toast("good", "Starting Rogue Company...");
      pollStatus();
      refreshContent();
    } catch (e) {
      setContent((c) => ({ ...c, progress: null }));
      toast("critical", ipc.message(e));
    } finally {
      setLaunching(false);
    }
  }, [pollStatus, refreshContent, toast]);

  const stop = useCallback(
    async (pid: number) => {
      try {
        await ipc.stopGame(pid);
        pollStatus();
      } catch (e) {
        toast("critical", ipc.message(e));
      }
    },
    [pollStatus, toast],
  );

  const startSteam = useCallback(async () => {
    try {
      await ipc.startSteam();
    } catch (e) {
      toast("critical", ipc.message(e));
    }
  }, [toast]);

  const chooseGame = useCallback(async () => {
    const picked = await open({ directory: true, title: "Choose the Rogue Company folder" });
    if (typeof picked !== "string") return;
    try {
      save({ game_path: await ipc.gameIn(picked) });
    } catch (e) {
      toast("critical", ipc.message(e));
    }
  }, [save, toast]);

  const openFolder = useCallback(
    (which: ipc.Folder) => ipc.openFolder(which, gamePathRef.current).catch((e) => toast("critical", ipc.message(e))),
    [toast],
  );

  const blocker = ((): Blocker | null => {
    if (!status) return { tone: "info", text: "Looking for Rogue Company..." };
    if (!status.exe) return { tone: "warning", text: "Choose the Rogue Company folder to play", fix: "folder" };
    if (!server) return { tone: "info", text: "Pick a server to play on", fix: "server" };
    if (!status.steam_installed) return { tone: "warning", text: "Steam is needed: install it and sign in" };
    if (!status.steam_running) return { tone: "warning", text: "Steam is not running", fix: "steam" };
    return null;
  })();

  return {
    settings,
    save,
    check,
    select,
    addServer,
    removeServer,
    server,
    info: check.state === "ok" ? check.result.info : null,
    status,
    /** The running game, if any. */
    game: status?.games[0] ?? null,
    launching,
    play,
    stop,
    blocker,
    startSteam,
    chooseGame,
    openFolder,
    openUrl,
    content,
    download,
    playtime,
    updates,
    checkUpdates,
    checkAll,
    toasts,
    dismiss,
  };
}

export type Launcher = ReturnType<typeof useLauncher>;
