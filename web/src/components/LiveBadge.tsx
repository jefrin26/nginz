type Props = {
  live: boolean;
  detail?: string;
  size?: "sm" | "md";
};

export function LiveBadge({ live, detail, size = "md" }: Props) {
  return (
    <span
      className={`live-badge ${live ? "is-live" : "is-polling"} live-badge-${size}`}
      title={live ? "Streaming telemetry over Server-Sent Events" : "Telemetry is being polled from the API"}
    >
      <span className="live-dot" />
      {live ? "Live" : "Polling"}
      {detail && <span className="live-detail">{detail}</span>}
    </span>
  );
}
