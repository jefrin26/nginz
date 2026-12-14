import { IssuesList } from "../components/IssuesList";
import { RoutesTable } from "../components/RoutesTable";
import { timeAgo } from "../lib/format";
import { useRoutesViewModel } from "../viewmodels/useRoutesViewModel";

export function RoutesPage() {
  const routes = useRoutesViewModel();

  return (
    <div className="stack">
      <section className="page-heading">
        <div>
          <span className="eyebrow">Traffic management</span>
          <h1>Routes</h1>
          <p>Every active route discovered from your container labels.</p>
        </div>
        <div className="heading-badge"><span className="status-pulse" /> Read-only discovery</div>
      </section>
      <section className="panel">
        <div className="panel-head">
          <div>
            <span className="eyebrow">Published configuration</span>
            <h2>Active routes</h2>
          </div>
          <span className="muted">
            {routes.routes.length} active · reconciled {timeAgo(routes.lastReconcileMs)}
          </span>
        </div>
        <RoutesTable routes={routes.routes} />
      </section>

      <section className="panel">
        <div className="panel-head">
          <div>
            <span className="eyebrow">Needs attention</span>
            <h2>Rejected containers</h2>
          </div>
          <span className={`count-badge ${routes.issues.length ? "count-warn" : ""}`}>{routes.issues.length}</span>
        </div>
        <IssuesList issues={routes.issues} />
      </section>
    </div>
  );
}
