import type { ApplyStatusDto } from "../bindings/ApplyStatusDto";
import type { ConfigDto } from "../bindings/ConfigDto";
import type { HealthDto } from "../bindings/HealthDto";
import type { RoutesResponse } from "../bindings/RoutesResponse";
import type { StatsResponse } from "../bindings/StatsResponse";

async function getJson<T>(path: string): Promise<T> {
  const response = await fetch(path, { headers: { accept: "application/json" } });
  if (!response.ok) {
    throw new Error(`${response.status} ${response.statusText}`);
  }
  return (await response.json()) as T;
}

export const api = {
  health: () => getJson<HealthDto>("/api/health"),
  routes: () => getJson<RoutesResponse>("/api/routes"),
  status: () => getJson<ApplyStatusDto>("/api/status"),
  stats: () => getJson<StatsResponse>("/api/stats"),
  config: () => getJson<ConfigDto>("/api/config"),
  reconcile: async (): Promise<void> => {
    const response = await fetch("/api/reconcile", { method: "POST" });
    if (!response.ok) {
      throw new Error(`${response.status} ${response.statusText}`);
    }
  },
};
