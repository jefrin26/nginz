import { useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { api } from "./api/client";
import { Dashboard } from "./pages/Dashboard";
import { RoutesPage } from "./pages/RoutesPage";
import { ConfigPage } from "./pages/ConfigPage";
import { useHealthViewModel } from "./viewmodels/useHealthViewModel";

type Tab = "dashboard" | "routes" | "config";

const tabs: { id: Tab; label: string }[] = [
  { id: "dashboard", label: "Dashboard" },
  { id: "routes", label: "Routes" },
  { id: "config", label: "Config" },
];

export function App() {
  const [tab, setTab] = useState<Tab>("dashboard");
  const [busy, setBusy] = useState(false);
  const { health } = useHealthViewModel();
  const queryClient = useQueryClient();

  const reconcile = async () => {
    setBusy(true);
    try {
      await api.reconcile();
      await queryClient.invalidateQueries();
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="app">
      <header className="topbar">
        <div className="brand">
          <span className="brand-mark">n</span> nginz
        </div>
        <nav className="tabs">
          {tabs.map((item) => (
            <button
              key={item.id}
              className={item.id === tab ? "tab tab-active" : "tab"}
              onClick={() => setTab(item.id)}
            >
              {item.label}
            </button>
          ))}
        </nav>
        <div className="topbar-right">
          <span className="muted mono">
            {health ? `v${health.version} · ${health.source}` : "connecting…"}
          </span>
          <button className="button" onClick={() => void reconcile()} disabled={busy}>
            {busy ? "Syncing…" : "Reconcile"}
          </button>
        </div>
      </header>

      <main className="main">
        {tab === "dashboard" && <Dashboard />}
        {tab === "routes" && <RoutesPage />}
        {tab === "config" && <ConfigPage />}
      </main>
    </div>
  );
}
