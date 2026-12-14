import { useConfigViewModel } from "../viewmodels/useConfigViewModel";

export function ConfigPage() {
  const { config, isLoading, refetch } = useConfigViewModel();

  return (
    <section className="panel">
      <div className="panel-head">
        <h2>Active configuration</h2>
        <div className="row">
          <span className="muted mono">{config?.hash?.slice(0, 12) ?? "no hash"}</span>
          <button className="button" onClick={() => void refetch()}>
            Refresh
          </button>
        </div>
      </div>
      {isLoading ? (
        <p className="muted">Loading…</p>
      ) : (
        <pre className="code">{config?.content || "No configuration has been applied yet."}</pre>
      )}
    </section>
  );
}
