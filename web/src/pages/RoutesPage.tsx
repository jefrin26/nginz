import { IssuesList } from "../components/IssuesList";
import { RoutesTable } from "../components/RoutesTable";
import { timeAgo } from "../lib/format";
import { useRoutesViewModel } from "../viewmodels/useRoutesViewModel";

export function RoutesPage() {
  const routes = useRoutesViewModel();

  return (
    <div className="stack">
      <section className="panel">
        <div className="panel-head">
          <h2>Routes</h2>
          <span className="muted">
            {routes.routes.length} active · reconciled {timeAgo(routes.lastReconcileMs)}
          </span>
        </div>
        <RoutesTable routes={routes.routes} />
      </section>

      <section className="panel">
        <div className="panel-head">
          <h2>Rejected containers</h2>
          <span className="muted">{routes.issues.length}</span>
        </div>
        <IssuesList issues={routes.issues} />
      </section>
    </div>
  );
}
