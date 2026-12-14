export type Point = { x: number; y: number };

export function chartMax(values: number[]): number {
  const peak = values.length ? Math.max(...values) : 0;
  if (peak <= 0) return 1;
  const magnitude = 10 ** Math.floor(Math.log10(peak));
  return Math.ceil((peak * 1.12) / (magnitude / 2)) * (magnitude / 2);
}

export function chartPoints(values: number[], width: number, height: number, padding = 4): Point[] {
  const max = chartMax(values);
  const usable = Math.max(1, height - padding * 2);
  const step = values.length > 1 ? width / (values.length - 1) : 0;
  return values.map((value, index) => ({
    x: index * step,
    y: padding + usable - (Math.max(0, value) / max) * usable,
  }));
}

export function linePath(points: Point[]): string {
  return points.map((point, i) => `${i === 0 ? "M" : "L"}${point.x.toFixed(2)},${point.y.toFixed(2)}`).join(" ");
}

export function areaPath(points: Point[], height: number): string {
  if (!points.length) return "";
  const first = points[0];
  const last = points[points.length - 1];
  return `${linePath(points)} L${last.x.toFixed(2)},${height} L${first.x.toFixed(2)},${height} Z`;
}
