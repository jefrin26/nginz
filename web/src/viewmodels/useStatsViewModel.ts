import { useEffect, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { api } from "../api/client";
import type { StatsResponse } from "../bindings/StatsResponse";

/**
 * Live stats over SSE, with the polling query as a fallback if the stream
 * cannot connect. Both paths deliver the same DTO shape.
 */
export function useStatsViewModel() {
  const [pushed, setPushed] = useState<StatsResponse | null>(null);
  const [live, setLive] = useState(false);

  const query = useQuery({
    queryKey: ["stats"],
    queryFn: api.stats,
    refetchInterval: live ? false : 5_000,
  });

  useEffect(() => {
    const source = new EventSource("/api/stats/stream");
    source.onopen = () => setLive(true);
    source.onerror = () => setLive(false);
    source.addEventListener("stats", (event) => {
      try {
        setPushed(JSON.parse((event as MessageEvent).data) as StatsResponse);
      } catch {
        // Ignore malformed frames; polling will recover.
      }
    });
    return () => source.close();
  }, []);

  const data = pushed ?? query.data ?? null;
  return {
    live,
    error: query.error,
    latest: data?.latest ?? null,
    series: data?.series ?? [],
  };
}
