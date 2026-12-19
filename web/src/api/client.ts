import type { ApplyStatusDto } from "../bindings/ApplyStatusDto";
import type { ConfigDto } from "../bindings/ConfigDto";
import type { CredentialsDto } from "../bindings/CredentialsDto";
import type { HealthDto } from "../bindings/HealthDto";
import type { RoutesResponse } from "../bindings/RoutesResponse";
import type { SessionDto } from "../bindings/SessionDto";
import type { StatsResponse } from "../bindings/StatsResponse";

async function fail(response: Response): Promise<never> {
  let message = `${response.status} ${response.statusText}`;
  try {
    const body = (await response.json()) as { error?: string };
    if (body.error) message = body.error;
  } catch {
    // Non-JSON error; keep the status line.
  }
  throw new Error(message);
}

async function getJson<T>(path: string): Promise<T> {
  const response = await fetch(path, {
    headers: { accept: "application/json" },
    credentials: "same-origin",
  });
  if (!response.ok) await fail(response);
  return (await response.json()) as T;
}

async function postJson<T>(path: string, body: CredentialsDto): Promise<T> {
  const response = await fetch(path, {
    method: "POST",
    headers: {
      accept: "application/json",
      "content-type": "application/json",
    },
    credentials: "same-origin",
    body: JSON.stringify(body),
  });
  if (!response.ok) await fail(response);
  return (await response.json()) as T;
}

export const api = {
  health: () => getJson<HealthDto>("/api/health"),
  session: () => getJson<SessionDto>("/api/session"),
  setup: (username: string, password: string) =>
    postJson<SessionDto>("/api/setup", { username, password }),
  login: (username: string, password: string) =>
    postJson<SessionDto>("/api/login", { username, password }),
  logout: async (): Promise<void> => {
    const response = await fetch("/api/logout", {
      method: "POST",
      credentials: "same-origin",
    });
    if (!response.ok) await fail(response);
  },
  routes: () => getJson<RoutesResponse>("/api/routes"),
  status: () => getJson<ApplyStatusDto>("/api/status"),
  stats: () => getJson<StatsResponse>("/api/stats"),
  config: () => getJson<ConfigDto>("/api/config"),
  reconcile: async (): Promise<void> => {
    const response = await fetch("/api/reconcile", {
      method: "POST",
      credentials: "same-origin",
    });
    if (!response.ok) await fail(response);
  },
};
