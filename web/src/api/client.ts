import type { ApplyStatusDto } from "../bindings/ApplyStatusDto";
import type { ConfigDto } from "../bindings/ConfigDto";
import type { CreateTemplateDto } from "../bindings/CreateTemplateDto";
import type { CredentialsDto } from "../bindings/CredentialsDto";
import type { HealthDto } from "../bindings/HealthDto";
import type { RoutesResponse } from "../bindings/RoutesResponse";
import type { SessionDto } from "../bindings/SessionDto";
import type { StatsResponse } from "../bindings/StatsResponse";
import type { TemplateDto } from "../bindings/TemplateDto";
import type { TemplatePreviewDto } from "../bindings/TemplatePreviewDto";
import type { TemplateSpec } from "../bindings/TemplateSpec";
import type { TemplatesResponse } from "../bindings/TemplatesResponse";
import type { UpdateTemplateDto } from "../bindings/UpdateTemplateDto";
import type { ValidateTemplateDto } from "../bindings/ValidateTemplateDto";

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

async function sendJson<T>(method: string, path: string, body: unknown): Promise<T> {
  const response = await fetch(path, {
    method,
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

async function postEmpty(path: string): Promise<void> {
  const response = await fetch(path, {
    method: "POST",
    credentials: "same-origin",
  });
  if (!response.ok) await fail(response);
}

export const api = {
  health: () => getJson<HealthDto>("/api/health"),
  session: () => getJson<SessionDto>("/api/session"),
  setup: (username: string, password: string) =>
    sendJson<SessionDto>("POST", "/api/setup", { username, password } satisfies CredentialsDto),
  login: (username: string, password: string) =>
    sendJson<SessionDto>("POST", "/api/login", { username, password } satisfies CredentialsDto),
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
  reconcile: async (): Promise<void> => postEmpty("/api/reconcile"),

  templates: () => getJson<TemplatesResponse>("/api/templates"),
  template: (id: string) => getJson<TemplateDto>(`/api/templates/${encodeURIComponent(id)}`),
  builtinTemplate: () => getJson<TemplateDto>("/api/templates/builtin"),
  createTemplate: (input: CreateTemplateDto) =>
    sendJson<TemplateDto>("POST", "/api/templates", input),
  updateTemplate: (id: string, input: UpdateTemplateDto) =>
    sendJson<TemplateDto>("PUT", `/api/templates/${encodeURIComponent(id)}`, input),
  deleteTemplate: async (id: string): Promise<void> => {
    const response = await fetch(`/api/templates/${encodeURIComponent(id)}`, {
      method: "DELETE",
      credentials: "same-origin",
    });
    if (!response.ok) await fail(response);
  },
  activateTemplate: (id: string) =>
    sendJson<TemplatesResponse>("POST", `/api/templates/${encodeURIComponent(id)}/activate`, {}),
  validateTemplate: async (body: string): Promise<void> => {
    const response = await fetch("/api/templates/validate", {
      method: "POST",
      headers: {
        accept: "application/json",
        "content-type": "application/json",
      },
      credentials: "same-origin",
      body: JSON.stringify({ body } satisfies ValidateTemplateDto),
    });
    if (!response.ok) await fail(response);
  },
  previewTemplate: (spec: TemplateSpec) =>
    sendJson<TemplatePreviewDto>("POST", "/api/templates/preview", { spec }),
};
