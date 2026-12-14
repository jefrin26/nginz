import { useMemo, useState } from "react";
import { Icon } from "../components/Icon";
import { IssuesList } from "../components/IssuesList";
import { PageHeader } from "../components/PageHeader";
import { RoutesTable } from "../components/RoutesTable";
import { timeAgo } from "../lib/format";
import { useRoutesViewModel } from "../viewmodels/useRoutesViewModel";

export function RoutesPage() {
  const routes = useRoutesViewModel();
  const [query, setQuery] = useState("");

  const filtered = useMemo(() => {
    const needle = query.trim().toLowerCase();
    if (!needle) return routes.routes;
    return routes.routes.filter((route) =>
      [route.host, route.path, route.upstream, route.container]
        .some((value) => value.toLowerCase().includes(needle)),
    );
  }, [query, routes.routes]);

  const tlsCount = routes.routes.filter((route) => route.tls).length;

  return (
    <div className="stack">
      <PageHeader
        eyebrow="Traffic management"
        title="Routes"
        description="Every active route discovered from container labels — read-only by design."
        aside={
          <div className="header-meta">
            <span>Reconciled {timeAgo(routes.lastReconcileMs)}</span>
            <span className="header-meta-divider" />
            <span>Discovery only</span>
          </div>
        }
      />

      <div className="stat-chips">
        <span className="stat-chip"><Icon name="routes" size={16} /><strong>{routes.routes.length}</strong> active routes</span>
        <span className="stat-chip"><Icon name="shield" size={16} /><strong>{tlsCount}</strong> TLS enabled</span>
        <span className={`stat-chip ${routes.issues.length ? "chip-warn" : ""}`}>
          <Icon name="alert" size={16} /><strong>{routes.issues.length}</strong> rejected containers
        </span>
      </div>

      <section className="panel">
        <div className="panel-head">
          <div>
            <span className="eyebrow">Published configuration</span>
            <h2>Active routes</h2>
            <p>Hosts currently served by the nginx data plane.</p>
          </div>
          <label className="search-field">
            <Icon name="search" size={16} />
            <input
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              placeholder="Filter routes…"
              aria-label="Filter routes"
            />
          </label>
        </div>
        <RoutesTable routes={filtered} />
        {query && filtered.length === 0 && <p className="filter-note muted">No routes match “{query}”.</p>}
      </section>

      <section className="panel">
        <div className="panel-head">
          <div>
            <span className="eyebrow">Needs attention</span>
            <h2>Rejected containers</h2>
            <p>Containers that could not be turned into a route.</p>
          </div>
          <span className={`count-badge ${routes.issues.length ? "count-warn" : ""}`}>{routes.issues.length}</span>
        </div>
        <IssuesList issues={routes.issues} />
      </section>
    </div>
  );
}
