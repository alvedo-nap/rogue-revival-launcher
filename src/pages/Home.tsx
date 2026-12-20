import type { ReactNode } from "react";
import { FolderOpen, Loader2, Play, Plus, Sparkles } from "lucide-react";
import type { Page } from "../App";
import type { Check, Launcher } from "../launcher";
import { Button, ConfirmButton, Line, ProgressBar, formatDate, formatPlaytime, type Tone } from "../ui";

export default function Home({ launcher, go }: { launcher: Launcher; go: (page: Page) => void }) {
  return (
    <div className="flex flex-1 flex-col gap-5">
      <ServerHero launcher={launcher} go={go} />
      <div className="grid shrink-0 grid-cols-3 gap-5">
        <YourServers launcher={launcher} go={go} />
        <LatestNotes launcher={launcher} go={go} />
        <PlayTime launcher={launcher} />
      </div>
      <p className="shrink-0 text-sm text-ink-2">
        Plays your own Steam copy of Rogue Company with launch arguments only: nothing in the game is patched.
      </p>
    </div>
  );
}

/** The selected server's name as it answered, else as it was saved. */
function serverName(launcher: Launcher) {
  const { info, settings } = launcher;
  const saved = settings?.servers.find((s) => s.address === settings.server);
  return info?.name ?? saved?.name ?? settings?.server ?? "";
}

function upFor(startedAt: number) {
  const minutes = Math.max(0, Math.floor((Date.now() / 1000 - startedAt) / 60));
  const days = Math.floor(minutes / 1440);
  if (days > 0) return `${days} d ${Math.floor((minutes % 1440) / 60)} h`;
  if (minutes >= 60) return `${Math.floor(minutes / 60)} h ${minutes % 60} min`;
  return `${minutes} min`;
}

function ServerHero({ launcher, go }: { launcher: Launcher; go: (page: Page) => void }) {
  const { check, info, settings } = launcher;
  const address = settings?.server ?? "";
  const details = [
    address,
    info && `${info.players_online} ${info.players_online === 1 ? "player" : "players"} online`,
    info?.started_at && `Up for ${upFor(info.started_at)}`,
  ].filter(Boolean);
  return (
    // The picture takes the height the cards leave, so the page fills the window at any size.
    <section className="relative min-h-[240px] flex-1 overflow-hidden rounded-xl border border-line bg-surface text-white">
      <img src="/server-bg.jpg" alt="" className="absolute inset-0 h-full w-full object-cover" />
      {/* Keeps the text readable over the picture. */}
      <div className="absolute inset-0 bg-gradient-to-t from-black/85 via-black/25 to-transparent" aria-hidden />
      <div className="absolute left-5 top-5">
        <StatusPill check={check} hasServer={!!address} />
      </div>
      <div className="absolute inset-x-0 bottom-0 p-8 2xl:p-10">
        <h1 className="truncate text-4xl font-bold 2xl:text-5xl">{address ? serverName(launcher) : "No server"}</h1>
        <p className="mt-2 text-[15px] text-white/80">
          {address ? details.join(". ") + "." : "Add a server to play."}
        </p>
        {info?.motd && <p className="mt-1 max-w-2xl whitespace-pre-line text-sm text-white/70">{info.motd}</p>}
        <PlayRow launcher={launcher} go={go} />
      </div>
    </section>
  );
}

function StatusPill({ check, hasServer }: { check: Check; hasServer: boolean }) {
  const pill = (dot: ReactNode, text: string, title?: string) => (
    <span title={title} className="inline-flex items-center gap-2 rounded-full bg-black/55 px-3 py-1.5 text-xs font-semibold">
      {dot}
      {text}
    </span>
  );
  const dot = (color: string) => <span className={`h-2 w-2 rounded-full ${color}`} aria-hidden />;
  if (!hasServer || check.state === "idle") return pill(dot("bg-white/40"), "No server");
  if (check.state === "checking") return pill(<Loader2 size={12} className="animate-spin" aria-hidden />, "Checking...");
  if (check.state === "error") return pill(dot("bg-critical"), "Offline", check.message);
  return pill(dot("bg-good"), "Online");
}

function PlayRow({ launcher, go }: { launcher: Launcher; go: (page: Page) => void }) {
  const { blocker, game, launching, play, stop, checkAll, updates, content, startSteam, chooseGame, status } = launcher;
  const checking = updates.state === "checking" || content.checking;
  const note = ((): { tone: Tone; text: string; fix?: ReactNode } | null => {
    if (game) return { tone: "good", text: "Rogue Company is running" };
    if (launching) return { tone: "info", text: "Starting Rogue Company..." };
    if (!blocker) return null;
    const fix =
      blocker.fix === "steam" ? (
        <Button size="sm" onClick={startSteam}>
          Start Steam
        </Button>
      ) : blocker.fix === "folder" ? (
        <Button size="sm" onClick={chooseGame}>
          <FolderOpen size={14} aria-hidden /> Choose folder
        </Button>
      ) : blocker.fix === "server" ? (
        <Button size="sm" onClick={() => go("servers")}>
          Servers
        </Button>
      ) : undefined;
    return { ...blocker, fix };
  })();

  return (
    <div className="mt-6 space-y-3">
      <div className="flex flex-wrap items-center gap-3">
        <button
          type="button"
          onClick={checkAll}
          disabled={checking}
          className="inline-flex h-12 items-center gap-2 rounded-lg bg-[#2a2733]/90 px-6 text-[15px] font-semibold hover:bg-[#363241] disabled:opacity-60"
        >
          {checking && <Loader2 size={16} className="animate-spin" aria-hidden />}
          Check Update
        </button>
        {game ? (
          <>
            <span className="inline-flex h-12 items-center rounded-lg bg-[#1f9d47]/70 px-12 text-lg font-semibold">
              Playing
            </span>
            <ConfirmButton confirm="Close the game" onConfirm={() => stop(game.pid)}>
              Close game
            </ConfirmButton>
          </>
        ) : (
          <button
            type="button"
            onClick={play}
            disabled={!!blocker || launching}
            className="inline-flex h-12 items-center gap-2.5 rounded-lg bg-[#1f9d47] px-12 text-lg font-semibold hover:bg-[#23b051] disabled:cursor-not-allowed disabled:opacity-50"
          >
            {launching ? <Loader2 size={20} className="animate-spin" aria-hidden /> : <Play size={20} aria-hidden />}
            Play
          </button>
        )}
      </div>
      {content.progress && (
        <div className="max-w-md">
          <p className="mb-1 text-sm text-white/80">Downloading the server's content...</p>
          <ProgressBar received={content.progress.received} total={content.progress.total} />
        </div>
      )}
      {note && (
        <div className="flex items-center gap-3">
          <Line tone={note.tone}>{note.text}</Line>
          {note.fix}
        </div>
      )}
      {status?.relay && !status.relay.connected && (
        <Line tone="warning">The server's relay does not answer: players cannot join the matches you host</Line>
      )}
    </div>
  );
}

function YourServers({ launcher, go }: { launcher: Launcher; go: (page: Page) => void }) {
  const { settings, select, check } = launcher;
  const servers = settings?.servers ?? [];
  return (
    <section className="flex flex-col rounded-xl border border-line bg-surface p-5">
      <CardTitle title="Servers" action="Manage" onAction={() => go("servers")} />
      <ul className="mt-4 space-y-1.5">
        {servers.map((server) => {
          const selected = settings?.server === server.address;
          const dot = !selected
            ? "bg-white/20"
            : check.state === "ok"
              ? "bg-good"
              : check.state === "error"
                ? "bg-critical"
                : "bg-white/40";
          return (
            <li key={server.address}>
              <button
                type="button"
                onClick={() => !selected && select(server.address)}
                aria-pressed={selected}
                className={`flex w-full items-center gap-3 rounded-lg px-3 py-2 text-left ${
                  selected ? "bg-raised ring-1 ring-accent" : "hover:bg-raised"
                }`}
              >
                <span className={`h-2 w-2 shrink-0 rounded-full ${dot}`} aria-hidden />
                <span className="min-w-0 flex-1">
                  <span className={`block truncate text-sm ${selected ? "font-semibold" : "text-ink-2"}`}>
                    {selected && launcher.info ? launcher.info.name : server.name}
                  </span>
                  <span className="block truncate text-xs text-ink-2">{server.address}</span>
                </span>
              </button>
            </li>
          );
        })}
      </ul>
      <button
        type="button"
        onClick={() => go("servers")}
        className="mt-1.5 inline-flex items-center gap-2 self-start rounded-lg px-3 py-2 text-sm text-ink-2 hover:bg-raised hover:text-ink"
      >
        <Plus size={15} aria-hidden /> Add a server
      </button>
    </section>
  );
}

function CardTitle({ title, action, onAction }: { title: string; action?: string; onAction?: () => void }) {
  return (
    <div className="flex items-baseline justify-between gap-3">
      <h2 className="text-lg font-semibold">{title}</h2>
      {action && (
        <button type="button" onClick={onAction} className="text-sm text-accent hover:underline">
          {action}
        </button>
      )}
    </div>
  );
}

function PlayTime({ launcher }: { launcher: Launcher }) {
  const { playtime, status, content } = launcher;
  const total = (playtime ?? []).reduce((sum, p) => sum + p.seconds, 0);
  const pak = (() => {
    if (content.progress) return "Downloading";
    const state = content.state;
    if (!state) return content.error ? "Could not check" : "-";
    if (!state.manifest) return "None needed";
    if (!state.cached?.current) return "Update available";
    if (state.installed === false) return "Restart the game";
    return "Up to date";
  })();
  return (
    <section className="flex flex-col rounded-xl border border-line bg-surface p-5">
      <div className="flex items-baseline justify-between gap-3">
        <h2 className="text-lg font-semibold">Play time</h2>
        <span className="num text-sm text-ink-2">In all: {formatPlaytime(total)}</span>
      </div>
      {playtime && playtime.length > 0 ? (
        <ul className="mb-5 mt-4 space-y-3">
          {playtime.map((p) => (
            <li key={p.server}>
              <div className="flex items-baseline justify-between gap-3">
                <span className="truncate text-sm font-semibold">{p.name || p.server}</span>
                <span className="num shrink-0 text-sm">{formatPlaytime(p.seconds)}</span>
              </div>
              <span className="text-xs text-ink-2">
                {p.playing ? "Playing now" : `Last played ${new Date(p.last_played * 1000).toLocaleDateString()}`}
              </span>
            </li>
          ))}
        </ul>
      ) : (
        <p className="mb-5 mt-4 text-sm text-ink-2">Your time on each server shows here once you played.</p>
      )}
      <dl className="mt-auto grid grid-cols-[max-content_1fr] gap-x-4 gap-y-1.5 border-t border-line pt-4 text-sm">
        <dt className="text-ink-2">Game</dt>
        <dd>{!status ? "-" : status.exe ? (status.chosen ? "Your folder" : "Found in Steam") : "Not found"}</dd>
        <dt className="text-ink-2">Steam</dt>
        <dd>{!status ? "-" : status.steam_running ? "Running" : "Not running"}</dd>
        <dt className="text-ink-2">Server content</dt>
        <dd>{pak}</dd>
      </dl>
    </section>
  );
}

/** The latest release's list items, for the Home card. */
function highlights(notes: string) {
  return notes
    .replace(/\r/g, "")
    .split("\n")
    .map((line) => /^\s*[-*+]\s+(.*)$/.exec(line)?.[1]?.replace(/\*\*|`/g, ""))
    .filter((item): item is string => !!item);
}

function LatestNotes({ launcher, go }: { launcher: Launcher; go: (page: Page) => void }) {
  const { updates } = launcher;
  const latest = updates.state === "ok" ? updates.updates.releases[0] : undefined;
  const items = latest ? highlights(latest.notes).slice(0, 3) : [];
  return (
    <section className="rounded-xl border border-line bg-surface p-5">
      <CardTitle title="Patch notes" action="See all" onAction={() => go("patch-notes")} />
      {updates.state === "checking" || updates.state === "idle" ? (
        <p className="mt-3 text-sm text-ink-2">Loading...</p>
      ) : !latest ? (
        <p className="mt-3 text-sm text-ink-2">No patch notes yet.</p>
      ) : (
        <>
          <p className="mt-1 text-xs text-ink-2">
            {latest.title}, {formatDate(latest.date)}
          </p>
          <ul className="mt-4 space-y-3">
            {(items.length > 0 ? items : ["See what changed in this version."]).map((item, i) => (
              <li key={i} className="flex items-start gap-3">
                <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg border border-line bg-raised text-ink-2">
                  <Sparkles size={16} aria-hidden />
                </span>
                <span className="pt-2 text-sm">{item}</span>
              </li>
            ))}
          </ul>
        </>
      )}
    </section>
  );
}
