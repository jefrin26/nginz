import { createContext, useContext, useEffect, useState, type ReactNode } from "react";
import { useQuery } from "@tanstack/react-query";
import { api } from "../api/client";
import { useNow } from "../hooks/useNow";
import type { StatsResponse } from "../bindings/StatsResponse";

export type TelemetryState = "connecting" | "live" | "reconnecting" | "polling" | "stale";

type Telemetry = {
  state: TelemetryState;
  live: boolean;
  error: unknown;
  latest: StatsResponse["latest"];
  series: StatsResponse["series"];
  lastEventAt: number | null;
};

const TelemetryContext = createContext<Telemetry | null>(null);
const STALE_AFTER_MS = 12_000;

/**
 * One SSE connection for the whole console: the header, overview and live
 * monitor all read from the same stream. HTTP polling is the fallback when
 * the stream cannot be established. The state reflects what actually happened:
 * live (SSE), reconnecting, polling (HTTP fallback), stale (no recent data),
 * or connecting (first load).
 */
export function TelemetryProvider({ children }: { children: ReactNode }) {
  const [pushed, setPushed] = useState<StatsResponse | null>(null);
  const [streamState, setStreamState] = useState<TelemetryState>("connecting");
  const [lastEventAt, setLastEventAt] = useState<number | null>(null);
  const now = useNow(1_000);

  const query = useQuery({
    queryKey: ["stats"],
    queryFn: api.stats,
    refetchInterval: streamState === "live" ? false : 5_000,
  });

  useEffect(() => {
    const source = new EventSource("/api/stats/stream");
    source.onopen = () => {
      setStreamState("live");
      setLastEventAt(Date.now());
    };
    source.onerror = () => {
      setStreamState(source.readyState === EventSource.CONNECTING ? "reconnecting" : "polling");
    };
    source.addEventListener("stats", (event) => {
      try {
        const next = JSON.parse((event as MessageEvent).data) as StatsResponse;
        setPushed(next);
        setLastEventAt(Date.now());
        setStreamState("live");
      } catch {
        // Ignore malformed frames; polling will recover.
      }
    });
    return () => source.close();
  }, []);

  const data = pushed ?? query.data ?? null;
  const isStale =
    lastEventAt !== null
      ? now - lastEventAt > STALE_AFTER_MS
      : query.isError && !query.data;

  let state: TelemetryState = streamState;
  if (isStale) state = "stale";
  else if (streamState === "connecting" && data !== null) state = "polling";

  return (
    <TelemetryContext.Provider
      value={{
        state,
        live: state === "live",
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
