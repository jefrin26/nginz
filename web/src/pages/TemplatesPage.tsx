import { useState } from "react";
import { api } from "../api/client";
import type { TemplateDto } from "../bindings/TemplateDto";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { ErrorNotice } from "../components/ErrorNotice";
import { Icon } from "../components/Icon";
import { PageHeader } from "../components/PageHeader";
import { useNow } from "../hooks/useNow";
import { timeAgo } from "../lib/format";
import { useTemplatesViewModel } from "../viewmodels/useTemplatesViewModel";
import { TemplateEditor } from "./TemplateEditor";

type EditorState = { id: string | null; detail: TemplateDto | null } | null;
type DeleteTarget = { id: string; name: string; routeCount: number } | null;

export function TemplatesPage() {
  const { templates, isLoading, error, refetch, create, save, remove } = useTemplatesViewModel();
  const now = useNow();
  const [editor, setEditor] = useState<EditorState>(null);
  const [editorError, setEditorError] = useState<unknown>(null);
  const [deleteTarget, setDeleteTarget] = useState<DeleteTarget>(null);
  const [deleting, setDeleting] = useState(false);
  const [deleteError, setDeleteError] = useState<unknown>(null);

  const list = templates?.templates ?? [];
  const defaultId = templates?.default_template_id ?? "default";

  const openCreate = () => {
    setEditorError(null);
    setEditor({ id: null, detail: null });
  };

  const openEdit = async (id: string) => {
    setEditorError(null);
    setEditor({ id, detail: null });
    try {
      const detail = await api.template(id);
      setEditor({ id, detail });
    } catch (error) {
      setEditorError(error);
      setEditor(null);
    }
  };

  const confirmDelete = async () => {
    if (!deleteTarget) return;
    setDeleting(true);
    setDeleteError(null);
    try {
      await remove(deleteTarget.id);
      setDeleteTarget(null);
    } catch (error) {
      setDeleteError(error);
      setDeleteTarget(null);
    } finally {
      setDeleting(false);
    }
  };

  const backToList = () => {
    setEditor(null);
    setEditorError(null);
  };

  if (editor) {
    return (
      <TemplateEditor
        key={editor.id ?? "new"}
        initial={editor.detail}
        create={create}
        save={save}
        onSaved={backToList}
        onCancel={backToList}
      />
    );
  }

  return (
    <div className="stack">
      <PageHeader
        eyebrow="Configuration"
        title="Templates"
        description="Per-route nginx configuration fragments. Assign any template to a route from the Routes page."
        aside={
          <button className="button" onClick={openCreate}>
            <Icon name="plus" size={15} /> Create new
          </button>
        }
      />

      <ErrorNotice error={error} title="Templates unavailable" onRetry={() => void refetch()} />
      <ErrorNotice error={editorError} title="Could not load template" onDismiss={() => setEditorError(null)} />
      <ErrorNotice error={deleteError} title="Could not delete template" onDismiss={() => setDeleteError(null)} />

      <section className="panel">
        <div className="panel-head">
          <div>
            <span className="eyebrow">Saved templates</span>
            <h2>All templates</h2>
            <p>Click the edit icon to change a template. Unassigned routes use the default.</p>
          </div>
          <span className="panel-tag"><Icon name="layers" size={15} /> {list.length} saved</span>
        </div>

        {isLoading ? (
          <div className="empty-state"><span className="muted">Loading templates…</span></div>
        ) : list.length === 0 ? (
          <div className="empty-state">
            <span className="empty-icon"><Icon name="layers" size={26} /></span>
            <strong>No templates saved</strong>
            <span className="muted">Create your first template to assign it to a route.</span>
          </div>
        ) : (
          <div className="table-wrap">
            <table className="data-table">
              <thead>
                <tr>
                  <th>Name</th>
                  <th>Editor</th>
                  <th>Routes</th>
                  <th>Lines</th>
                  <th>Updated</th>
                  <th className="table-actions-head">Actions</th>
                </tr>
              </thead>
              <tbody>
                {list.map((template) => {
                  const isDefault = template.id === defaultId;
                  const inUse = template.route_count > 0;
                  return (
                    <tr key={template.id}>
                      <td>
                        <div className="template-name-cell">
                          <strong>{template.name}</strong>
                          <span className="mono muted">{template.id}</span>
                          {isDefault && <span className="badge badge-neutral">default</span>}
                        </div>
                      </td>
                      <td>
                        <span className="badge badge-neutral">
                          <Icon name={template.source === "gui" ? "sliders" : "code"} size={12} />
                          {template.source === "gui" ? "GUI maker" : "Raw nginx"}
                        </span>
                      </td>
                      <td>
                        <span className={inUse ? "ok-text" : "muted"}>{template.route_count}</span>
                      </td>
                      <td className="mono muted">{template.lines}</td>
                      <td className="muted">{timeAgo(template.updated_ms, now)}</td>
                      <td>
                        <div className="row-actions">
                          <button
                            className="icon-button"
                            onClick={() => void openEdit(template.id)}
                            aria-label={`Edit ${template.name}`}
                            title={`Edit ${template.name}`}
                          >
                            <Icon name="edit" size={16} />
                          </button>
                          <button
                            className="icon-button icon-button-danger"
                            disabled={isDefault || inUse}
                            onClick={() => setDeleteTarget({
                              id: template.id,
                              name: template.name,
                              routeCount: template.route_count,
                            })}
                            aria-label={`Delete ${template.name}`}
                            title={
                              isDefault
                                ? "The default template cannot be deleted"
                                : inUse
                                  ? `Assigned to ${template.route_count} route(s); reassign them first`
                                  : `Delete ${template.name}`
                            }
                          >
                            <Icon name="trash" size={16} />
                          </button>
                        </div>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}
      </section>

      <ConfirmDialog
        open={deleteTarget !== null}
        title="Delete template?"
        message={`“${deleteTarget?.name ?? ""}” will be permanently removed. Routes using it will fall back to the default template.`}
        confirmLabel="Delete template"
        destructive
        onCancel={() => setDeleteTarget(null)}
        onConfirm={() => void confirmDelete()}
      />
      {deleting && <span className="sr-only" role="status">Deleting template…</span>}
    </div>
  );
}
