import { ApplyBanner } from "../components/ApplyBanner";
import { Sparkline } from "../components/Sparkline";
import { StatCard } from "../components/StatCard";
import { formatBytes, formatNumber, timeAgo } from "../lib/format";
import { useDashboardViewModel } from "../viewmodels/useDashboardViewModel";

export function Dashboard() {
  const { stats, status, routes, rate, rateSeries } = useDashboardViewModel();
  const latest = stats.latest;
  const containers = latest?.containers ?? [];
  const nginx = latest?.nginx;
  const tlsRoutes = routes.routes.filter((route) => route.tls).length;
  const issueCount = routes.issues.length;

  return (
    <div className="stack">
      <section className="page-heading">
        <div>
          <span className="eyebrow">Operations overview</span>
          <h1>Good morning, here’s your edge.</h1>
          <p>Monitor traffic, routes, and service health from one place.</p>
        </div>
        <div className="heading-meta">
          <span className="live-indicator"><span className="status-pulse" /> Live telemetry</span>
          <span className="muted">Updated {timeAgo(latest?.ts_ms)}</span>
        </div>
      </section>

      <ApplyBanner
        status={status.status}
        stale={routes.stale}
        sourceError={routes.sourceError}
        live={stats.live}
      />

      <div className="cards">
        <StatCard
          label="Active connections"
          value={formatNumber(nginx?.active ?? 0)}
          hint={`${formatNumber(nginx?.waiting ?? 0)} waiting`}
          accent="teal"
        />
        <StatCard
          label="Requests"
          value={formatNumber(nginx?.requests ?? 0)}
          hint={`${formatNumber(nginx?.handled ?? 0)} handled`}
          accent="blue"
        />
        <StatCard label="Requests / second" value={rate.toFixed(1)} hint="latest interval" accent="violet" />
        <StatCard
          label="Active routes"
          value={formatNumber(routes.routes.length)}
          hint={`${tlsRoutes} using TLS`}
          accent="amber"
        />
      </div>

      <div className="dashboard-grid">
        <section className="panel chart-panel">
          <div className="panel-head">
            <div>
              <span className="eyebrow">Live performance</span>
              <h2>Request throughput</h2>
            </div>
            <span className="panel-stat">{rate.toFixed(1)} <small>req/s</small></span>
          </div>
          <div className="chart-meta">
            <span><i className="legend-dot teal" /> Requests per second</span>
            <span>{rateSeries.length} samples · {timeAgo(latest?.ts_ms)}</span>
          </div>
          <Sparkline values={rateSeries} height={170} />
        </section>

        <section className="panel health-panel">
          <div className="panel-head">
            <div>
              <span className="eyebrow">System health</span>
              <h2>Edge status</h2>
            </div>
            <span className="health-check">✓</span>
          </div>
          <div className="health-hero">
            <span className="health-ring"><span>OK</span></span>
            <div>
              <strong>Everything is running</strong>
              <span className="muted">nginx is serving traffic normally</span>
            </div>
          </div>
          <div className="health-list">
            <div><span>Routes published</span><strong>{routes.routes.length}</strong></div>
            <div><span>Containers sampled</span><strong>{containers.length}</strong></div>
            <div><span>Configuration issues</span><strong className={issueCount ? "text-warn" : ""}>{issueCount}</strong></div>
          </div>
        </section>
      </div>

      <section className="panel">
        <div className="panel-head">
          <div>
            <span className="eyebrow">Runtime resources</span>
            <h2>Container activity</h2>
          </div>
          <span className="muted">Sampled by Podman</span>
        </div>
        {containers.length === 0 ? (
          <div className="empty-state">
            <span className="empty-icon">◌</span>
            <strong>No container telemetry yet</strong>
            <span className="muted">Resource samples will appear after discovery starts.</span>
          </div>
        ) : (
          <div className="table-wrap">
            <table>
              <thead>
                <tr>
                  <th>Service</th>
                  <th>CPU usage</th>
                  <th>Memory</th>
                  <th>Network received</th>
                  <th>Network sent</th>
                </tr>
              </thead>
              <tbody>
                {containers.map((container) => (
                  <tr key={container.id || container.name}>
                    <td><span className="service-dot" />{container.name}</td>
                    <td>
                      <span className="metric-value">{container.cpu_percent === null ? "—" : `${container.cpu_percent.toFixed(1)}%`}</span>
                      {container.cpu_percent !== null && <span className="meter"><span style={{ width: `${Math.min(container.cpu_percent, 100)}%` }} /></span>}
                    </td>
                    <td>
                      <span className="metric-value">{formatBytes(container.mem_used)}</span>
                      <span className="muted">{container.mem_limit ? ` / ${formatBytes(container.mem_limit)}` : ""}</span>
                    </td>
                    <td className="mono muted">{formatBytes(container.net_rx)}</td>
                    <td className="mono muted">{formatBytes(container.net_tx)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>
    </div>
  );
}
