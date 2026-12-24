import { useEffect, useState } from "react";
import { Icon } from "../components/Icon";
import { PageHeader } from "../components/PageHeader";
import { useConfigViewModel } from "../viewmodels/useConfigViewModel";
import { useTemplatesViewModel } from "../viewmodels/useTemplatesViewModel";

export function ConfigPage() {
  const { config, isLoading, refetch } = useConfigViewModel();
  const { templates } = useTemplatesViewModel();
  const activeTemplate = templates?.templates.find((item) => item.id === templates.active);
  const [copied, setCopied] = useState(false);
  const lines = (config?.content ?? "").split("\n");

  useEffect(() => {
    if (!copied) return;
    const timer = window.setTimeout(() => setCopied(false), 1800);
    return () => window.clearTimeout(timer);
  }, [copied]);

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(config?.content ?? "");
      setCopied(true);
    } catch {
      // Clipboard access may be unavailable over plain HTTP.
    }
  };

  return (
    <div className="stack">
      <PageHeader
        eyebrow="Nginx data plane"
        title="Configuration"
        description="The exact configuration currently being served by nginx."
        aside={
          <div className="header-actions">
            {activeTemplate && <span className="hash-pill mono">template: {activeTemplate.name}</span>}
            <span className="hash-pill mono">{config?.hash?.slice(0, 12) ?? "no hash"}</span>
            <button className="button button-subtle" onClick={() => void copy()} disabled={!config?.content}>
              <Icon name={copied ? "check" : "copy"} size={15} />
              {copied ? "Copied" : "Copy"}
            </button>
            <button className="button" onClick={() => void refetch()}>
              <Icon name="refresh" size={15} />
              Refresh
            </button>
          </div>
        }
      />

      <section className="panel">
        <div className="panel-head">
          <div>
            <span className="eyebrow">Active snapshot</span>
            <h2>Generated nginx configuration</h2>
            <p>Regenerated whenever container labels or routes change.</p>
          </div>
          <span className="panel-tag mono">{lines.length} lines</span>
        </div>
        {isLoading ? (
          <p className="muted">Loading configuration…</p>
        ) : config?.content ? (
          <div className="code-block">
            {lines.map((line, index) => (
              <div className="code-line" key={index}>
                <span className="line-number">{index + 1}</span>
                <code>{line || " "}</code>
              </div>
            ))}
          </div>
        ) : (
          <div className="empty-state">
            <span className="empty-icon"><Icon name="layers" size={26} /></span>
            <strong>No configuration applied yet</strong>
            <span className="muted">Reconcile once to generate the nginx snapshot.</span>
          </div>
        )}
      </section>
    </div>
  );
}
