import type { RouteDto } from "../bindings/RouteDto";

export function RoutesTable({ routes }: { routes: RouteDto[] }) {
  if (routes.length === 0) {
    return (
      <div className="empty-state">
        <span className="empty-icon">◇</span>
        <strong>No routes yet</strong>
        <span className="muted">Add <code>nginz.*</code> labels to a container and reconcile.</span>
      </div>
    );
  }

  return (
    <div className="table-wrap">
      <table className="data-table">
        <thead>
          <tr>
            <th>Host</th>
            <th>Path</th>
            <th>Upstream</th>
            <th>Security</th>
            <th>Container</th>
          </tr>
        </thead>
        <tbody>
          {routes.map((route) => (
            <tr key={route.id}>
              <td className="mono strong">
                {route.host}{route.port !== 80 ? `:${route.port}` : ""}
              </td>
              <td className="mono muted">{route.path}</td>
              <td className="mono">{route.upstream}</td>
              <td>
                {route.tls ? (
                  <span className="badge badge-ok"><span className="badge-dot" />{route.cert ?? "TLS"}</span>
                ) : (
                  <span className="badge badge-neutral">HTTP</span>
                )}
              </td>
              <td><span className="service-cell"><span className="service-dot" />{route.container}</span></td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
