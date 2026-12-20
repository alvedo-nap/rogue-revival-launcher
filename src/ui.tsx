// The launcher's building blocks.
import { useEffect, useState, type InputHTMLAttributes, type ReactNode } from "react";
import { AlertTriangle, CheckCircle2, Info, XCircle } from "lucide-react";

export type Tone = "info" | "good" | "warning" | "critical";

export function PageHeader({ title, subtitle, actions }: { title: string; subtitle?: ReactNode; actions?: ReactNode }) {
  return (
    <header className="flex items-start justify-between gap-4">
      <div className="min-w-0">
        <h1 className="text-xl font-semibold">{title}</h1>
        {subtitle && <p className="mt-0.5 text-sm text-ink-2">{subtitle}</p>}
      </div>
      {actions && <div className="flex shrink-0 items-center gap-2">{actions}</div>}
    </header>
  );
}

export function Card({
  title,
  actions,
  children,
  className = "",
}: {
  title?: ReactNode;
  actions?: ReactNode;
  children: ReactNode;
  className?: string;
}) {
  return (
    <section className={`rounded-lg border border-line bg-surface ${className}`}>
      {(title || actions) && (
        <header className="flex min-h-12 items-center justify-between gap-3 border-b border-line px-4 py-2">
          <h2 className="text-sm font-semibold">{title}</h2>
          <div className="flex items-center gap-2">{actions}</div>
        </header>
      )}
      <div className="space-y-3 p-4">{children}</div>
    </section>
  );
}

/** A stat tile: label, value, optional hint; a state value carries its icon. */
export function StatTile({ label, value, icon, hint }: { label: string; value: ReactNode; icon?: ReactNode; hint?: ReactNode }) {
  return (
    <div className="min-w-0 rounded-lg border border-line bg-surface px-4 py-3">
      <div className="text-sm text-ink-2">{label}</div>
      <div className="mt-1 flex items-center gap-2 text-2xl font-semibold">
        {icon}
        <span className="truncate">{value}</span>
      </div>
      {hint && <div className="mt-1 truncate text-xs text-ink-2">{hint}</div>}
    </div>
  );
}

export function Button({
  children,
  onClick,
  kind = "default",
  size = "md",
  disabled,
  type = "button",
  title,
  wide,
}: {
  children: ReactNode;
  onClick?: () => void;
  kind?: "default" | "primary" | "danger" | "ghost";
  size?: "sm" | "md" | "lg";
  disabled?: boolean;
  type?: "button" | "submit";
  title?: string;
  /** Takes the whole width. */
  wide?: boolean;
}) {
  const styles = {
    default: "border border-line bg-surface hover:bg-raised",
    primary: "bg-accent-fill text-white hover:opacity-90",
    danger: "bg-critical text-white hover:opacity-90",
    ghost: "text-ink-2 hover:bg-raised hover:text-ink",
  }[kind];
  const sizes = {
    sm: "h-7 px-2.5 text-xs",
    md: "h-8 px-3 text-sm",
    lg: "h-12 px-5 text-base font-semibold",
  }[size];
  return (
    <button
      type={type}
      onClick={onClick}
      disabled={disabled}
      title={title}
      className={`inline-flex shrink-0 items-center justify-center gap-1.5 rounded-md font-medium transition disabled:cursor-not-allowed disabled:opacity-50 ${sizes} ${styles} ${wide ? "w-full" : ""}`}
    >
      {children}
    </button>
  );
}

/** A button that asks for a second click before it acts. */
export function ConfirmButton({
  children,
  confirm,
  onConfirm,
  disabled,
}: {
  children: ReactNode;
  confirm: ReactNode;
  onConfirm: () => void;
  disabled?: boolean;
}) {
  const [armed, setArmed] = useState(false);
  useEffect(() => {
    if (!armed) return;
    const timer = setTimeout(() => setArmed(false), 3000);
    return () => clearTimeout(timer);
  }, [armed]);
  return armed ? (
    <Button
      kind="danger"
      size="sm"
      disabled={disabled}
      onClick={() => {
        setArmed(false);
        onConfirm();
      }}
    >
      {confirm}
    </Button>
  ) : (
    <Button size="sm" disabled={disabled} onClick={() => setArmed(true)}>
      {children}
    </Button>
  );
}

export function Input(props: InputHTMLAttributes<HTMLInputElement>) {
  return (
    <input
      spellCheck={false}
      autoComplete="off"
      {...props}
      className={`h-8 w-full min-w-0 rounded-md border border-line bg-page px-3 text-sm outline-none placeholder:text-ink-2 focus:border-accent ${props.className ?? ""}`}
    />
  );
}

/** An on/off setting: a switch, its label and what it does. */
export function Toggle({
  label,
  hint,
  checked,
  onChange,
}: {
  label: string;
  hint?: ReactNode;
  checked: boolean;
  onChange: (checked: boolean) => void;
}) {
  return (
    <label className="flex cursor-pointer items-start justify-between gap-4">
      <span className="min-w-0">
        <span className="block text-sm">{label}</span>
        {hint && <span className="block text-xs text-ink-2">{hint}</span>}
      </span>
      <input type="checkbox" className="peer sr-only" checked={checked} onChange={(e) => onChange(e.target.checked)} />
      <span
        aria-hidden
        className={`mt-0.5 flex h-5 w-9 shrink-0 items-center rounded-full p-0.5 transition peer-focus-visible:ring-2 peer-focus-visible:ring-accent ${
          checked ? "bg-accent-fill" : "bg-line"
        }`}
      >
        <span className={`h-4 w-4 rounded-full bg-white shadow transition ${checked ? "translate-x-4" : ""}`} />
      </span>
    </label>
  );
}

export const TONE_ICON: Record<Tone, ReactNode> = {
  info: <Info size={16} className="text-ink-2" aria-hidden />,
  good: <CheckCircle2 size={16} className="text-good" aria-hidden />,
  warning: <AlertTriangle size={16} className="text-warning" aria-hidden />,
  critical: <XCircle size={16} className="text-critical" aria-hidden />,
};

/** A status line: the icon carries the tone, the text stays in text ink. */
export function Line({ tone, icon, children }: { tone: Tone; icon?: ReactNode; children: ReactNode }) {
  return (
    <p className="flex min-w-0 items-start gap-2 text-sm">
      <span className="mt-0.5 shrink-0">{icon ?? TONE_ICON[tone]}</span>
      <span className="min-w-0 break-words">{children}</span>
    </p>
  );
}

/** Label / value pairs. */
export function Facts({ rows }: { rows: [string, ReactNode][] }) {
  return (
    <dl className="grid grid-cols-[max-content_1fr] gap-x-6 gap-y-1.5 text-sm">
      {rows.map(([label, value]) => (
        <div key={label} className="contents">
          <dt className="text-ink-2">{label}</dt>
          <dd className="min-w-0 truncate">{value}</dd>
        </div>
      ))}
    </dl>
  );
}

export function ProgressBar({ received, total }: { received: number; total: number }) {
  const share = total > 0 ? Math.min(1, received / total) : 0;
  return (
    <div className="space-y-1">
      <div
        className="h-2 overflow-hidden rounded-full bg-raised"
        role="progressbar"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={Math.round(share * 100)}
      >
        <div className="h-full rounded-full bg-accent transition-[width]" style={{ width: `${share * 100}%` }} />
      </div>
      <p className="num text-xs text-ink-2">
        {formatBytes(received)} of {formatBytes(total)} ({Math.round(share * 100)}%)
      </p>
    </div>
  );
}

export function Empty({ children }: { children: ReactNode }) {
  return <p className="py-4 text-center text-sm text-ink-2">{children}</p>;
}

/** A table with hairline rows; `num` columns align right with even digits. */
export function Table({ head, children }: { head: { label: string; num?: boolean }[]; children: ReactNode }) {
  return (
    <div className="-mx-4 overflow-x-auto">
      <table className="w-full text-sm">
        <thead>
          <tr className="border-b border-line text-left text-ink-2">
            {head.map((h, i) => (
              <th key={h.label || i} className={`whitespace-nowrap px-4 py-2 font-medium ${h.num ? "text-right" : ""}`}>
                {h.label}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>{children}</tbody>
      </table>
    </div>
  );
}

export function Cell({ children, num, className = "" }: { children?: ReactNode; num?: boolean; className?: string }) {
  return <td className={`whitespace-nowrap px-4 py-2 ${num ? "num text-right" : ""} ${className}`}>{children}</td>;
}

export function formatBytes(bytes: number) {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
  return `${(bytes / 1024 / 1024 / 1024).toFixed(2)} GB`;
}

/** How long ago `secs` (seconds since 1970) was, in words. */
export function ago(secs: number, now = Date.now()) {
  const minutes = Math.floor((now / 1000 - secs) / 60);
  if (minutes < 1) return "just now";
  if (minutes < 60) return `${minutes} min ago`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours} h ${minutes % 60} min ago`;
  return new Date(secs * 1000).toLocaleString();
}

/** How long a game started at `secs` has been running. */
export function uptime(secs: number, now = Date.now()) {
  const minutes = Math.max(0, Math.floor((now / 1000 - secs) / 60));
  if (minutes < 60) return `${minutes} min`;
  return `${Math.floor(minutes / 60)} h ${String(minutes % 60).padStart(2, "0")}`;
}

/** Time played: "12 h 05 min", "35 min", "0 min". */
export function formatPlaytime(seconds: number) {
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `${minutes} min`;
  return `${Math.floor(minutes / 60)} h ${String(minutes % 60).padStart(2, "0")} min`;
}

/** "Dec 20, 2026" from an ISO 8601 date. */
export function formatDate(iso: string) {
  const date = new Date(iso);
  return Number.isNaN(date.getTime())
    ? ""
    : date.toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" });
}

/** **bold**, `code` and [links](url) (shown as their text) in a line of notes. */
function inline(text: string): ReactNode[] {
  return text.split(/(\*\*[^*]+\*\*|`[^`]+`|\[[^\]]+\]\([^)]+\))/g).map((part, i) => {
    if (part.startsWith("**") && part.endsWith("**")) return <strong key={i}>{part.slice(2, -2)}</strong>;
    if (part.startsWith("`") && part.endsWith("`"))
      return (
        <code key={i} className="rounded bg-raised px-1 py-0.5 text-[0.85em]">
          {part.slice(1, -1)}
        </code>
      );
    const link = /^\[([^\]]+)\]\(([^)]+)\)$/.exec(part);
    if (link) return <span key={i} className="text-accent">{link[1]}</span>;
    return part;
  });
}

/** Release notes (a small part of Markdown: headings, lists, paragraphs);
 * `lines`: only the first lines. */
export function Notes({ text, lines }: { text: string; lines?: number }) {
  const rows = text.replace(/\r/g, "").split("\n").slice(0, lines);
  const blocks: ReactNode[] = [];
  let list: ReactNode[] = [];
  const flush = () => {
    if (list.length === 0) return;
    blocks.push(
      <ul key={`ul${blocks.length}`} className="list-disc space-y-1 pl-5">
        {list}
      </ul>,
    );
    list = [];
  };
  rows.forEach((row, i) => {
    const line = row.trim();
    const item = /^[-*+]\s+(.*)$/.exec(line);
    if (item) {
      list.push(<li key={i}>{inline(item[1])}</li>);
      return;
    }
    flush();
    const heading = /^#{1,6}\s+(.*)$/.exec(line);
    if (heading)
      blocks.push(
        <h4 key={i} className="pt-1 font-semibold text-ink">
          {inline(heading[1])}
        </h4>,
      );
    else if (line) blocks.push(<p key={i}>{inline(line)}</p>);
  });
  flush();
  // Long lines stay readable on a wide window.
  return <div className="max-w-3xl space-y-2 text-sm leading-relaxed text-ink-2">{blocks}</div>;
}
