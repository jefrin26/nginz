type Props = {
  values: number[];
  height?: number;
  stroke?: string;
};

export function Sparkline({ values, height = 56, stroke = "var(--accent)" }: Props) {
  const width = 640;
  if (values.length < 2) {
    return (
      <div className="sparkline-empty" style={{ height }}>
        gathering samples…
      </div>
    );
  }
  const max = Math.max(...values, 1);
  const step = width / (values.length - 1);
  const points = values
    .map((value, index) => {
      const x = index * step;
      const y = height - (value / max) * (height - 4) - 2;
      return `${x.toFixed(2)},${y.toFixed(2)}`;
    })
    .join(" ");

  return (
    <svg
      className="sparkline"
      viewBox={`0 0 ${width} ${height}`}
      preserveAspectRatio="none"
      style={{ height }}
      role="img"
      aria-label="request rate over time"
    >
      <polyline
        fill="none"
        stroke={stroke}
        strokeWidth="1.75"
        points={points}
        vectorEffect="non-scaling-stroke"
      />
    </svg>
  );
}
