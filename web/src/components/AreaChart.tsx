import { useId, useState, type KeyboardEvent, type PointerEvent } from "react";
import { areaPath, chartPoints, chartMax, linePath } from "../lib/chart";
import { formatNumber } from "../lib/format";

type Props = {
  values: number[];
  timestamps?: number[];
  height?: number;
  unit?: string;
  color?: string;
  label?: string;
};

const width = 640;

export function AreaChart({
  values,
  timestamps = [],
  height = 210,
  unit = "",
  color = "var(--accent)",
  label = "metric over time",
}: Props) {
  const gradientId = `area-${useId().replace(/:/g, "")}`;
  const [hover, setHover] = useState<number | null>(null);

  if (values.length < 2) {
    return (
      <div className="chart-empty" style={{ height }}>
        <span className="chart-empty-icon">∿</span>
        Waiting for at least two telemetry samples…
      </div>
    );
  }

  const points = chartPoints(values, width, height, 10);
  const max = chartMax(values);
  const active = hover !== null ? Math.min(hover, points.length - 1) : null;
  const activePoint = active !== null ? points[active] : null;

  const handleMove = (event: PointerEvent<HTMLDivElement>) => {
    const rect = event.currentTarget.getBoundingClientRect();
    if (!rect.width) return;
    const ratio = Math.min(1, Math.max(0, (event.clientX - rect.left) / rect.width));
    setHover(Math.round(ratio * (values.length - 1)));
  };

  const handleKey = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.key === "ArrowLeft" || event.key === "ArrowRight") {
      event.preventDefault();
      setHover((current) => {
        const start = current ?? values.length - 1;
        return Math.min(values.length - 1, Math.max(0, start + (event.key === "ArrowRight" ? 1 : -1)));
      });
    } else if (event.key === "Escape") {
      setHover(null);
    }
  };

  const latest = values[values.length - 1];
  const summary = `${label}: latest ${formatNumber(latest)}${unit}, peak ${formatNumber(max)}${unit} across ${values.length} samples. Use arrow keys to inspect points.`;

  return (
    <div
      className="chart"
      style={{ height }}
      tabIndex={0}
      role="group"
      aria-label={summary}
      onPointerMove={handleMove}
      onPointerLeave={() => setHover(null)}
      onFocus={() => setHover(values.length - 1)}
      onBlur={() => setHover(null)}
      onKeyDown={handleKey}
    >
      <svg
        className="chart-svg"
        viewBox={`0 0 ${width} ${height}`}
        preserveAspectRatio="none"
        role="img"
        aria-hidden="true"
      >
        <defs>
          <linearGradient id={gradientId} x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor={color} stopOpacity="0.26" />
            <stop offset="100%" stopColor={color} stopOpacity="0.01" />
          </linearGradient>
        </defs>
        {[0, 1, 2, 3].map((line) => {
          const y = 10 + ((height - 20) / 3) * line;
          return <line key={line} className="chart-grid" x1="0" y1={y} x2={width} y2={y} />;
        })}
        <path d={areaPath(points, height)} fill={`url(#${gradientId})`} />
        <path
          d={linePath(points)}
          fill="none"
          stroke={color}
          strokeWidth="2"
          vectorEffect="non-scaling-stroke"
          strokeLinejoin="round"
          strokeLinecap="round"
        />
        {activePoint && (
          <>
            <line
              className="chart-guide"
              x1={activePoint.x}
              y1="0"
              x2={activePoint.x}
              y2={height}
            />
            <circle cx={activePoint.x} cy={activePoint.y} r="4" fill={color} stroke="var(--surface)" strokeWidth="2" vectorEffect="non-scaling-stroke" />
          </>
        )}
      </svg>
      <span className="chart-axis chart-axis-top" aria-hidden="true">{formatNumber(max)}</span>
      <span className="chart-axis chart-axis-bottom" aria-hidden="true">0</span>
      {active !== null && (
        <div
          className="chart-tooltip"
          style={{ left: `${Math.min(92, Math.max(8, (points[active].x / width) * 100))}%` }}
        >
          <strong>{formatNumber(values[active])}{unit ? ` ${unit}` : ""}</strong>
          {timestamps[active] && (
            <span>{new Date(timestamps[active]).toLocaleTimeString()}</span>
          )}
        </div>
      )}
      <span className="sr-only">{summary}</span>
    </div>
  );
}
