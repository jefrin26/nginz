import type { RouteDto } from "../bindings/RouteDto";

export function RoutesTable({ routes }: { routes: RouteDto[] }) {
  if (routes.length === 0) {
    return (
      <p className="muted">
        No routes yet. Add <code>nginz.*</code> labels to a container and reconcile.
      </p>
    );
  }

  return (
    <table>
      <thead>
        <tr>
          <th>Host</th>
          <th>Path</th>
          <th>Upstream</th>
          <th>TLS</th>
          <th>Container</th>
        </tr>
      </thead>
      <tbody>
        {routes.map((route) => (
          <tr key={route.id}>
            <td className="mono">{route.host}</td>
            <td className="mono">{route.path}</td>
            <td className="mono">{route.upstream}</td>
            <td>
              {route.tls ? (
                <span className="badge badge-ok">{route.cert ?? "tls"}</span>
              ) : (
                <span className="muted">—</span>
              )}
            </td>
            <td>{route.container}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
