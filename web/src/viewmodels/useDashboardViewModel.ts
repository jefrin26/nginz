import { requestsPerSecond, requestRateSeries } from "./selectors";
import { useRoutesViewModel } from "./useRoutesViewModel";
import { useStatsViewModel } from "./useStatsViewModel";
import { useStatusViewModel } from "./useStatusViewModel";

export function useDashboardViewModel() {
  const stats = useStatsViewModel();
  const status = useStatusViewModel();
  const routes = useRoutesViewModel();

  return {
    stats,
    status,
    routes,
    rate: requestsPerSecond(stats.series),
    rateSeries: requestRateSeries(stats.series),
  };
}
