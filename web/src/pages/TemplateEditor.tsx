import { useEffect, useState } from "react";
import { api, messageFrom } from "../api/client";
import type { CreateTemplateDto } from "../bindings/CreateTemplateDto";
import type { RouteTemplateSpec } from "../bindings/RouteTemplateSpec";
import type { TemplateDto } from "../bindings/TemplateDto";
import type { TemplatePreviewDto } from "../bindings/TemplatePreviewDto";
import type { UpdateTemplateDto } from "../bindings/UpdateTemplateDto";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { ErrorNotice } from "../components/ErrorNotice";
import { Icon } from "../components/Icon";
import { PageHeader } from "../components/PageHeader";
import { useDirtyGuard } from "../hooks/useDirtyGuard";
import { timeAgo } from "../lib/format";
import { RouteTemplateForm } from "./RouteTemplateForm";

type Mode = "raw" | "gui";
type Feedback = { kind: "ok" | "error"; text: string } | null;

type Props = {
  initial: TemplateDto | null;
  create: (input: CreateTemplateDto) => Promise<TemplateDto>;
  save: (id: string, input: UpdateTemplateDto) => Promise<TemplateDto>;
  onSaved: () => void;
  onCancel: () => void;
};

function defaultSpec(): RouteTemplateSpec {
  return {
    version: 1,
    upstream: { algorithm: "round_robin", hash_key: null, keepalive: 0, servers: [] },
    target: {
      kind: "upstream",
      proxy_pass: null,
      root: null,
      status: null,
      body_or_url: null,
      redirect_code: null,
    },
    proxy_headers: { host: true, real_ip: true, forwarded: true, upgrade: true },
    proxy_connect_timeout: null,
    proxy_read_timeout: "60s",
    proxy_send_timeout: null,
    proxy_buffering: false,
    proxy_cache: null,
    proxy_cache_valid: null,
    websocket: true,
    limit_req_zone: null,
    limit_req_burst: null,
    client_max_body_size: null,
    allow: [],
    deny: [],
    auth_basic: null,
    auth_basic_file: null,
    auth_request: null,
    cors: null,
    headers: [],
    rewrites: [],
  };
}

export function TemplateEditor({ initial, create, save, onSaved, onCancel }: Props) {
  const initialMode: Mode = initial?.source === "gui" ? "gui" : "raw";
  const [name, setName] = useState(initial?.name ?? "");
  const [mode, setMode] = useState<Mode>(initialMode);
  const [rawBody, setRawBody] = useState(initial?.body ?? "");
  const [rawUpstream, setRawUpstream] = useState(initial?.upstream_body ?? "");
  const [spec, setSpec] = useState<RouteTemplateSpec>(initial?.spec ?? defaultSpec());
  const [preview, setPreview] = useState<TemplatePreviewDto | null>(null);
  const [previewError, setPreviewError] = useState<unknown>(null);
  const [previewBusy, setPreviewBusy] = useState(false);
  const [feedback, setFeedback] = useState<Feedback>(null);
  const [busy, setBusy] = useState(false);
  const [pendingMode, setPendingMode] = useState<Mode | null>(null);

  const savedName = initial?.name ?? "";
  const savedRawBody = initial?.body ?? "";
  const initialSpecJson = JSON.stringify(initial?.spec ?? defaultSpec());
  const dirty =
    name.trim() !== savedName ||
    mode !== initialMode ||
    (mode === "raw" ? rawBody !== savedRawBody : JSON.stringify(spec) !== initialSpecJson);

  useDirtyGuard(dirty, onCancel);

  useEffect(() => {
    if (mode !== "gui") {
      setPreview(null);
      setPreviewError(null);
      return;
    }
    let cancelled = false;
    const timer = window.setTimeout(async () => {
      setPreviewBusy(true);
      try {
        const result = await api.previewTemplate(spec);
        if (!cancelled) {
          setPreview(result);
          setPreviewError(null);
        }
      } catch (error) {
        if (!cancelled) {
          setPreview(null);
          setPreviewError(error);
        }
      } finally {
        if (!cancelled) setPreviewBusy(false);
      }
    }, 200);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [mode, spec]);

  const applyMode = async (next: Mode) => {
    setPendingMode(null);
    setFeedback(null);
    if (next === "raw" && mode === "gui") {
      try {
        const compiled = await api.previewTemplate(spec);
        setRawBody(compiled.body);
        setRawUpstream(compiled.upstream_body ?? "");
      } catch (error) {
        setFeedback({ kind: "error", text: `Cannot convert GUI config to raw: ${messageFrom(error)}` });
        return;
      }
    }
    setMode(next);
  };

  const requestMode = (next: Mode) => {
    if (next === mode) return;
    if (dirty) {
      setPendingMode(next);
    } else {
      void applyMode(next);
    }
  };

  const validateRaw = async () => {
    setBusy(true);
    setFeedback(null);
    try {
      await api.validateTemplate(rawBody);
      setFeedback({ kind: "ok", text: "Syntax check passed. nginx still has the final say on reload." });
    } catch (error) {
      setFeedback({ kind: "error", text: messageFrom(error, "Syntax check failed.") });
    } finally {
      setBusy(false);
    }
  };

  const submit = async () => {
    setBusy(true);
    setFeedback(null);
    try {
      const trimmed = name.trim();
      if (mode === "gui") {
        // Validate against the backend compiler before persisting.
        await api.previewTemplate(spec);
        if (initial) await save(initial.id, { name: trimmed, spec });
        else await create({ name: trimmed, spec });
      } else {
        await api.validateTemplate(rawBody);
        if (initial) await save(initial.id, { name: trimmed, body: rawBody });
        else await create({ name: trimmed, body: rawBody });
      }
      onSaved();
    } catch (error) {
      setFeedback({ kind: "error", text: messageFrom(error, "Could not save template.") });
    } finally {
      setBusy(false);
    }
  };

  const shownBody = mode === "gui" ? (preview?.body ?? "") : rawBody;
  const shownUpstream = mode === "gui" ? (preview?.upstream_body ?? "") : rawUpstream;
  const dropsUpstream = mode === "raw" && initial?.upstream_body;

  return (
    <div className="stack">
      <PageHeader
        eyebrow="Templates"
        title={initial ? `Edit ${initial.name}` : "Create template"}
        description="Write raw nginx route directives or build them with structured fields. Templates apply to individual routes."
        aside={
          <button className="button button-subtle" onClick={onCancel} type="button">
            <Icon name="close" size={15} /> Back to templates
          </button>
        }
      />

      {initial && (
        <div className="template-meta">
          <span className="badge badge-neutral mono">{initial.id}</span>
          <span className="badge badge-neutral">{initial.source === "gui" ? "GUI config maker" : "Raw nginx config"}</span>
          <span className="muted">{initial.lines} lines · {initial.hash.slice(0, 8)}</span>
          {initial.updated_ms && <span className="muted">updated {timeAgo(initial.updated_ms)}</span>}
          {initial.route_count > 0 && (
            <span className="badge badge-ok">{initial.route_count} route{initial.route_count === 1 ? "" : "s"} using this</span>
          )}
        </div>
      )}

      <section className="panel">
        <div className="form-field form-field-first">
          <label htmlFor="template-name">Template name</label>
          <input
            id="template-name"
            className="form-input"
            value={name}
            maxLength={64}
            placeholder="e.g. Api with caching"
            onChange={(event) => setName(event.target.value)}
          />
          <small className="gui-hint">Used to build the template ID and shown in the route configuration dropdown.</small>
        </div>

        <div className="mode-switch-wrap">
          <span className="gui-label">Configuration editor</span>
          <div className="mode-switch" role="group" aria-label="Configuration editor mode">
            <button
              type="button"
              className={`mode-option ${mode === "raw" ? "mode-active" : ""}`}
              onClick={() => requestMode("raw")}
              aria-pressed={mode === "raw"}
            >
              <Icon name="code" size={16} />
              <span><strong>Raw nginx config</strong><small>Minijinja route directives</small></span>
            </button>
            <button
              type="button"
              className={`mode-option ${mode === "gui" ? "mode-active" : ""}`}
              onClick={() => requestMode("gui")}
              aria-pressed={mode === "gui"}
            >
              <Icon name="sliders" size={16} />
              <span><strong>GUI config maker</strong><small>Structured fields compiled to nginx</small></span>
            </button>
          </div>
        </div>

        {mode === "raw" ? (
          <div className="template-help">
            <p>
              Write directives that run inside the selected route's named <code>location</code> block.
              Do not add <code>server</code>, <code>location</code>, <code>http</code>, <code>upstream</code>, or <code>events</code> blocks.
            </p>
            <p>
              Available Minijinja variables: <code>upstream_name</code>, <code>upstream</code>, <code>host</code>,
              <code>path</code>, <code>port</code>, <code>upstream_port</code>, <code>container</code>,
              <code>id</code>, <code>key</code>, <code>tls</code>, <code>cert</code>, plus <code>regex_escape()</code> and <code>host_pattern()</code>.
            </p>
            {dropsUpstream && (
              <p className="warn-text">Saving in raw mode removes the generated upstream server block ({initial?.upstream_body?.trim().split("\n").length ?? 0} lines).</p>
            )}
          </div>
        ) : (
          <div className="template-help">
            <p>
              Each field compiles to validated nginx directives. Custom upstream servers are rendered into this route's
              <code> upstream &#123; &#125; </code> block; leaving them empty uses the discovered container upstream.
            </p>
          </div>
        )}

        {mode === "raw" ? (
          <label className="sr-only" htmlFor="raw-template-body">Raw nginx directives</label>
        ) : null}
        {mode === "raw" && (
          <textarea
            id="raw-template-body"
            className="template-editor mono"
            spellCheck={false}
            value={rawBody}
            placeholder={"proxy_pass http://{{ upstream_name }};\nproxy_set_header Host $host;\nproxy_read_timeout 60s;\nproxy_buffering off;"}
            onChange={(event) => setRawBody(event.target.value)}
          />
        )}

        {mode === "gui" && <RouteTemplateForm spec={spec} onChange={setSpec} />}

        <div className="editor-preview">
          <div className="editor-preview-head">
            <strong>{mode === "gui" ? "Compiled route config" : "Current route directives"}</strong>
            <span className="muted">
              {mode === "gui" ? (previewBusy ? "compiling…" : "generated from the fields above") : `${rawBody.split("\n").length} lines`}
            </span>
          </div>
          <ErrorNotice error={previewError} title="Invalid GUI config" />
          <pre className="wizard-preview mono">{shownBody || "# No directives yet"}</pre>
          {shownUpstream && (
            <>
              <div className="editor-preview-head editor-preview-sub">
                <strong>Route upstream block</strong>
                <span className="muted">replaces the discovered container upstream</span>
              </div>
              <pre className="wizard-preview mono">{shownUpstream}</pre>
            </>
          )}
        </div>

        <ErrorNotice
          error={feedback?.kind === "error" ? new Error(feedback.text) : null}
          title="Template error"
        />
        {feedback?.kind === "ok" && (
          <div className="banner banner-ok" role="status">{feedback.text}</div>
        )}

        <div className="wizard-footer">
          <button type="button" className="button button-subtle" onClick={onCancel}>
            Cancel
          </button>
          <div className="template-actions">
            {mode === "raw" && (
              <button type="button" className="button button-subtle" onClick={() => void validateRaw()} disabled={busy}>
                Check syntax
              </button>
            )}
            <button type="button" className="button" onClick={() => void submit()} disabled={busy || !name.trim()}>
              {busy ? "Saving…" : initial ? "Save template" : "Create template"}
            </button>
          </div>
        </div>
      </section>

      <ConfirmDialog
        open={pendingMode !== null}
        title={`Switch to ${pendingMode === "raw" ? "raw nginx config" : "GUI config maker"}?`}
        message={
          pendingMode === "raw"
            ? "Switching to raw mode carries the compiled config into the editor. Saving in raw mode removes any generated custom upstream server block."
            : "Switching to the GUI maker restores the structured fields. Raw directives that are not represented by those fields will be replaced when you save."
        }
        confirmLabel="Switch editor"
        onCancel={() => setPendingMode(null)}
        onConfirm={() => {
          if (pendingMode) void applyMode(pendingMode);
        }}
      />
    </div>
  );
}
