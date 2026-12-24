import { useEffect, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { api } from "./api/client";
import { Icon, type IconName } from "./components/Icon";
import { LiveBadge } from "./components/LiveBadge";
import { useTheme } from "./hooks/useTheme";
import { formatNumber } from "./lib/format";
import { AuthScreen } from "./pages/AuthScreen";
import { ConfigPage } from "./pages/ConfigPage";
import { Dashboard } from "./pages/Dashboard";
import { LivePage } from "./pages/LivePage";
import { RoutesPage } from "./pages/RoutesPage";
import { TemplatesPage } from "./pages/TemplatesPage";
import { requestsPerSecond } from "./viewmodels/selectors";
import { TelemetryProvider, useTelemetry } from "./viewmodels/TelemetryContext";
import { useHealthViewModel } from "./viewmodels/useHealthViewModel";
import { useSessionViewModel } from "./viewmodels/useSessionViewModel";

type Page = "overview" | "live" | "routes" | "config" | "templates";

const navigation: { id: Page; label: string; icon: IconName }[] = [
  { id: "overview", label: "Overview", icon: "overview" },
  { id: "live", label: "Live monitor", icon: "activity" },
  { id: "routes", label: "Routes", icon: "routes" },
  { id: "config", label: "Configuration", icon: "settings" },
  { id: "templates", label: "Templates", icon: "layers" },
];

function pageFromHash(): Page {
  const hash = window.location.hash.replace("#", "");
  return navigation.some((item) => item.id === hash) ? (hash as Page) : "overview";
}

function messageFrom(error: unknown): string {
  return error instanceof Error ? error.message : "Could not reach nginz.";
}

export function App() {
  const { session, isLoading, error, setup, login, logout } = useSessionViewModel();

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
      <Console onLogout={logout} />
    </TelemetryProvider>
  );
}

function Console({ onLogout }: { onLogout: () => Promise<void> }) {
  const [page, setPage] = useState<Page>(pageFromHash);
  const [busy, setBusy] = useState(false);
  const [loggingOut, setLoggingOut] = useState(false);
  const { theme, toggle } = useTheme();
  const { health } = useHealthViewModel();
  const { live, series } = useTelemetry();
  const queryClient = useQueryClient();
  const rate = requestsPerSecond(series);
  const current = navigation.find((item) => item.id === page)!;

  useEffect(() => {
    const sync = () => setPage(pageFromHash());
    window.addEventListener("hashchange", sync);
    return () => window.removeEventListener("hashchange", sync);
  }, []);

  const navigate = (next: Page) => {
    window.location.hash = next;
    setPage(next);
  };

  const reconcile = async () => {
    setBusy(true);
    try {
      await api.reconcile();
      await queryClient.invalidateQueries();
    } finally {
      setBusy(false);
    }
  };

  const signOut = async () => {
    setLoggingOut(true);
    try {
      await onLogout();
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
            <strong>{rate.toFixed(1)} <small>req/s</small></strong>
            <div className="sidebar-live-bar"><span style={{ width: `${Math.min(100, rate * 5)}%` }} /></div>
          </div>
          <div className="system-card">
            <span className={`system-dot ${health ? "ok" : "warn"}`} />
            <div>
              <strong>{health ? "System operational" : "Connecting…"}</strong>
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
            <LiveBadge live={live} detail={`${formatNumber(Math.round(rate))} req/s`} />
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
          {page === "overview" && <Dashboard />}
          {page === "live" && <LivePage />}
          {page === "routes" && <RoutesPage />}
          {page === "config" && <ConfigPage />}
          {page === "templates" && <TemplatesPage />}
        </main>
      </div>
    </div>
  );
}
