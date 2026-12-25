import { useEffect, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { api, messageFrom, setAuthHandlers } from "./api/client";
import { ConfirmDialog } from "./components/ConfirmDialog";
import { ErrorNotice } from "./components/ErrorNotice";
import { Icon, type IconName } from "./components/Icon";
import { LiveBadge } from "./components/LiveBadge";
import { DirtyGuardProvider, useDirtyGuardContext } from "./hooks/useDirtyGuard";
import { useNow } from "./hooks/useNow";
import { useTheme } from "./hooks/useTheme";
import { formatNumber, timeAgo } from "./lib/format";
import { AuthScreen } from "./pages/AuthScreen";
import { Dashboard } from "./pages/Dashboard";
import { LivePage } from "./pages/LivePage";
import { RoutesPage } from "./pages/RoutesPage";
import { SettingsPage } from "./pages/SettingsPage";
import { TemplatesPage } from "./pages/TemplatesPage";
import { requestsPerSecond } from "./viewmodels/selectors";
import { TelemetryProvider, useTelemetry } from "./viewmodels/TelemetryContext";
import { useHealthViewModel } from "./viewmodels/useHealthViewModel";
import { useSessionViewModel } from "./viewmodels/useSessionViewModel";

type Page = "overview" | "live" | "routes" | "templates" | "settings";

const navigation: { id: Page; label: string; icon: IconName }[] = [
  { id: "overview", label: "Overview", icon: "overview" },
  { id: "live", label: "Live monitor", icon: "activity" },
  { id: "routes", label: "Routes", icon: "routes" },
  { id: "templates", label: "Templates", icon: "layers" },
  { id: "settings", label: "Settings", icon: "settings" },
];

function pageFromHash(): Page {
  const hash = window.location.hash.replace("#", "");
  return navigation.some((item) => item.id === hash) ? (hash as Page) : "overview";
}

export function App() {
  const queryClient = useQueryClient();
  const { session, isLoading, error, setup, login, logout } = useSessionViewModel();

  useEffect(() => {
    const refreshSession = () => {
      void queryClient.refetchQueries({ queryKey: ["session"] });
    };
    setAuthHandlers({ onUnauthorized: refreshSession, onNeedsSetup: refreshSession });
    return () => setAuthHandlers(null);
  }, [queryClient]);

  if (isLoading) {
    return (
      <div className="boot-screen">
        <span className="brand-mark">n</span>
        <span>Loading nginz…</span>
      </div>
    );
  }

  if (session?.needs_setup) {
    return <AuthScreen mode="setup" error={error ? messageFrom(error) : null} onSubmit={setup} />;
  }

  if (!session?.authenticated) {
    return <AuthScreen mode="login" error={error ? messageFrom(error) : null} onSubmit={login} />;
  }

  return (
    <TelemetryProvider>
      <DirtyGuardProvider>
        <Console onLogout={logout} />
      </DirtyGuardProvider>
    </TelemetryProvider>
  );
}

function Console({ onLogout }: { onLogout: () => Promise<void> }) {
  const [page, setPage] = useState<Page>(pageFromHash);
  const [pendingPage, setPendingPage] = useState<Page | null>(null);
  const [busy, setBusy] = useState(false);
  const [loggingOut, setLoggingOut] = useState(false);
  const [actionError, setActionError] = useState<unknown>(null);
  const { theme, toggle } = useTheme();
  const { health, error: healthError } = useHealthViewModel();
  const telemetry = useTelemetry();
  const { guard } = useDirtyGuardContext();
  const queryClient = useQueryClient();
  const now = useNow();
  const rate = requestsPerSecond(telemetry.series);
  const hasSamples = telemetry.series.length > 0;
  const current = navigation.find((item) => item.id === page)!;

  useEffect(() => {
    const sync = () => {
      const next = pageFromHash();
      if (next !== page && guard?.active) {
        window.location.hash = page;
        setPendingPage(next);
        return;
      }
      setPage(next);
      window.scrollTo(0, 0);
    };
    window.addEventListener("hashchange", sync);
    return () => window.removeEventListener("hashchange", sync);
  }, [page, guard?.active]);

  const commitNavigation = (next: Page) => {
    guard?.discard?.();
    setPendingPage(null);
    setActionError(null);
    window.location.hash = next;
    setPage(next);
    window.scrollTo(0, 0);
  };

  const navigate = (next: Page) => {
    if (next === page) return;
    if (guard?.active) {
      setPendingPage(next);
      return;
    }
    commitNavigation(next);
  };

  const reconcile = async () => {
    setBusy(true);
    setActionError(null);
    try {
      await api.reconcile();
      await queryClient.invalidateQueries();
    } catch (error) {
      setActionError(error);
    } finally {
      setBusy(false);
    }
  };

  const signOut = async () => {
    setLoggingOut(true);
    setActionError(null);
    try {
      await onLogout();
    } catch (error) {
      setActionError(error);
    } finally {
      setLoggingOut(false);
    }
  };

  return (
    <div className="app-shell">
      <aside className="sidebar">
        <div className="brand-block">
          <span className="brand-mark">n</span>
          <span className="brand-text">
            <strong>nginz</strong>
            <small>edge control plane</small>
          </span>
        </div>

        <nav className="sidebar-nav" aria-label="Main navigation">
          <span className="nav-caption">Workspace</span>
          {navigation.map((item) => (
            <button
              key={item.id}
              className={`nav-item ${item.id === page ? "nav-active" : ""}`}
              onClick={() => navigate(item.id)}
              aria-current={item.id === page ? "page" : undefined}
            >
              <Icon name={item.icon} size={18} />
              <span>{item.label}</span>
              {item.id === page && <span className="nav-active-mark" />}
            </button>
          ))}
        </nav>

        <div className="sidebar-foot">
          <div className="sidebar-live">
            <span className="sidebar-live-label">Live throughput</span>
            <strong>{hasSamples ? rate.toFixed(1) : "—"} <small>req/s</small></strong>
            <span className="sidebar-live-note">
              {hasSamples
                ? `from nginx stub_status · ${timeAgo(telemetry.lastEventAt ?? telemetry.latest?.ts_ms, now)}`
                : "waiting for first sample"}
            </span>
          </div>
          <div className="system-card">
            <span className={`system-dot ${health && !healthError ? "ok" : "warn"}`} />
            <div>
              <strong>{healthError ? "Health check failed" : health ? "System operational" : "Connecting…"}</strong>
              <span className="mono">{health ? `v${health.version} · ${health.source}` : "waiting for health"}</span>
            </div>
          </div>
        </div>
      </aside>

      <div className="workspace">
        <header className="topbar">
          <div className="breadcrumbs">
            <span>nginz</span>
            <Icon name="chevron" size={13} className="breadcrumb-icon" />
            <strong>{current.label}</strong>
          </div>
          <div className="topbar-actions">
            <LiveBadge
              state={telemetry.state}
              detail={hasSamples ? `${formatNumber(Math.round(rate))} req/s` : "no data"}
            />
            <span className="topbar-divider" />
            <button
              className="icon-button"
              onClick={toggle}
              aria-label={`Switch to ${theme === "dark" ? "light" : "dark"} mode`}
              title={`Switch to ${theme === "dark" ? "light" : "dark"} mode`}
            >
              <Icon name={theme === "dark" ? "sun" : "moon"} size={18} />
            </button>
            <button
              className="icon-button"
              onClick={() => void signOut()}
              aria-label="Log out"
              title="Log out"
              disabled={loggingOut}
            >
              <Icon name="logout" size={18} />
            </button>
            <button className="button" onClick={() => void reconcile()} disabled={busy}>
              <Icon name="refresh" size={15} className={busy ? "spin" : undefined} />
              {busy ? "Syncing…" : "Sync now"}
            </button>
          </div>
        </header>

        <main className="main-content">
          {(actionError || healthError) && (
            <div className="global-errors">
              <ErrorNotice
                error={actionError}
                title="Action failed"
                onDismiss={() => setActionError(null)}
              />
              <ErrorNotice
                error={healthError}
                title="Health check failed"
                fallback="Could not reach the health endpoint."
                onRetry={() => void queryClient.refetchQueries({ queryKey: ["health"] })}
              />
            </div>
          )}
          {page === "overview" && <Dashboard />}
          {page === "live" && <LivePage />}
          {page === "routes" && <RoutesPage />}
          {page === "templates" && <TemplatesPage />}
          {page === "settings" && <SettingsPage />}
        </main>
      </div>

      <ConfirmDialog
        open={pendingPage !== null}
        title="Discard unsaved changes?"
        message="You have unsaved edits in the template editor. Leaving this page will discard them."
        confirmLabel="Discard and leave"
        destructive
        onCancel={() => setPendingPage(null)}
        onConfirm={() => {
          if (pendingPage) commitNavigation(pendingPage);
        }}
      />
    </div>
  );
}
