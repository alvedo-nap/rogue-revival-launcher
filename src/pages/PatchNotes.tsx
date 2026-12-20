import { ExternalLink, Loader2, RefreshCw } from "lucide-react";
import type { Launcher } from "../launcher";
import { Button, Card, Empty, Line, Notes, PageHeader, formatDate } from "../ui";

export default function PatchNotes({ launcher }: { launcher: Launcher }) {
  const { updates, checkUpdates, openUrl } = launcher;
  const checking = updates.state === "checking";
  return (
    <div className="space-y-4">
      <PageHeader
        title="Patch notes"
        subtitle="What changed in each version of the launcher."
        actions={
          <Button size="sm" onClick={() => checkUpdates(true)} disabled={checking}>
            <RefreshCw size={14} className={checking ? "animate-spin" : ""} aria-hidden /> Check for updates
          </Button>
        }
      />
      {updates.state === "ok" && updates.updates.available && updates.updates.releases[0] && (
        <Card>
          <div className="flex items-center justify-between gap-4">
            <Line tone="info">
              Version {updates.updates.releases[0].version} is out. You have {updates.updates.current}.
            </Line>
            <Button kind="primary" size="sm" onClick={() => openUrl(updates.updates.releases[0].download)}>
              Download
            </Button>
          </div>
        </Card>
      )}
      {updates.state === "checking" || updates.state === "idle" ? (
        <Line tone="info" icon={<Loader2 size={16} className="animate-spin" aria-hidden />}>
          Loading the patch notes...
        </Line>
      ) : updates.state === "error" ? (
        <Card>
          <Empty>No patch notes yet: {updates.message.toLowerCase()}</Empty>
        </Card>
      ) : updates.updates.releases.length === 0 ? (
        <Card>
          <Empty>No patch notes yet</Empty>
        </Card>
      ) : (
        updates.updates.releases.map((release) => (
          <Card
            key={release.version + release.date}
            title={
              <span className="flex items-baseline gap-3">
                <span>{release.title}</span>
                <span className="text-xs font-normal text-ink-2">{formatDate(release.date)}</span>
                {release.version === updates.updates.current && (
                  <span className="rounded-full bg-raised px-2 py-0.5 text-xs font-normal text-accent">Your version</span>
                )}
              </span>
            }
            actions={
              <Button size="sm" kind="ghost" onClick={() => openUrl(release.url)}>
                GitHub <ExternalLink size={13} aria-hidden />
              </Button>
            }
          >
            <Notes text={release.notes || "No notes for this version."} />
          </Card>
        ))
      )}
    </div>
  );
}
