import { useCallback, useEffect, useRef, useState, type FormEvent } from "react";
import { Check as CheckIcon, Loader2, Plus } from "lucide-react";
import type { Page } from "../App";
import * as ipc from "../ipc";
import type { Launcher } from "../launcher";
import { Button, Card, ConfirmButton, Empty, Input, Line, PageHeader } from "../ui";

type Probe = { state: "checking" } | { state: "ok"; info: ipc.ServerInfo } | { state: "error"; message: string };

export default function Servers({ launcher, go }: { launcher: Launcher; go: (page: Page) => void }) {
  const { settings, select, addServer, removeServer } = launcher;
  const servers = settings?.servers ?? [];
  const [probes, setProbes] = useState<Record<string, Probe>>({});

  const probe = useCallback((address: string) => {
    setProbes((all) => ({ ...all, [address]: { state: "checking" } }));
    ipc
      .checkServer(address)
      .then((result) => setProbes((all) => ({ ...all, [address]: { state: "ok", info: result.info } })))
      .catch((e) => setProbes((all) => ({ ...all, [address]: { state: "error", message: ipc.message(e) } })));
  }, []);

  // Each server once when the page opens, and the ones added since.
  const probed = useRef(new Set<string>());
  const addresses = servers.map((s) => s.address).join("\n");
  useEffect(() => {
    for (const address of addresses.split("\n").filter(Boolean)) {
      if (probed.current.has(address)) continue;
      probed.current.add(address);
      probe(address);
    }
  }, [addresses, probe]);

  return (
    <div className="space-y-4">
      <PageHeader title="Servers" subtitle="Home plays on the server you pick here." />
      <AddServer add={addServer} />
      <Card title="Your servers">
        {servers.length === 0 ? (
          <Empty>No server yet: add one above</Empty>
        ) : (
          <ul className="-mx-4 -my-4 divide-y divide-line">
            {servers.map((server) => {
              const selected = settings?.server === server.address;
              const state = probes[server.address];
              return (
                <li key={server.address} className="flex items-center gap-4 px-4 py-3">
                  <span
                    className={`flex h-5 w-5 shrink-0 items-center justify-center rounded-full border ${
                      selected ? "border-accent bg-accent-fill text-white" : "border-line"
                    }`}
                    aria-hidden
                  >
                    {selected && <CheckIcon size={12} />}
                  </span>
                  <div className="min-w-0 flex-1">
                    <div className="truncate font-medium">
                      {state?.state === "ok" ? state.info.name : server.name}
                      {selected && <span className="ml-2 text-xs font-normal text-accent">Selected</span>}
                    </div>
                    <div className="truncate font-mono text-xs text-ink-2">{server.address}</div>
                  </div>
                  <ProbeState probe={state} />
                  {/* A fixed width keeps the status column aligned, "Play here" or not. */}
                  <div className="flex min-w-[176px] shrink-0 justify-end gap-2">
                    {!selected && (
                      <Button
                        size="sm"
                        onClick={() => {
                          select(server.address);
                          go("home");
                        }}
                      >
                        Play here
                      </Button>
                    )}
                    <ConfirmButton confirm="Remove it" onConfirm={() => removeServer(server.address)}>
                      Remove
                    </ConfirmButton>
                  </div>
                </li>
              );
            })}
          </ul>
        )}
      </Card>
    </div>
  );
}

function ProbeState({ probe }: { probe?: Probe }) {
  if (!probe || probe.state === "checking")
    return (
      <div className="flex w-36 items-center gap-2 text-sm text-ink-2">
        <Loader2 size={14} className="animate-spin" aria-hidden /> Checking...
      </div>
    );
  if (probe.state === "error")
    return (
      <div className="w-36 truncate" title={probe.message}>
        <Line tone="critical">Offline</Line>
      </div>
    );
  const players = probe.info.players_online;
  return (
    <div className="w-36">
      <Line tone="good">
        <span className="num">{players}</span> {players === 1 ? "player" : "players"}
      </Line>
    </div>
  );
}

function AddServer({ add }: { add: (address: string) => Promise<string | null> }) {
  const [address, setAddress] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const submit = async (e: FormEvent) => {
    e.preventDefault();
    setBusy(true);
    setError(null);
    const problem = await add(address);
    setBusy(false);
    if (problem) setError(problem);
    else setAddress("");
  };
  return (
    <Card title="Add a server">
      <form onSubmit={submit} className="flex gap-2">
        <Input
          id="server-address"
          aria-label="Server address"
          value={address}
          onChange={(e) => setAddress(e.target.value)}
          placeholder="play.example.org"
        />
        <Button type="submit" kind="primary" disabled={busy || !address.trim()}>
          {busy ? <Loader2 size={14} className="animate-spin" aria-hidden /> : <Plus size={14} aria-hidden />}
          Add
        </Button>
      </form>
      {error ? (
        <Line tone="critical">{error}</Line>
      ) : (
        <p className="text-xs text-ink-2">The address the server's host gave you: a domain or an IP, with its port if not 8090.</p>
      )}
    </Card>
  );
}
