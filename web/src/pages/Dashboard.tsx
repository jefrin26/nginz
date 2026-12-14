import { ApplyBanner } from "../components/ApplyBanner";
import { Sparkline } from "../components/Sparkline";
import { StatCard } from "../components/StatCard";
import { formatBytes, formatNumber, timeAgo } from "../lib/format";
import { useDashboardViewModel } from "../viewmodels/useDashboardViewModel";

export function Dashboard() {
  const { stats, status, routes, rate, rateSeries } = useDashboardViewModel();
  const latest = stats.latest;
  const containers = latest?.containers ?? [];

  return (
    <div className="stack">
      <ApplyBanner
        status={status.status}
        stale={routes.stale}
        sourceError={routes.sourceError}
        live={stats.live}
      />

      <div className="cards">
        <StatCard
          label="Active connections"
          value={formatNumber(latest?.nginx?.active ?? 0)}
          hint="nginx stub_status"
        />
        <StatCard
          label="Requests"
          value={formatNumber(latest?.nginx?.requests ?? 0)}
          hint="since nginx start"
        />
        <StatCard label="Requests / s" value={rate.toFixed(1)} hint="latest interval" />
        <StatCard
          label="Containers"
          value={formatNumber(containers.length)}
          hint="sampled by podman"
        />
      </div>

      <section className="panel">
        <div className="panel-head">
          <h2>Request rate</h2>
          <span className="muted">
            {rateSeries.length} samples · {timeAgo(latest?.ts_ms)}
          </span>
        </div>
        <Sparkline values={rateSeries} />
      </section>

      <section className="panel">
        <div className="panel-head">
          <h2>Containers</h2>
        </div>
        {containers.length === 0 ? (
          <p className="muted">No container stats yet.</p>
        ) : (
          <table>
            <thead>
              <tr>
                <th>Name</th>
                <th>CPU</th>
                <th>Memory</th>
                <th>RX</th>
                <th>TX</th>
              </tr>
            </thead>
            <tbody>
              {containers.map((container) => (
                <tr key={container.id || container.name}>
                  <td>{container.name}</td>
                  <td>
                    {container.cpu_percent === null
                      ? "—"
                      : `${container.cpu_percent.toFixed(1)}%`}
                  </td>
                  <td>
                    {formatBytes(container.mem_used)}
                    {container.mem_limit ? ` / ${formatBytes(container.mem_limit)}` : ""}
                  </td>
                  <td className="mono">{formatBytes(container.net_rx)}</td>
                  <td className="mono">{formatBytes(container.net_tx)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </section>
    </div>
  );
}
