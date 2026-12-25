import type { ApplyStatusDto } from "../bindings/ApplyStatusDto";
import type { AssignRouteTemplateDto } from "../bindings/AssignRouteTemplateDto";
import type { CreateTemplateDto } from "../bindings/CreateTemplateDto";
import type { CredentialsDto } from "../bindings/CredentialsDto";
import type { HealthDto } from "../bindings/HealthDto";
import type { RoutesResponse } from "../bindings/RoutesResponse";
import type { RouteTemplateSpec } from "../bindings/RouteTemplateSpec";
import type { SessionDto } from "../bindings/SessionDto";
import type { SettingsDto } from "../bindings/SettingsDto";
import type { StatsResponse } from "../bindings/StatsResponse";
import type { TemplateDto } from "../bindings/TemplateDto";
import type { TemplatePreviewDto } from "../bindings/TemplatePreviewDto";
import type { TemplatesResponse } from "../bindings/TemplatesResponse";
import type { UpdateTemplateDto } from "../bindings/UpdateTemplateDto";
import type { UpdateSettingsDto } from "../bindings/UpdateSettingsDto";
import type { ValidateTemplateDto } from "../bindings/ValidateTemplateDto";

export class ApiError extends Error {
  readonly status: number;
  readonly needsSetup: boolean;

  constructor(status: number, message: string, needsSetup = false) {
    super(message);
    this.name = "ApiError";
    this.status = status;
    this.needsSetup = needsSetup;
  }
}

type AuthHandlers = {
  onUnauthorized: () => void;
  onNeedsSetup: () => void;
};

let authHandlers: AuthHandlers | null = null;

/** Let the app react to expired sessions and first-run setup from any request. */
export function setAuthHandlers(handlers: AuthHandlers | null): void {
  authHandlers = handlers;
}

async function fail(response: Response): Promise<never> {
  let message = `${response.status} ${response.statusText}`;
  let needsSetup = false;
  try {
    const body = (await response.json()) as { error?: string; needs_setup?: boolean };
    if (body.error) message = body.error;
    needsSetup = body.needs_setup === true;
  } catch {
    // Non-JSON error; keep the status line.
  }

  if (response.status === 401) authHandlers?.onUnauthorized();
  if (needsSetup) authHandlers?.onNeedsSetup();
  throw new ApiError(response.status, message, needsSetup);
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
  assignRouteTemplate: (id: string, templateId: string | null) =>
    sendJson<RoutesResponse>(
      "PUT",
      `/api/routes/${encodeURIComponent(id)}/template`,
      { template_id: templateId } satisfies AssignRouteTemplateDto,
    ),
  status: () => getJson<ApplyStatusDto>("/api/status"),
  stats: () => getJson<StatsResponse>("/api/stats"),
  reconcile: async (): Promise<void> => postEmpty("/api/reconcile"),
  settings: () => getJson<SettingsDto>("/api/settings"),
  updateSettings: (input: UpdateSettingsDto) =>
    sendJson<SettingsDto>("PUT", "/api/settings", input),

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
  previewTemplate: (spec: RouteTemplateSpec) =>
    sendJson<TemplatePreviewDto>("POST", "/api/templates/preview", { spec }),
};

export function messageFrom(error: unknown, fallback = "Request failed."): string {
  return error instanceof Error ? error.message : fallback;
}
