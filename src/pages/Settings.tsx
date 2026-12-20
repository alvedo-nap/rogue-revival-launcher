import { FolderOpen, Loader2, RefreshCw } from "lucide-react";
import type { Launcher } from "../launcher";
import { Button, Card, Facts, Line, PageHeader, Toggle } from "../ui";

export default function Settings({ launcher, version }: { launcher: Launcher; version: string }) {
  const { status, settings, save, chooseGame, openFolder, info, updates, checkUpdates } = launcher;
  return (
    <div className="space-y-4">
      <PageHeader title="Settings" />

      <Card
        title="Game"
        actions={
          <>
            <Button size="sm" onClick={() => openFolder("game")} disabled={!status?.exe}>
              Open install folder
            </Button>
            <Button size="sm" onClick={chooseGame}>
              <FolderOpen size={14} aria-hidden /> Choose folder
            </Button>
          </>
        }
      >
        {!status ? (
          <Line tone="info" icon={<Loader2 size={16} className="animate-spin" aria-hidden />}>
            Looking for Rogue Company...
          </Line>
        ) : status.exe ? (
          <div className="space-y-1">
            <Line tone="good">{status.chosen ? "Found in the folder you chose" : "Found in your Steam library"}</Line>
            <p className="truncate pl-6 text-xs text-ink-2" title={status.exe}>
              {status.exe}
            </p>
          </div>
        ) : (
          <Line tone="warning">{status.chosen ? "Not in the folder you chose" : "Not found in your Steam libraries"}</Line>
        )}
        {status?.chosen && (
          <button
            type="button"
            onClick={() => save({ game_path: null })}
            className="pl-6 text-xs text-accent hover:underline"
          >
            Use the Steam install instead
          </button>
        )}
      </Card>

      <Card title="Server content">
        <Toggle
          label="Download updates on their own"
          hint="The launcher checks the server every 5 minutes, and when you come back to it"
          checked={settings?.auto_download ?? true}
          onChange={(auto_download) => save({ auto_download })}
        />
        <Toggle
          label="Flash the launcher in the taskbar"
          hint="When new content arrives while the launcher is in the background"
          checked={settings?.notify ?? true}
          onChange={(notify) => save({ notify })}
        />
      </Card>

      <Card
        title="About"
        actions={
          <>
            <Button size="sm" onClick={() => openFolder("logs")}>
              Open game logs
            </Button>
            <Button size="sm" onClick={() => checkUpdates(true)} disabled={updates.state === "checking"}>
              <RefreshCw size={14} className={updates.state === "checking" ? "animate-spin" : ""} aria-hidden /> Check
              for updates
            </Button>
          </>
        }
      >
        <Facts
          rows={[
            ["Launcher", version ? `Rogue Revival ${version}` : "Rogue Revival"],
            ["Server", info ? `${info.name}${info.server_version ? `, version ${info.server_version}` : ""}` : "Not connected"],
            ["Game build", info ? info.game_build : "-"],
          ]}
        />
      </Card>
    </div>
  );
}
