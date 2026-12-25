import type { TelemetryState } from "../viewmodels/TelemetryContext";

type Props = {
  state: TelemetryState;
  detail?: string;
  size?: "sm" | "md";
};

const labels: Record<TelemetryState, string> = {
  live: "Live",
  reconnecting: "Reconnecting",
  polling: "Polling",
  stale: "Stale",
  connecting: "Connecting",
};

const titles: Record<TelemetryState, string> = {
  live: "Receiving telemetry over the Server-Sent Events stream",
  reconnecting: "SSE stream dropped; reconnecting to /api/stats/stream",
  polling: "SSE unavailable; fetching /api/stats every 5 seconds",
  stale: "No fresh telemetry in the last 12 seconds",
  connecting: "Establishing telemetry connection",
};

export function LiveBadge({ state, detail, size = "md" }: Props) {
  return (
    <span
      className={`live-badge state-${state} live-badge-${size}`}
      title={titles[state]}
    >
      <span className="live-dot" />
      {labels[state]}
      {detail && <span className="live-detail">{detail}</span>}
    </span>
  );
}
