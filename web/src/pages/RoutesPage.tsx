import { useMemo, useState } from "react";
import { ApplyBanner } from "../components/ApplyBanner";
import { ErrorNotice } from "../components/ErrorNotice";
import { Icon } from "../components/Icon";
import { IssuesList } from "../components/IssuesList";
import { PageHeader } from "../components/PageHeader";
import { RoutesTable } from "../components/RoutesTable";
import { useNow } from "../hooks/useNow";
import { timeAgo } from "../lib/format";
import { useRoutesViewModel } from "../viewmodels/useRoutesViewModel";
import { useStatusViewModel } from "../viewmodels/useStatusViewModel";
import { useTemplatesViewModel } from "../viewmodels/useTemplatesViewModel";
import { useTelemetry } from "../viewmodels/TelemetryContext";

export function RoutesPage() {
  const routes = useRoutesViewModel();
  const templates = useTemplatesViewModel();
  const status = useStatusViewModel();
  const telemetry = useTelemetry();
  const now = useNow();
  const [query, setQuery] = useState("");
  const [assigningId, setAssigningId] = useState<string | null>(null);
  const [assignError, setAssignError] = useState<unknown>(null);

  const templateOptions = templates.templates?.templates ?? [];

  const filtered = useMemo(() => {
    const needle = query.trim().toLowerCase();
    if (!needle) return routes.routes;
    return routes.routes.filter((route) =>
      [route.host, route.path, route.upstream, route.container]
        .some((value) => value.toLowerCase().includes(needle)),
    );
  }, [query, routes.routes]);

  const tlsCount = routes.routes.filter((route) => route.tls).length;

  const assign = async (routeId: string, templateId: string | null) => {
    setAssignError(null);
    setAssigningId(routeId);
    try {
      await routes.assignTemplate(routeId, templateId);
    } catch (error) {
      setAssignError(error);
    } finally {
      setAssigningId(null);
    }
  };

  return (
    <div className="stack">
      <PageHeader
        eyebrow="Traffic management"
        title="Routes"
        description="Every active route discovered from container labels. Assign a per-route configuration template from the list."
        aside={
          <div className="header-meta">
            <span>Reconciled {timeAgo(routes.lastReconcileMs, now)}</span>
            <span className="header-meta-divider" />
            <span>Discovered from labels</span>
          </div>
        }
      />

      <ApplyBanner
        status={status.status}
        stale={routes.stale}
        sourceError={routes.sourceError}
        telemetryState={telemetry.state}
        renderHash={routes.renderHash}
      />

      <ErrorNotice error={routes.error} title="Routes unavailable" onRetry={() => void routes.refetch()} />
      <ErrorNotice error={templates.error} title="Templates unavailable" onRetry={() => void templates.refetch()} />
      <ErrorNotice error={assignError} title="Could not assign template" onDismiss={() => setAssignError(null)} />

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
            <p>Each route picks its own template. Unassigned routes use the default template.</p>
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
        <RoutesTable
          routes={filtered}
          templates={templateOptions}
          assigningId={assigningId}
          onAssign={(routeId, templateId) => void assign(routeId, templateId)}
        />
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
