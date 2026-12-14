import { createContext, useContext, useEffect, useState, type ReactNode } from "react";
import { useQuery } from "@tanstack/react-query";
import { api } from "../api/client";
import type { StatsResponse } from "../bindings/StatsResponse";

type Telemetry = {
  live: boolean;
  error: unknown;
  latest: StatsResponse["latest"];
  series: StatsResponse["series"];
  lastEventAt: number | null;
};

const TelemetryContext = createContext<Telemetry | null>(null);

/**
 * One SSE connection for the whole console: the header, overview and live
 * monitor all read from the same stream. HTTP polling is the fallback when
 * the stream cannot be established.
 */
export function TelemetryProvider({ children }: { children: ReactNode }) {
  const [pushed, setPushed] = useState<StatsResponse | null>(null);
  const [live, setLive] = useState(false);
  const [lastEventAt, setLastEventAt] = useState<number | null>(null);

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
        const next = JSON.parse((event as MessageEvent).data) as StatsResponse;
        setPushed(next);
        setLastEventAt(Date.now());
      } catch {
        // Ignore malformed frames; polling will recover.
      }
    });
    return () => source.close();
  }, []);

  const data = pushed ?? query.data ?? null;
  return (
    <TelemetryContext.Provider
      value={{
        live,
        error: query.error,
        latest: data?.latest ?? null,
        series: data?.series ?? [],
        lastEventAt,
      }}
    >
      {children}
    </TelemetryContext.Provider>
  );
}

export function useTelemetry(): Telemetry {
  const value = useContext(TelemetryContext);
  if (!value) throw new Error("useTelemetry must be used inside TelemetryProvider");
  return value;
}
