import { requestsPerSecond, requestRatePoints, requestRateSeries } from "./selectors";
import { useRoutesViewModel } from "./useRoutesViewModel";
import { useTelemetry } from "./TelemetryContext";
import { useStatusViewModel } from "./useStatusViewModel";

export function useDashboardViewModel() {
  const stats = useTelemetry();
  const status = useStatusViewModel();
  const routes = useRoutesViewModel();
  const ratePoints = requestRatePoints(stats.series);

  return {
    stats,
    status,
    routes,
    rate: requestsPerSecond(stats.series),
    rateSeries: requestRateSeries(stats.series),
    ratePoints,
  };
}
