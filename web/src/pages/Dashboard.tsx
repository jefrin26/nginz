import type { CSSProperties } from "react";
import { ApplyBanner } from "../components/ApplyBanner";
import { AreaChart } from "../components/AreaChart";
import { Icon } from "../components/Icon";
import { PageHeader } from "../components/PageHeader";
import { StatCard } from "../components/StatCard";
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
  const latest = stats.latest;
  const containers = latest?.containers ?? [];
  const nginx = latest?.nginx;
  const tlsRoutes = routes.routes.filter((route) => route.tls).length;
  const issueCount = routes.issues.length;

  const signals = [
    { label: "Config applied", ok: status.status?.ok === true },
    { label: "Live telemetry", ok: stats.live },
    { label: "Fresh discovery", ok: !routes.stale && !routes.sourceError },
    { label: "No route issues", ok: issueCount === 0 },
  ];
  const score = Math.round((signals.filter((signal) => signal.ok).length / signals.length) * 100);

  return (
    <div className="stack">
      <PageHeader
        eyebrow="Control room"
        title="Overview"
        description="A live view of traffic, routes, and the services behind your edge."
        aside={
          <div className="header-meta">
            <span>Last sample {timeAgo(latest?.ts_ms)}</span>
            <span className="header-meta-divider" />
            <span>Every 2 seconds</span>
          </div>
        }
      />

      <ApplyBanner
        status={status.status}
        stale={routes.stale}
        sourceError={routes.sourceError}
        live={stats.live}
      />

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
            <span>{rateSeries.length} samples · updated {timeAgo(latest?.ts_ms)}</span>
          </div>
        </section>

        <section className="panel">
          <div className="panel-head">
            <div>
              <span className="eyebrow">System health</span>
              <h2>Edge status</h2>
              <p>Signals from every layer of the stack.</p>
            </div>
            <span className="panel-icon"><Icon name="shield" size={18} /></span>
          </div>
          <div className="health-hero">
            <div
              className="score-ring"
              style={{ "--score": `${score}%` } as CSSProperties}
              aria-label={`${score} percent of health signals healthy`}
            >
              <div className="score-ring-inner">
                <strong>{score}</strong>
                <span>%</span>
              </div>
            </div>
            <div>
              <strong className="health-title">{score === 100 ? "All systems healthy" : "Needs attention"}</strong>
              <p className="muted">
                {signals.filter((signal) => signal.ok).length} of {signals.length} signals are healthy right now.
              </p>
            </div>
          </div>
          <div className="signal-list">
            {signals.map((signal) => (
              <div className="signal" key={signal.label}>
                <span className={`signal-dot ${signal.ok ? "ok" : "warn"}`} />
                <span>{signal.label}</span>
                <strong className={signal.ok ? "ok-text" : "warn-text"}>{signal.ok ? "OK" : "Check"}</strong>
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
