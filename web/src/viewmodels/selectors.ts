import type { SampleDto } from "../bindings/SampleDto";

export type TimedValue = { ts_ms: number; value: number };

function rateAt(current: SampleDto, previous: SampleDto): number | null {
  if (!current.nginx || !previous.nginx) return null;
  const seconds = (current.ts_ms - previous.ts_ms) / 1000;
  if (seconds <= 0) return null;
  return Math.max(0, (current.nginx.requests - previous.nginx.requests) / seconds);
}

/** Requests per second between the last two samples that both carry nginx data. */
export function requestsPerSecond(series: SampleDto[]): number {
  for (let i = series.length - 1; i > 0; i -= 1) {
    const rate = rateAt(series[i], series[i - 1]);
    if (rate !== null) return rate;
  }
  return 0;
}

/** Request-rate samples with their timestamps, ready for charting. */
export function requestRatePoints(series: SampleDto[]): TimedValue[] {
  const points: TimedValue[] = [];
  for (let i = 1; i < series.length; i += 1) {
    const rate = rateAt(series[i], series[i - 1]);
    if (rate !== null) points.push({ ts_ms: series[i].ts_ms, value: rate });
  }
  return points;
}

export function requestRateSeries(series: SampleDto[]): number[] {
  return requestRatePoints(series).map((point) => point.value);
}

/** Active-connection samples over time. */
export function connectionPoints(series: SampleDto[]): TimedValue[] {
  return series.map((sample) => ({ ts_ms: sample.ts_ms, value: sample.nginx?.active ?? 0 }));
}

/** Per-container history for one of the sampled resource metrics. */
export function containerMetricSeries(
  series: SampleDto[],
  id: string,
  metric: "cpu" | "memory",
): number[] {
  return series.map((sample) => {
    const container = sample.containers.find((item) => item.id === id);
    if (!container) return 0;
    return metric === "cpu" ? (container.cpu_percent ?? 0) : (container.mem_used ?? 0);
  });
}
