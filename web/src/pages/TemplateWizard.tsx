import { useMemo, useState } from "react";
import type { TemplateSpec } from "../bindings/TemplateSpec";
import { api } from "../api/client";

type Props = {
  create: (input: { name: string; spec: TemplateSpec }) => Promise<{ id: string; name: string }>;
  onCreated: (id: string) => void;
  onCancel: () => void;
};

const steps = [
  "Basics",
  "Upstreams",
  "Virtual hosts",
  "Locations",
  "Security",
  "Performance",
  "Review & create",
];

function defaultSpec(): TemplateSpec {
  return {
    version: 1,
    basics: {
      preset: "reverse_proxy",
      include_dynamic_routes: true,
      dynamic_listen_port: 8080,
      client_max_body_size: "16m",
      keepalive_timeout: 65,
      sendfile: true,
      tcp_nopush: true,
      server_tokens: false,
      gzip: true,
      gzip_level: 6,
    },
    upstreams: [],
    servers: [],
    security: { rate_limit_zones: [], conn_limit_zones: [], allow: [], deny: [], headers: [] },
    performance: {
      cache_zones: [],
      gzip_types: ["text/plain", "text/css", "application/json", "application/javascript", "text/xml"],
      log_formats: [],
      access_log_format: null,
      maps: [],
      geos: [],
    },
    advanced: { resolver: null, raw_http_snippets: [] },
  };
}

export function TemplateWizard({ create, onCreated, onCancel }: Props) {
  const [step, setStep] = useState(0);
  const [name, setName] = useState("Enterprise config");
  const [spec, setSpec] = useState<TemplateSpec>(() => defaultSpec());
  const [preview, setPreview] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  const updateBasics = (patch: Partial<TemplateSpec["basics"]>) =>
    setSpec((current) => ({ ...current, basics: { ...current.basics, ...patch } }));

  const canNext = useMemo(() => {
    if (step === 0) return name.trim().length > 0;
    if (step === 2) return !spec.basics.include_dynamic_routes || spec.servers.length > 0;
    return true;
  }, [name, spec, step]);

  const next = () => {
    if (!canNext) {
      setError(step === 2 ? "Add a virtual host or enable dynamic routes." : "Complete this step first.");
      return;
    }
    setError("");
    setStep((current) => Math.min(current + 1, steps.length - 1));
  };

  const getPreview = async () => {
    setBusy(true);
    setError("");
    try {
      const result = await api.previewTemplate(spec);
      setPreview(result.body);
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Preview failed.");
    } finally {
      setBusy(false);
    }
  };

  const submit = async () => {
    setBusy(true);
    setError("");
    try {
      const result = await create({ name: name.trim(), spec });
      onCreated(result.id);
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not create config.");
    } finally {
      setBusy(false);
    }
  };

  return (
    <section className="panel wizard">
      <div className="panel-head">
        <div>
          <span className="eyebrow">GUI configuration builder</span>
          <h2>{steps[step]}</h2>
          <p>Build an enterprise-ready nginx configuration progressively. Advanced controls stay in the relevant step.</p>
        </div>
        <button className="button button-subtle" onClick={onCancel}>Back to templates</button>
      </div>

      <div className="wizard-steps" aria-label="Configuration steps">
        {steps.map((label, index) => (
          <button
            key={label}
            className={`wizard-step ${index === step ? "active" : ""} ${index < step ? "complete" : ""}`}
            onClick={() => index <= step && setStep(index)}
          >
            <span>{index + 1}</span>{label}
          </button>
        ))}
      </div>

      <div className="wizard-content">
        {step === 0 && (
          <>
            <label className="form-field">
              <span>Configuration name</span>
              <input className="form-input" value={name} onChange={(event) => setName(event.target.value)} />
            </label>
            <div className="wizard-cards">
              {[
                ["reverse_proxy", "Reverse proxy", "Dynamic routes, safe proxy defaults and gzip."],
                ["api_gateway", "API gateway", "Proxy-ready defaults for APIs and long-lived requests."],
                ["static_site", "Static site", "Static files with an optional proxy layer."],
                ["blank", "Blank", "Start with only the controls you choose."],
              ].map(([id, title, description]) => (
                <button
                  key={id}
                  className={`wizard-card ${spec.basics.preset === id ? "selected" : ""}`}
                  onClick={() => updateBasics({ preset: id })}
                >
                  <strong>{title}</strong><span>{description}</span>
                </button>
              ))}
            </div>
            <label className="toggle-row">
              <input
                type="checkbox"
                checked={spec.basics.include_dynamic_routes}
                onChange={(event) => updateBasics({ include_dynamic_routes: event.target.checked })}
              />
              <span><strong>Keep discovered container routes</strong><small>Include the existing {"{{ dispatch }}"} routing map and console integration.</small></span>
            </label>
            <div className="form-grid">
              <label className="form-field"><span>Dynamic listen port</span><input className="form-input" type="number" value={spec.basics.dynamic_listen_port} onChange={(event) => updateBasics({ dynamic_listen_port: Number(event.target.value) })} /></label>
              <label className="form-field"><span>Client max body size</span><input className="form-input" value={spec.basics.client_max_body_size} onChange={(event) => updateBasics({ client_max_body_size: event.target.value })} /></label>
              <label className="form-field"><span>Keepalive timeout (seconds)</span><input className="form-input" type="number" value={spec.basics.keepalive_timeout} onChange={(event) => updateBasics({ keepalive_timeout: Number(event.target.value) })} /></label>
              <label className="toggle-row"><input type="checkbox" checked={spec.basics.gzip} onChange={(event) => updateBasics({ gzip: event.target.checked })} /><span><strong>Enable gzip</strong><small>Compress common text responses.</small></span></label>
            </div>
          </>
        )}
        {step === 1 && (
          <>
            <div className="wizard-callout">Define reusable upstream pools once, then select them from any location. Dynamic discovered routes do not need to be repeated here.</div>
            <button className="button button-subtle" onClick={() => setSpec((current) => ({ ...current, upstreams: [...current.upstreams, { name: `app_pool_${current.upstreams.length + 1}`, algorithm: "round_robin", hash_key: null, keepalive: 32, resolver: null, servers: [{ address: "app:8080", weight: 1, max_fails: 1, fail_timeout: "10s", backup: false, down: false }] }] }))}>+ Add upstream pool</button>
            {spec.upstreams.map((upstream, index) => (
              <div className="wizard-card wizard-card-wide" key={`${upstream.name}-${index}`}>
                <div className="form-grid">
                  <label className="form-field"><span>Pool name</span><input className="form-input" value={upstream.name} onChange={(event) => setSpec((current) => ({ ...current, upstreams: current.upstreams.map((item, i) => i === index ? { ...item, name: event.target.value } : item) }))} /></label>
                  <label className="form-field"><span>Load balancing</span><select className="form-select" value={upstream.algorithm} onChange={(event) => setSpec((current) => ({ ...current, upstreams: current.upstreams.map((item, i) => i === index ? { ...item, algorithm: event.target.value } : item) }))}><option value="round_robin">Round robin</option><option value="least_conn">Least connections</option><option value="ip_hash">IP hash</option><option value="hash">Consistent hash</option></select></label>
                  <label className="form-field"><span>Servers (host:port)</span><input className="form-input" value={upstream.servers.map((server) => server.address).join(", ")} onChange={(event) => setSpec((current) => ({ ...current, upstreams: current.upstreams.map((item, i) => i === index ? { ...item, servers: event.target.value.split(",").map((address) => ({ address: address.trim(), weight: 1, max_fails: 1, fail_timeout: "10s", backup: false, down: false })) } : item) }))} /></label>
                </div>
              </div>
            ))}
          </>
        )}
        {step === 2 && (
          <>
            <div className="wizard-callout">Virtual hosts define domains, ports and TLS. Locations are added in the next step.</div>
            <button className="button button-subtle" onClick={() => setSpec((current) => ({ ...current, servers: [...current.servers, { name: `site_${current.servers.length + 1}`, listen_ports: [443], server_names: ["example.com"], http2: true, default_server: false, client_max_body_size: null, access_log: null, error_log: null, tls: null, locations: [] }] }))}>+ Add virtual host</button>
            {spec.servers.map((server, index) => (
              <div className="wizard-card wizard-card-wide" key={`${server.name}-${index}`}>
                <div className="form-grid">
                  <label className="form-field"><span>Virtual host name</span><input className="form-input" value={server.name} onChange={(event) => setSpec((current) => ({ ...current, servers: current.servers.map((item, i) => i === index ? { ...item, name: event.target.value } : item) }))} /></label>
                  <label className="form-field"><span>Listen ports</span><input className="form-input" value={server.listen_ports.join(", ")} onChange={(event) => setSpec((current) => ({ ...current, servers: current.servers.map((item, i) => i === index ? { ...item, listen_ports: event.target.value.split(",").map(Number) } : item) }))} /></label>
                  <label className="form-field"><span>Server names</span><input className="form-input" value={server.server_names.join(", ")} onChange={(event) => setSpec((current) => ({ ...current, servers: current.servers.map((item, i) => i === index ? { ...item, server_names: event.target.value.split(",").map((value) => value.trim()) } : item) }))} /></label>
                </div>
                <label className="toggle-row"><input type="checkbox" checked={server.http2} onChange={(event) => setSpec((current) => ({ ...current, servers: current.servers.map((item, i) => i === index ? { ...item, http2: event.target.checked } : item) }))} /><span><strong>HTTP/2</strong><small>Enable HTTP/2 on TLS listeners.</small></span></label>
              </div>
            ))}
          </>
        )}
        {step === 3 && (
          <>
            <div className="wizard-callout">Locations connect URL paths to upstream pools, static roots, redirects or custom responses.</div>
            {spec.servers.length === 0 ? <p className="muted">Add a virtual host first to configure locations.</p> : spec.servers.map((server, serverIndex) => (
              <div className="wizard-card wizard-card-wide" key={server.name}>
                <strong>{server.name}</strong>
                <button className="button button-subtle" onClick={() => setSpec((current) => ({ ...current, servers: current.servers.map((item, i) => i === serverIndex ? { ...item, locations: [...item.locations, { path: "/", modifier: "prefix", target: { kind: "upstream", upstream: current.upstreams[0]?.name ?? "", proxy_pass: null, root: null, try_files: null, status: null, body_or_url: null, redirect_code: null }, proxy_headers: { host: true, real_ip: true, forwarded: true, upgrade: true }, proxy_connect_timeout: null, proxy_read_timeout: "60s", proxy_send_timeout: null, proxy_buffering: false, proxy_cache: null, proxy_cache_valid: null, websocket: false, limit_req_zone: null, limit_req_burst: null, allow: [], deny: [], auth_basic: null, auth_basic_file: null, auth_request: null, cors: null, headers: [], rewrites: [] }] } : item) }))}>+ Add location</button>
                {server.locations.map((location, locationIndex) => <div className="form-grid" key={`${server.name}-${locationIndex}`}><label className="form-field"><span>Path</span><input className="form-input" value={location.path} onChange={(event) => setSpec((current) => ({ ...current, servers: current.servers.map((item, i) => i === serverIndex ? { ...item, locations: item.locations.map((entry, j) => j === locationIndex ? { ...entry, path: event.target.value } : entry) } : item) }))} /></label><label className="form-field"><span>Target type</span><select className="form-select" value={location.target.kind} onChange={(event) => setSpec((current) => ({ ...current, servers: current.servers.map((item, i) => i === serverIndex ? { ...item, locations: item.locations.map((entry, j) => j === locationIndex ? { ...entry, target: { ...entry.target, kind: event.target.value } } : entry) } : item) }))}><option value="upstream">Upstream pool</option><option value="proxy_pass">Proxy URL</option><option value="static">Static files</option><option value="return">Return response</option><option value="redirect">Redirect</option></select></label>{location.target.kind === "upstream" && <label className="form-field"><span>Upstream</span><select className="form-select" value={location.target.upstream ?? ""} onChange={(event) => setSpec((current) => ({ ...current, servers: current.servers.map((item, i) => i === serverIndex ? { ...item, locations: item.locations.map((entry, j) => j === locationIndex ? { ...entry, target: { ...entry.target, upstream: event.target.value } } : entry) } : item) }))}><option value="">Select upstream</option>{spec.upstreams.map((upstream) => <option key={upstream.name} value={upstream.name}>{upstream.name}</option>)}</select></label>}</div>)}
              </div>
            ))}
          </>
        )}
        {step === 4 && <AdvancedStep title="Security & traffic control" description="Add rate-limit zones, connection limits, ACLs and security headers later without changing your routing model." onAdd={() => setSpec((current) => ({ ...current, security: { ...current.security, rate_limit_zones: [...current.security.rate_limit_zones, { name: `api_limit_${current.security.rate_limit_zones.length + 1}`, rate: "10r/s", key: "$binary_remote_addr" }] } }))} label="+ Add rate limit zone" count={spec.security.rate_limit_zones.length} />}
        {step === 5 && <AdvancedStep title="Performance & observability" description="Tune compression, caching, logging, maps and geo rules. These are optional and safe to add incrementally." onAdd={() => setSpec((current) => ({ ...current, performance: { ...current.performance, cache_zones: [...current.performance.cache_zones, { name: `cache_${current.performance.cache_zones.length + 1}`, path: "/tmp/nginz_cache", max_size: "100m", inactive: "60m" }] } }))} label="+ Add cache zone" count={spec.performance.cache_zones.length} />}
        {step === 6 && (
          <>
            <div className="wizard-callout">Review the major choices, preview the generated template, then create it. You can still edit the generated result in Script mode afterward.</div>
            <div className="review-grid"><div><span>Preset</span><strong>{spec.basics.preset}</strong></div><div><span>Dynamic routes</span><strong>{spec.basics.include_dynamic_routes ? "Included" : "Static only"}</strong></div><div><span>Upstreams</span><strong>{spec.upstreams.length}</strong></div><div><span>Virtual hosts</span><strong>{spec.servers.length}</strong></div><div><span>Cache zones</span><strong>{spec.performance.cache_zones.length}</strong></div></div>
            <div className="template-actions"><button className="button button-subtle" onClick={() => void getPreview()} disabled={busy}>Preview generated config</button><button className="button" onClick={() => void submit()} disabled={busy || !canNext}>Create config</button></div>
            {preview && <pre className="wizard-preview mono">{preview}</pre>}
          </>
        )}
      </div>
      {error && <div className="banner banner-error">{error}</div>}
      {step < steps.length - 1 && <div className="wizard-footer"><button className="button button-subtle" onClick={() => setStep((current) => Math.max(current - 1, 0))} disabled={step === 0}>Back</button><button className="button" onClick={next}>Next</button></div>}
      {step === steps.length - 1 && <div className="wizard-footer"><button className="button button-subtle" onClick={() => setStep((current) => current - 1)}>Back</button></div>}
    </section>
  );
}

function AdvancedStep({ title, description, onAdd, label, count }: { title: string; description: string; onAdd: () => void; label: string; count: number }) {
  return <><div className="wizard-callout"><strong>{title}</strong><span>{description}</span></div><button className="button button-subtle" onClick={onAdd}>{label}</button><p className="muted">{count} configured · Expandable enterprise controls can be added without cluttering the core flow.</p></>;
}
