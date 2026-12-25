import type { RouteDto } from "../bindings/RouteDto";
import type { TemplateSummaryDto } from "../bindings/TemplateSummaryDto";

type Props = {
  routes: RouteDto[];
  templates: TemplateSummaryDto[];
  assigningId: string | null;
  onAssign: (routeId: string, templateId: string | null) => void;
};

export function RoutesTable({ routes, templates, assigningId, onAssign }: Props) {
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
            <th>Configuration</th>
            <th>Container</th>
          </tr>
        </thead>
        <tbody>
          {routes.map((route) => {
            const busy = assigningId === route.id;
            const selected = templates.some((item) => item.id === route.template_id)
              ? route.template_id
              : "";
            return (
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
                <td>
                  <label className="sr-only" htmlFor={`route-template-${route.id}`}>
                    Configuration for {route.host}{route.path}
                  </label>
                  <select
                    id={`route-template-${route.id}`}
                    className="form-select route-template-select"
                    value={selected}
                    onChange={(event) => onAssign(route.id, event.target.value || null)}
                    disabled={busy || templates.length === 0}
                    title={busy ? "Assigning template…" : "Select the configuration template for this route"}
                  >
                    {!selected && <option value="">Select template…</option>}
                    {templates.map((template) => (
                      <option key={template.id} value={template.id}>
                        {template.name}
                      </option>
                    ))}
                  </select>
                </td>
                <td><span className="service-cell"><span className="service-dot" />{route.container}</span></td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}
