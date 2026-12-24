import { useEffect, useState } from "react";
import { api } from "../api/client";
import { Icon } from "../components/Icon";
import { PageHeader } from "../components/PageHeader";
import { TemplateWizard } from "./TemplateWizard";
import { useStatusViewModel } from "../viewmodels/useStatusViewModel";
import { useTemplatesViewModel } from "../viewmodels/useTemplatesViewModel";

type Feedback = { kind: "ok" | "error"; message: string } | null;

export function TemplatesPage() {
  const {
    templates,
    isLoading,
    refetch,
    create,
    save,
    remove,
    activate,
    validate,
    builtin,
  } = useTemplatesViewModel();
  const { status } = useStatusViewModel();

  const [selectedId, setSelectedId] = useState("");
  const [creating, setCreating] = useState(false);
  const [name, setName] = useState("");
  const [body, setBody] = useState("");
  const [original, setOriginal] = useState({ name: "", body: "" });
  const [busy, setBusy] = useState(false);
  const [feedback, setFeedback] = useState<Feedback>(null);
  const [showHelp, setShowHelp] = useState(false);
  const [guiBuilder, setGuiBuilder] = useState(false);

  const list = templates?.templates ?? [];
  const active = templates?.active ?? "default";
  const selected = list.find((item) => item.id === selectedId) ?? null;
  const dirty = name !== original.name || body !== original.body;
  const canDelete = !creating && selectedId !== active && list.length > 1;

  if (guiBuilder) {
    return (
      <TemplateWizard
        create={create}
        onCreated={(id) => {
          setGuiBuilder(false);
          setCreating(false);
          setSelectedId(id);
          void refetch();
        }}
        onCancel={() => setGuiBuilder(false)}
      />
    );
  }

  const loadTemplate = async (id: string) => {
    setBusy(true);
    setFeedback(null);
    try {
      const template = await api.template(id);
      setSelectedId(template.id);
      setName(template.name);
      setBody(template.body);
      setOriginal({ name: template.name, body: template.body });
    } catch (error) {
      setFeedback({ kind: "error", message: messageFrom(error) });
    } finally {
      setBusy(false);
    }
  };

  // Load the active (or first) template once the saved list arrives, and after
  // deleting the currently selected template.
  useEffect(() => {
    if (creating || selectedId || list.length === 0) return;
    const initial = list.find((item) => item.id === active) ?? list[0];
    void loadTemplate(initial.id);
  }, [active, creating, list.length, selectedId]);

  const run = async (action: () => Promise<void>, success?: string) => {
    setBusy(true);
    setFeedback(null);
    try {
      await action();
      if (success) setFeedback({ kind: "ok", message: success });
    } catch (error) {
      setFeedback({ kind: "error", message: messageFrom(error) });
    } finally {
      setBusy(false);
    }
  };

  const startNew = () => {
    setCreating(true);
    setName("");
    setBody("");
    setOriginal({ name: "", body: "" });
    setFeedback(null);
  };

  const selectTemplate = (id: string) => {
    setCreating(false);
    void loadTemplate(id);
  };

  const useBuiltinDefault = async () => {
    try {
      const builtIn = await builtin();
      setBody(builtIn.body);
      if (creating && !name.trim()) setName("Custom");
      setFeedback({
        kind: "ok",
        message: "Loaded the built-in default into the editor. Save or create to keep it.",
      });
    } catch (error) {
      setFeedback({ kind: "error", message: messageFrom(error) });
    }
  };

  const duplicate = () =>
    run(async () => {
      const created = await create({ name: `${name.trim() || "Template"} copy`, body });
      setCreating(false);
      setSelectedId(created.id);
      setName(created.name);
      setBody(created.body);
      setOriginal({ name: created.name, body: created.body });
    }, "Template created.");

  const submitCreate = () =>
    run(async () => {
      const created = await create({ name, body });
      setCreating(false);
      setSelectedId(created.id);
      setName(created.name);
      setBody(created.body);
      setOriginal({ name: created.name, body: created.body });
      setFeedback({ kind: "ok", message: `Created '${created.name}'. Activate it to apply.` });
    });

  const submitSave = () =>
    run(async () => {
      if (!selected) return;
      const updated = await save(selected.id, { name, body });
      setName(updated.name);
      setBody(updated.body);
      setOriginal({ name: updated.name, body: updated.body });
      setFeedback({
        kind: "ok",
        message:
          selected.id === active
            ? "Saved and reconciled the active template."
            : `Saved '${updated.name}'.`,
      });
    });

  const submitActivate = () =>
    run(async () => {
      if (!selected) return;
      if (dirty) {
        const updated = await save(selected.id, { name, body });
        setName(updated.name);
        setBody(updated.body);
        setOriginal({ name: updated.name, body: updated.body });
      }
      await activate(selected.id);
      setFeedback({
        kind: "ok",
        message: `Activated '${name}'. nginx -t will validate the rendered config before reload.`,
      });
    });

  const submitDelete = () =>
    run(async () => {
      if (!selected) return;
      await remove(selected.id);
      setSelectedId("");
      setFeedback({ kind: "ok", message: "Template deleted." });
    });

  const submitValidate = () =>
    run(async () => {
      await validate(body);
      setFeedback({ kind: "ok", message: "Template compiles and renders against the current context." });
    });

  return (
    <div className="stack">
      <PageHeader
        eyebrow="Configuration templates"
        title="Templates"
        description="Create and select the Minijinja template that renders the nginx configuration."
        aside={
          <div className="header-actions">
            <span className="hash-pill mono">active: {active}</span>
            <button className="button button-subtle" onClick={() => void refetch()}>
              <Icon name="refresh" size={15} />
              Refresh
            </button>
          </div>
        }
      />

      <section className="panel">
        <div className="panel-head">
          <div>
            <span className="eyebrow">Saved templates</span>
            <h2>Select a template</h2>
            <p>Choose a saved template to edit or activate it.</p>
          </div>
          <span className="panel-tag mono">{list.length} saved</span>
        </div>

        <div className="template-picker">
          <label className="sr-only" htmlFor="template-select">
            Saved templates
          </label>
          <select
            id="template-select"
            className="form-select"
            value={creating ? "" : selectedId}
            onChange={(event) => selectTemplate(event.target.value)}
            disabled={isLoading || busy}
          >
            {creating && <option value="">New template…</option>}
            {list.map((template) => (
              <option key={template.id} value={template.id}>
                {template.name}
                {template.id === active ? " · active" : ""}
              </option>
            ))}
          </select>
          <button className="button button-subtle" onClick={startNew} disabled={busy}>
            <Icon name="layers" size={15} />
            New template
          </button>
          <button className="button" onClick={() => setGuiBuilder(true)} disabled={busy}>
            GUI builder
          </button>
          <button
            className="button button-subtle"
            onClick={() => void useBuiltinDefault()}
            disabled={busy}
          >
            Use built-in default
          </button>
          <button
            className="button button-subtle"
            onClick={() => void submitActivate()}
            disabled={busy || creating || !selected}
          >
            <Icon name="check" size={15} />
            Activate
          </button>
          <button
            className="button button-danger"
            onClick={() => void submitDelete()}
            disabled={busy || !canDelete}
            title={
              selectedId === active
                ? "Activate another template before deleting this one"
                : undefined
            }
          >
            Delete
          </button>
        </div>

        {status?.ok === false && (
          <div className="banner banner-error">
            <strong>Last nginx apply failed</strong>
            <span className="mono">{status.error ?? "nginx rejected the rendered configuration"}</span>
          </div>
        )}
        {feedback && (
          <div className={feedback.kind === "ok" ? "banner banner-ok" : "banner banner-error"}>
            {feedback.message}
          </div>
        )}
      </section>

      <section className="panel">
        <div className="panel-head">
          <div>
            <span className="eyebrow">{creating ? "Create" : "Editor"}</span>
            <h2>{creating ? "New template" : name || selected?.name || "Template"}</h2>
            <p>
              Full nginx config fragment. Rendered with the current routes and console context,
              then checked by Minijinja and nginx -t before going live.
            </p>
            {!creating && selected?.source === "gui" && (
              <p className="banner banner-ok">GUI-owned config. Editing this script will switch it to script mode.</p>
            )}
          </div>
          <button
            className="button button-subtle"
            onClick={() => setShowHelp((value) => !value)}
            aria-expanded={showHelp}
          >
            {showHelp ? "Hide variables" : "Available variables"}
          </button>
        </div>

        {showHelp && (
          <div className="template-help">
            <p>
              <code>dispatch</code> — sorted <code>&#123;pattern, suffix, upstream_name, upstream&#125;</code> entries
              used by the default map directive.
            </p>
            <p>
              <code>hosts</code> — virtual hosts with <code>host, port, tls, cert, locations[]</code>
              (each location has <code>path, upstream, container</code>).
            </p>
            <p>
              <code>routes</code> — validated label routes with <code>id, container, host, port,
              upstream_port, path, tls, cert, upstream</code>.
            </p>
            <p>
              <code>console</code> — admin console vhost (or null) with <code>names, port, tls,
              cert, upstream, merged[]</code>.
            </p>
            <p>
              Helpers <code>regex_escape(value)</code> and <code>host_pattern(host)</code> are
              available. Undefined variables abort rendering.
            </p>
          </div>
        )}

        <div className="form-field">
          <label htmlFor="template-name">Template name</label>
          <input
            id="template-name"
            className="form-input"
            value={name}
            onChange={(event) => setName(event.target.value)}
            placeholder="e.g. Custom dispatch"
            disabled={busy}
            maxLength={64}
          />
        </div>

        <div className="form-field">
          <label htmlFor="template-body">Template body (Minijinja)</label>
          <textarea
            id="template-body"
            className="template-editor mono"
            value={body}
            onChange={(event) => setBody(event.target.value)}
            spellCheck={false}
            rows={22}
            disabled={busy}
          />
        </div>

        <div className="template-actions">
          {creating ? (
            <button
              className="button"
              onClick={() => void submitCreate()}
              disabled={busy || !name.trim() || !body.trim()}
            >
              <Icon name="check" size={15} />
              Create template
            </button>
          ) : (
            <>
              <button
                className="button"
                onClick={() => void submitSave()}
                disabled={busy || !selected || !dirty}
              >
                <Icon name="check" size={15} />
                Save changes
              </button>
              <button
                className="button button-subtle"
                onClick={() => void duplicate()}
                disabled={busy || !selected}
              >
                <Icon name="layers" size={15} />
                Duplicate
              </button>
            </>
          )}
          <button
            className="button button-subtle"
            onClick={() => void submitValidate()}
            disabled={busy || !body.trim()}
          >
            Validate
          </button>
          {dirty && <span className="muted">Unsaved changes</span>}
        </div>
      </section>
    </div>
  );
}

function messageFrom(error: unknown): string {
  return error instanceof Error ? error.message : "Template request failed.";
}
