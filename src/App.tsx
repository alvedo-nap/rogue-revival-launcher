import { useEffect, useState, type ReactNode } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  Download,
  House,
  Menu,
  Minus,
  Power,
  ScrollText,
  Server,
  Settings as SettingsIcon,
  Square,
  X,
  type LucideIcon,
} from "lucide-react";
import { useLauncher, type Launcher } from "./launcher";
import { DISCORD_URL, GITHUB_URL } from "./links";
import { TONE_ICON } from "./ui";
import Home from "./pages/Home";
import Servers from "./pages/Servers";
import PatchNotes from "./pages/PatchNotes";
import Settings from "./pages/Settings";

export type Page = "home" | "servers" | "patch-notes" | "settings";

export default function App() {
  const launcher = useLauncher();
  const [page, setPage] = useState<Page>("home");
  const [version, setVersion] = useState("");
  const [collapsed, setCollapsed] = useState(() => localStorage.getItem("sidebar") === "collapsed");
  useEffect(() => {
    getVersion()
      .then(setVersion)
      .catch(() => {});
  }, []);
  useEffect(() => localStorage.setItem("sidebar", collapsed ? "collapsed" : "open"), [collapsed]);

  const view = (() => {
    switch (page) {
      case "home":
        return <Home launcher={launcher} go={setPage} />;
      case "servers":
        return <Servers launcher={launcher} go={setPage} />;
      case "patch-notes":
        return <PatchNotes launcher={launcher} />;
      case "settings":
        return <Settings launcher={launcher} version={version} />;
    }
  })();

  const item = (target: Page, label: string, icon: LucideIcon) => (
    <NavItem icon={icon} label={label} active={page === target} collapsed={collapsed} onClick={() => setPage(target)} />
  );

  return (
    <div className="flex h-screen flex-col overflow-hidden">
      <TitleBar launcher={launcher} />
      <div className="flex min-h-0 flex-1">
        <nav className={`flex shrink-0 flex-col border-r border-line bg-surface ${collapsed ? "w-[72px]" : "w-64"}`}>
          <div className={`flex items-center gap-3 py-5 ${collapsed ? "justify-center px-2" : "px-5"}`}>
            {!collapsed && (
              <>
                <img src="/logo.png" alt="" className="h-7 w-auto" />
                <div className="min-w-0 flex-1">
                  <div className="truncate text-base font-semibold leading-tight">Rogue Revival</div>
                  {version && <div className="text-xs text-ink-2">v{version}</div>}
                </div>
              </>
            )}
            <button
              type="button"
              onClick={() => setCollapsed((c) => !c)}
              aria-label={collapsed ? "Expand the sidebar" : "Collapse the sidebar"}
              className="rounded-md p-1.5 text-ink-2 hover:bg-raised hover:text-ink"
            >
              <Menu size={20} aria-hidden />
            </button>
          </div>

          <ul className="px-3">{item("home", "Home", House)}</ul>
          <Section label="Play" collapsed={collapsed}>
            {item("servers", "Servers", Server)}
          </Section>
          <div className="flex-1" />
          <Section label="More" collapsed={collapsed}>
            {item("patch-notes", "Patch notes", ScrollText)}
            {item("settings", "Settings", SettingsIcon)}
          </Section>

          <div
            className={`mt-3 flex items-center gap-2 border-t border-line p-3 ${collapsed ? "flex-col" : ""}`}
          >
            <IconButton label="GitHub" onClick={() => launcher.openUrl(GITHUB_URL)}>
              <GitHubIcon size={18} />
            </IconButton>
            <IconButton label="Discord" onClick={() => launcher.openUrl(DISCORD_URL)}>
              <DiscordIcon size={18} />
            </IconButton>
            <span className={collapsed ? "" : "ml-auto"}>
              <IconButton label="Quit" onClick={() => getCurrentWindow().close()}>
                <Power size={18} aria-hidden />
              </IconButton>
            </span>
          </div>
        </nav>

        <main className="min-w-0 flex-1 overflow-y-auto">
          {/* Every page fills the window from the same edge; Home's picture takes the height left. */}
          <div className="flex min-h-full flex-col p-6 2xl:p-8">{view}</div>
        </main>
      </div>

      <Toasts launcher={launcher} />
    </div>
  );
}

/** The window's own title bar: update notice, name, window buttons. */
function TitleBar({ launcher }: { launcher: Launcher }) {
  const appWindow = getCurrentWindow();
  const update =
    launcher.updates.state === "ok" && launcher.updates.updates.available ? launcher.updates.updates.releases[0] : null;
  return (
    <header data-tauri-drag-region className="relative flex h-[34px] shrink-0 select-none items-center border-b border-line bg-page">
      <div className="relative z-10 flex h-full items-center pl-4">
        {update && (
          <button
            type="button"
            onClick={() => launcher.openUrl(update.download)}
            className="inline-flex items-center gap-1.5 text-[13px] font-medium text-warning hover:brightness-110"
          >
            <Download size={14} aria-hidden /> Update available
          </button>
        )}
      </div>
      <div className="pointer-events-none absolute inset-0 flex items-center justify-center gap-2 text-[13px]">
        <img src="/logo.png" alt="" className="h-3.5 w-auto" />
        <span className="font-semibold">Rogue Revival</span>
      </div>
      <div className="relative z-10 ml-auto flex h-full">
        <WindowButton label="Minimize" onClick={() => appWindow.minimize()}>
          <Minus size={16} aria-hidden />
        </WindowButton>
        <WindowButton label="Maximize" onClick={() => appWindow.toggleMaximize()}>
          <Square size={13} aria-hidden />
        </WindowButton>
        <WindowButton label="Close" danger onClick={() => appWindow.close()}>
          <X size={17} aria-hidden />
        </WindowButton>
      </div>
    </header>
  );
}

function WindowButton({
  label,
  onClick,
  danger,
  children,
}: {
  label: string;
  onClick: () => void;
  danger?: boolean;
  children: ReactNode;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-label={label}
      title={label}
      className={`flex h-full w-12 items-center justify-center text-ink-2 hover:text-white ${
        danger ? "hover:bg-[#e81123]" : "hover:bg-raised"
      }`}
    >
      {children}
    </button>
  );
}

function Section({ label, collapsed, children }: { label: string; collapsed: boolean; children: ReactNode }) {
  return (
    <div className="mt-5 px-3">
      {collapsed ? (
        <div className="mx-2 mb-2 border-t border-line" />
      ) : (
        <div className="mb-1.5 flex items-center gap-3 px-1 text-[13px] text-ink-2">
          <span>{label}</span>
          <span className="h-px flex-1 bg-line" />
        </div>
      )}
      <ul className="space-y-0.5">{children}</ul>
    </div>
  );
}

type IconProps = { size?: number; className?: string };

function NavItem({
  icon: Icon,
  label,
  active,
  collapsed,
  onClick,
}: {
  icon: LucideIcon;
  label: string;
  active: boolean;
  collapsed: boolean;
  onClick: () => void;
}) {
  return (
    <li>
      <button
        type="button"
        onClick={onClick}
        title={collapsed ? label : undefined}
        aria-label={collapsed ? label : undefined}
        aria-current={active ? "page" : undefined}
        className={`relative flex w-full items-center gap-3.5 rounded-lg py-2.5 text-left text-[15px] ${
          collapsed ? "justify-center px-0" : "px-3.5"
        } ${active ? "bg-raised font-semibold text-ink" : "text-ink-2 hover:bg-raised hover:text-ink"}`}
      >
        {active && <span className="absolute inset-y-2 -left-3 w-1 rounded-r-full bg-accent" aria-hidden />}
        <Icon size={19} aria-hidden />
        {!collapsed && <span className="flex-1">{label}</span>}
      </button>
    </li>
  );
}

function IconButton({ label, onClick, children }: { label: string; onClick: () => void; children: ReactNode }) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-label={label}
      title={label}
      className="flex h-9 w-9 items-center justify-center rounded-lg text-ink-2 hover:bg-raised hover:text-ink"
    >
      {children}
    </button>
  );
}

function DiscordIcon({ size = 16, className }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="currentColor" className={className} aria-hidden>
      <path d="M20.317 4.37a19.79 19.79 0 0 0-4.885-1.515.074.074 0 0 0-.079.037c-.21.375-.444.865-.608 1.25a18.27 18.27 0 0 0-5.487 0 12.64 12.64 0 0 0-.617-1.25.077.077 0 0 0-.079-.037A19.74 19.74 0 0 0 3.677 4.37a.07.07 0 0 0-.032.028C.533 9.046-.32 13.58.099 18.058a.082.082 0 0 0 .031.056 19.9 19.9 0 0 0 5.993 3.03.078.078 0 0 0 .084-.028c.462-.63.874-1.295 1.226-1.994a.076.076 0 0 0-.041-.106 13.1 13.1 0 0 1-1.872-.892.077.077 0 0 1-.008-.128c.126-.094.252-.192.372-.291a.074.074 0 0 1 .078-.01c3.928 1.793 8.18 1.793 12.062 0a.074.074 0 0 1 .078.009c.12.099.246.198.373.292a.077.077 0 0 1-.006.127 12.3 12.3 0 0 1-1.873.892.077.077 0 0 0-.041.107c.36.698.772 1.362 1.225 1.993a.076.076 0 0 0 .084.029 19.84 19.84 0 0 0 6.002-3.03.077.077 0 0 0 .032-.054c.5-5.177-.838-9.674-3.549-13.66a.061.061 0 0 0-.031-.03zM8.02 15.33c-1.182 0-2.157-1.085-2.157-2.419 0-1.333.956-2.419 2.157-2.419 1.21 0 2.176 1.096 2.157 2.42 0 1.333-.956 2.418-2.157 2.418zm7.975 0c-1.183 0-2.157-1.085-2.157-2.419 0-1.333.955-2.419 2.157-2.419 1.21 0 2.176 1.096 2.157 2.42 0 1.333-.946 2.418-2.157 2.418z" />
    </svg>
  );
}

function GitHubIcon({ size = 16, className }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 16 16" fill="currentColor" className={className} aria-hidden>
      <path d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82.64-.18 1.32-.27 2-.27.68 0 1.36.09 2 .27 1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.01 8.01 0 0 0 16 8c0-4.42-3.58-8-8-8z" />
    </svg>
  );
}

function Toasts({ launcher }: { launcher: Launcher }) {
  if (launcher.toasts.length === 0) return null;
  return (
    <div className="pointer-events-none fixed bottom-4 right-4 z-50 flex w-96 flex-col gap-2" aria-live="polite">
      {launcher.toasts.map((toast) => (
        <div
          key={toast.id}
          role="status"
          className="pointer-events-auto flex items-start gap-3 rounded-lg border border-line bg-raised px-4 py-3 text-sm shadow-lg"
        >
          <span className="mt-0.5 shrink-0">{TONE_ICON[toast.tone]}</span>
          <span className="min-w-0 flex-1 break-words">{toast.text}</span>
          {toast.action && (
            <button
              type="button"
              onClick={() => {
                toast.action?.run();
                launcher.dismiss(toast.id);
              }}
              className="shrink-0 font-medium text-accent hover:underline"
            >
              {toast.action.label}
            </button>
          )}
          <button
            type="button"
            onClick={() => launcher.dismiss(toast.id)}
            aria-label="Dismiss"
            className="shrink-0 text-ink-2 hover:text-ink"
          >
            <X size={14} />
          </button>
        </div>
      ))}
    </div>
  );
}
