import type { SampleDto } from "../bindings/SampleDto";

/** Requests per second between the last two samples that both carry nginx data. */
export function requestsPerSecond(series: SampleDto[]): number {
  for (let i = series.length - 1; i > 0; i -= 1) {
    const current = series[i];
    const previous = series[i - 1];
    if (current.nginx && previous.nginx) {
      const seconds = (current.ts_ms - previous.ts_ms) / 1000;
      if (seconds > 0) {
        return Math.max(0, (current.nginx.requests - previous.nginx.requests) / seconds);
      }
    }
  }
  return 0;
}

/** Full request-rate series, for the sparkline. */
export function requestRateSeries(series: SampleDto[]): number[] {
  const rates: number[] = [];
  for (let i = 1; i < series.length; i += 1) {
    const current = series[i];
    const previous = series[i - 1];
    if (current.nginx && previous.nginx) {
      const seconds = (current.ts_ms - previous.ts_ms) / 1000;
      if (seconds > 0) {
        rates.push(Math.max(0, (current.nginx.requests - previous.nginx.requests) / seconds));
      }
    }
  }
  return rates;
}
