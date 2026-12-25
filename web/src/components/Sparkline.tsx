import { useId } from "react";
import { areaPath, chartPoints, linePath } from "../lib/chart";

type Props = {
  values: number[];
  height?: number;
  stroke?: string;
  label?: string;
};

export function Sparkline({ values, height = 38, stroke = "var(--accent)", label = "metric over time" }: Props) {
  const gradientId = `spark-${useId().replace(/:/g, "")}`;
  const width = 200;

  if (values.length < 2) {
    return <div className="sparkline-empty" style={{ height }} aria-hidden="true" />;
  }

  const points = chartPoints(values, width, height, 3);

  return (
    <svg
      className="sparkline"
      viewBox={`0 0 ${width} ${height}`}
      preserveAspectRatio="none"
      style={{ height }}
      role="img"
      aria-label={`${label}: latest ${values[values.length - 1].toFixed(1)}, peak ${Math.max(...values).toFixed(1)}`}
    >
      <defs>
        <linearGradient id={gradientId} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor={stroke} stopOpacity="0.28" />
          <stop offset="100%" stopColor={stroke} stopOpacity="0" />
        </linearGradient>
      </defs>
      <path d={areaPath(points, height)} fill={`url(#${gradientId})`} />
      <path
        d={linePath(points)}
        fill="none"
        stroke={stroke}
        strokeWidth={1.5}
        vectorEffect="non-scaling-stroke"
        strokeLinejoin="round"
      />
    </svg>
  );
}
