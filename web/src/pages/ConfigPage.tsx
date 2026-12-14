import { useConfigViewModel } from "../viewmodels/useConfigViewModel";

export function ConfigPage() {
  const { config, isLoading, refetch } = useConfigViewModel();

  return (
    <div className="stack">
      <section className="page-heading">
        <div>
          <span className="eyebrow">Nginx data plane</span>
          <h1>Configuration</h1>
          <p>Inspect the exact configuration currently being served by nginx.</p>
        </div>
      </section>
      <section className="panel">
        <div className="panel-head">
          <div>
            <span className="eyebrow">Active snapshot</span>
            <h2>Generated nginx configuration</h2>
          </div>
          <div className="row">
            <span className="hash-pill mono">{config?.hash?.slice(0, 12) ?? "no hash"}</span>
            <button className="button" onClick={() => void refetch()}>Refresh</button>
          </div>
        </div>
        {isLoading ? <p className="muted">Loading…</p> : <pre className="code">{config?.content || "No configuration has been applied yet."}</pre>}
      </section>
    </div>
  );
}
