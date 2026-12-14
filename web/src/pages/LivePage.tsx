import { AreaChart } from "../components/AreaChart";
import { Icon } from "../components/Icon";
import { LiveBadge } from "../components/LiveBadge";
import { PageHeader } from "../components/PageHeader";
import { Sparkline } from "../components/Sparkline";
import { StatCard } from "../components/StatCard";
import { formatBytes, formatClock, formatNumber, timeAgo } from "../lib/format";
import { connectionPoints, containerMetricSeries, requestRatePoints } from "../viewmodels/selectors";
import { useTelemetry } from "../viewmodels/TelemetryContext";

export function LivePage() {
  const { live, latest, series, lastEventAt } = useTelemetry();
  const nginx = latest?.nginx;
  const containers = latest?.containers ?? [];
  const ratePoints = requestRatePoints(series);
  const connectionSeries = connectionPoints(series);
  const rate = ratePoints.at(-1)?.value ?? 0;
  const events = ratePoints.slice(-7).reverse();

  const connectionStates = [
    { label: "Active", value: nginx?.active ?? 0, accent: "teal" },
    { label: "Reading", value: nginx?.reading ?? 0, accent: "blue" },
    { label: "Writing", value: nginx?.writing ?? 0, accent: "violet" },
    { label: "Waiting", value: nginx?.waiting ?? 0, accent: "amber" },
  ];
  const statePeak = Math.max(1, ...connectionStates.map((state) => state.value));

  return (
    <div className="stack">
      <PageHeader
        eyebrow="Live monitoring"
        title="Real-time metrics"
        description="A direct window into nginx and the containers behind it, refreshed every two seconds."
        aside={
          <div className="header-meta">
            <LiveBadge live={live} detail={timeAgo(lastEventAt)} />
            <span className="header-meta-divider" />
            <span>SSE stream</span>
          </div>
        }
      />

      <div className="metric-grid">
        <StatCard
          label="Active connections"
          value={formatNumber(nginx?.active ?? 0)}
          hint="currently open"
          accent="teal"
          icon="activity"
          spark={connectionSeries.map((point) => point.value)}
        />
        <StatCard
          label="Throughput"
          value={rate.toFixed(1)}
          hint="requests / second"
          accent="violet"
          icon="pulse"
          spark={ratePoints.map((point) => point.value)}
        />
        <StatCard
          label="Requests accepted"
          value={formatNumber(nginx?.accepts ?? 0)}
          hint={`${formatNumber(nginx?.handled ?? 0)} handled`}
          accent="blue"
          icon="arrow-up"
        />
        <StatCard
          label="Waiting connections"
          value={formatNumber(nginx?.waiting ?? 0)}
          hint="keep-alive sockets"
          accent="amber"
          icon="clock"
        />
      </div>

      <section className="panel">
        <div className="panel-head">
          <div>
            <span className="eyebrow">Traffic stream</span>
            <h2>Request throughput</h2>
            <p>Calculated from consecutive nginx request counters.</p>
          </div>
          <div className="panel-heading-value">
            <strong>{rate.toFixed(1)}</strong>
            <span>req/s</span>
          </div>
        </div>
        <AreaChart
          values={ratePoints.map((point) => point.value)}
          timestamps={ratePoints.map((point) => point.ts_ms)}
          unit=" req/s"
          height={230}
          label="Live request throughput"
        />
        <div className="chart-footer">
          <span><i className="legend-dot" /> Requests per second</span>
          <span>{ratePoints.length} samples in buffer</span>
        </div>
      </section>

      <div className="content-grid content-grid-live">
        <section className="panel">
          <div className="panel-head">
            <div>
              <span className="eyebrow">Connections</span>
              <h2>Active sockets</h2>
            </div>
          </div>
          <AreaChart
            values={connectionSeries.map((point) => point.value)}
            timestamps={connectionSeries.map((point) => point.ts_ms)}
            color="var(--blue)"
            height={165}
            label="Active connections over time"
          />
        </section>
        <section className="panel">
          <div className="panel-head">
            <div>
              <span className="eyebrow">Connection mix</span>
              <h2>Current state</h2>
            </div>
            <span className="panel-icon"><Icon name="network" size={18} /></span>
          </div>
          <div className="state-list">
            {connectionStates.map((state) => (
              <div className="state-row" key={state.label}>
                <div className="state-label">
                  <i className={`legend-dot ${state.accent}`} /> {state.label}
                </div>
                <strong>{formatNumber(state.value)}</strong>
                <span className={`meter meter-${state.accent}`}>
                  <span style={{ width: `${(state.value / statePeak) * 100}%` }} />
                </span>
              </div>
            ))}
          </div>
        </section>
      </div>

      <section className="panel">
        <div className="panel-head">
          <div>
            <span className="eyebrow">Container telemetry</span>
            <h2>Resource usage</h2>
            <p>Live CPU and memory traces for every sampled service.</p>
          </div>
          <span className="panel-tag"><Icon name="cpu" size={15} /> {containers.length} services</span>
        </div>
        {containers.length === 0 ? (
          <div className="empty-state">
            <span className="empty-icon"><Icon name="server" size={26} /></span>
            <strong>Waiting for resource samples</strong>
            <span className="muted">Container metrics appear here after the first discovery pass.</span>
          </div>
        ) : (
          <div className="container-grid">
            {containers.map((container) => {
              const cpuSeries = containerMetricSeries(series, container.id, "cpu");
              const memorySeries = containerMetricSeries(series, container.id, "memory");
              const memoryPercent = container.mem_limit && container.mem_used
                ? Math.min(100, (container.mem_used / container.mem_limit) * 100)
                : 0;
              return (
                <article className="container-card" key={container.id || container.name}>
                  <div className="container-head">
                    <span className="container-icon"><Icon name="server" size={17} /></span>
                    <div>
                      <strong>{container.name}</strong>
                      <span className="muted">sampled continuously</span>
                    </div>
                    <span className="service-dot" />
                  </div>
                  <div className="container-metrics">
                    <div>
                      <span className="mini-label">CPU</span>
                      <strong>{container.cpu_percent === null ? "—" : `${container.cpu_percent.toFixed(1)}%`}</strong>
                      <Sparkline values={cpuSeries} stroke="var(--teal)" height={34} label={`${container.name} CPU history`} />
                    </div>
                    <div>
                      <span className="mini-label">Memory</span>
                      <strong>{formatBytes(container.mem_used)}</strong>
                      <Sparkline values={memorySeries} stroke="var(--violet)" height={34} label={`${container.name} memory history`} />
                    </div>
                  </div>
                  {container.mem_limit && (
                    <span className="meter meter-violet container-memory-meter">
                      <span style={{ width: `${memoryPercent}%` }} />
                    </span>
                  )}
                  <div className="container-network">
                    <span><Icon name="arrow-down" size={14} /> {formatBytes(container.net_rx)}</span>
                    <span><Icon name="arrow-up" size={14} /> {formatBytes(container.net_tx)}</span>
                  </div>
                </article>
              );
            })}
          </div>
        )}
      </section>

      <section className="panel">
        <div className="panel-head">
          <div>
            <span className="eyebrow">Stream log</span>
            <h2>Recent samples</h2>
            <p>The latest readings received from the telemetry stream.</p>
          </div>
          <LiveBadge live={live} size="sm" />
        </div>
        <div className="event-feed">
          {events.length === 0 ? (
            <p className="muted">No samples received yet.</p>
          ) : (
            events.map((event, index) => {
              const sample = series.find((item) => item.ts_ms === event.ts_ms);
              return (
                <div className={`event-row ${index === 0 ? "event-latest" : ""}`} key={event.ts_ms}>
                  <span className="event-time">{formatClock(event.ts_ms)}</span>
                  <span className="event-marker" />
                  <span className="event-label">{index === 0 ? "Latest sample" : "Throughput"}</span>
                  <strong>{event.value.toFixed(1)} req/s</strong>
                  <span className="muted">{sample?.nginx?.active ?? 0} active · {sample?.containers.length ?? 0} services</span>
                </div>
              );
            })
          )}
        </div>
      </section>
    </div>
  );
}
