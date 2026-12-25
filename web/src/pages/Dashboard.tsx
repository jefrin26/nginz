import { ApplyBanner } from "../components/ApplyBanner";
import { AreaChart } from "../components/AreaChart";
import { ErrorNotice } from "../components/ErrorNotice";
import { Icon } from "../components/Icon";
import { PageHeader } from "../components/PageHeader";
import { StatCard } from "../components/StatCard";
import { useNow } from "../hooks/useNow";
import { formatBytes, formatNumber, timeAgo } from "../lib/format";
import { useDashboardViewModel } from "../viewmodels/useDashboardViewModel";

function cpuTone(value: number | null): string {
  if (value === null) return "idle";
  if (value >= 80) return "high";
  if (value >= 50) return "medium";
  return "low";
}

export function Dashboard() {
  const { stats, status, routes, rate, rateSeries, ratePoints } = useDashboardViewModel();
  const now = useNow();
  const latest = stats.latest;
  const containers = latest?.containers ?? [];
  const nginx = latest?.nginx;
  const tlsRoutes = routes.routes.filter((route) => route.tls).length;
  const issueCount = routes.issues.length;

  const signals = [
    {
      label: "Config applied",
      ok: status.status?.ok === true && (!routes.renderHash || status.status?.hash === routes.renderHash),
      detail:
        status.status?.ok === true
          ? `nginx confirmed ${status.status.hash?.slice(0, 8) ?? "the running config"}`
          : status.status?.ok === false
            ? "nginx rejected the last submitted configuration"
            : "no verdict from the nginx agent yet",
    },
    {
      label: "Live telemetry",
      ok: stats.state === "live",
      detail: `SSE stream is ${stats.state}${stats.lastEventAt ? `, last event ${timeAgo(stats.lastEventAt, now)}` : ""}`,
    },
    {
      label: "Fresh discovery",
      ok: !routes.stale && !routes.sourceError,
      detail: routes.sourceError
        ? routes.sourceError
        : `last reconciled ${timeAgo(routes.lastReconcileMs, now)}`,
    },
    {
      label: "No route issues",
      ok: issueCount === 0,
      detail: issueCount === 0 ? "no containers rejected during discovery" : `${issueCount} rejected container(s) on the Routes page`,
    },
  ];
  const failing = signals.filter((signal) => !signal.ok).length;

  return (
    <div className="stack">
      <PageHeader
        eyebrow="Control room"
        title="Overview"
        description="A live view of traffic, routes, and the services behind your edge."
        aside={
          <div className="header-meta">
            <span>Last sample {timeAgo(latest?.ts_ms, now)}</span>
            <span className="header-meta-divider" />
            <span>Polled every 5s / streamed every 2s</span>
          </div>
        }
      />

      <ApplyBanner
        status={status.status}
        stale={routes.stale}
        sourceError={routes.sourceError}
        telemetryState={stats.state}
        renderHash={routes.renderHash}
      />

      <ErrorNotice error={routes.error} title="Routes unavailable" onRetry={() => void routes.refetch()} />
      <ErrorNotice error={status.error} title="Apply status unavailable" />
      <ErrorNotice error={stats.error} title="Telemetry unavailable" />

      <div className="metric-grid">
        <StatCard
          label="Active connections"
          value={formatNumber(nginx?.active ?? 0)}
          hint={`${formatNumber(nginx?.waiting ?? 0)} waiting`}
          accent="teal"
          icon="activity"
          spark={stats.series.map((sample) => sample.nginx?.active ?? 0)}
        />
        <StatCard
          label="Total requests"
          value={formatNumber(nginx?.requests ?? 0)}
          hint={`${formatNumber(nginx?.handled ?? 0)} handled`}
          accent="blue"
          icon="pulse"
        />
        <StatCard
          label="Throughput"
          value={rate.toFixed(1)}
          hint="requests / second"
          accent="violet"
          icon="arrow-up"
          spark={rateSeries}
        />
        <StatCard
          label="Active routes"
          value={formatNumber(routes.routes.length)}
          hint={`${tlsRoutes} secured with TLS`}
          accent="amber"
          icon="routes"
        />
      </div>

      <div className="content-grid content-grid-overview">
        <section className="panel">
          <div className="panel-head">
            <div>
              <span className="eyebrow">Live telemetry</span>
              <h2>Request throughput</h2>
              <p>Requests per second reported by nginx.</p>
            </div>
            <div className="panel-heading-value">
              <strong>{rate.toFixed(1)}</strong>
              <span>req/s</span>
            </div>
          </div>
          <AreaChart
            values={rateSeries}
            timestamps={ratePoints.map((point) => point.ts_ms)}
            unit=" req/s"
            height={210}
            label="Request throughput over time"
          />
          <div className="chart-footer">
            <span><i className="legend-dot" /> Requests per second</span>
            <span>{rateSeries.length} samples · updated {timeAgo(latest?.ts_ms, now)}</span>
          </div>
        </section>

        <section className="panel">
          <div className="panel-head">
            <div>
              <span className="eyebrow">System health</span>
              <h2>Edge status</h2>
              <p>Live checks across the control plane and data plane.</p>
            </div>
            <span className="panel-icon"><Icon name="shield" size={18} /></span>
          </div>
          <div className={`health-summary ${failing ? "health-summary-warn" : "health-summary-ok"}`}>
            <Icon name={failing ? "alert" : "check"} size={18} />
            <div>
              <strong className="health-title">{failing === 0 ? "All checks passing" : `${failing} of ${signals.length} checks need attention`}</strong>
              <p className="muted">Each row below is one real check, not a weighted score.</p>
            </div>
          </div>
          <div className="signal-list">
            {signals.map((signal) => (
              <div className="signal" key={signal.label}>
                <span className={`signal-dot ${signal.ok ? "ok" : "warn"}`} />
                <div className="signal-body">
                  <strong>{signal.label}</strong>
                  <span className="muted">{signal.detail}</span>
                </div>
                <span className={signal.ok ? "ok-text" : "warn-text"}>{signal.ok ? "OK" : "Check"}</span>
              </div>
            ))}
          </div>
        </section>
      </div>

      <section className="panel">
        <div className="panel-head">
          <div>
            <span className="eyebrow">Runtime resources</span>
            <h2>Container activity</h2>
            <p>CPU, memory, and network samples collected by Podman.</p>
          </div>
          <span className="panel-tag"><Icon name="server" size={15} /> {containers.length} sampled</span>
        </div>
        {containers.length === 0 ? (
          <div className="empty-state">
            <span className="empty-icon"><Icon name="server" size={26} /></span>
            <strong>No container telemetry yet</strong>
            <span className="muted">Resource samples appear as soon as discovery starts.</span>
          </div>
        ) : (
          <div className="table-wrap">
            <table className="data-table">
              <thead>
                <tr>
                  <th>Service</th>
                  <th>CPU</th>
                  <th>Memory</th>
                  <th>Received</th>
                  <th>Sent</th>
                </tr>
              </thead>
              <tbody>
                {containers.map((container) => (
                  <tr key={container.id || container.name}>
                    <td><span className="service-cell"><span className="service-dot" />{container.name}</span></td>
                    <td>
                      <div className="cell-metric">
                        <span className="metric-value">{container.cpu_percent === null ? "—" : `${container.cpu_percent.toFixed(1)}%`}</span>
                        <span className={`meter meter-${cpuTone(container.cpu_percent)}`}>
                          <span style={{ width: `${Math.min(container.cpu_percent ?? 0, 100)}%` }} />
                        </span>
                      </div>
                    </td>
                    <td>
                      <div className="cell-metric">
                        <span className="metric-value">{formatBytes(container.mem_used)}</span>
                        {container.mem_limit && <span className="muted">/ {formatBytes(container.mem_limit)}</span>}
                      </div>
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
