import type { CorsSpec } from "../bindings/CorsSpec";
import type { HeaderSpec } from "../bindings/HeaderSpec";
import type { RewriteSpec } from "../bindings/RewriteSpec";
import type { RouteTemplateSpec } from "../bindings/RouteTemplateSpec";
import type { UpstreamServerSpec } from "../bindings/UpstreamServerSpec";
import { Icon } from "../components/Icon";

type Props = {
  spec: RouteTemplateSpec;
  onChange: (next: RouteTemplateSpec) => void;
};

const targetKinds = [
  ["upstream", "Discovered upstream", "Proxy to {{ upstream_name }} from the container's labels."],
  ["proxy_pass", "Fixed URL", "Proxy to an explicit http:// or https:// address."],
  ["static", "Static files", "Serve files from an absolute path inside nginx."],
  ["return", "Return response", "Reply with a status code and short text body."],
  ["redirect", "Redirect", "Send a 301/302/307/308 redirect to a URL."],
] as const;

const algorithms = [
  ["round_robin", "Round robin"],
  ["least_conn", "Least connections"],
  ["ip_hash", "IP hash"],
  ["hash", "Hash (custom key)"],
] as const;

function patch<T extends object>(base: T, change: Partial<T>): T {
  return { ...base, ...change };
}

function Field({
  label,
  hint,
  children,
}: {
  label: string;
  hint?: string;
  children: React.ReactNode;
}) {
  return (
    <label className="gui-field">
      <span className="gui-label">{label}</span>
      {children}
      {hint && <small className="gui-hint">{hint}</small>}
    </label>
  );
}

function Toggle({
  label,
  hint,
  checked,
  onChange,
}: {
  label: string;
  hint?: string;
  checked: boolean;
  onChange: (value: boolean) => void;
}) {
  return (
    <label className="toggle-row">
      <input type="checkbox" checked={checked} onChange={(event) => onChange(event.target.checked)} />
      <span>
        <strong>{label}</strong>
        {hint && <small>{hint}</small>}
      </span>
    </label>
  );
}

function Section({
  title,
  description,
  children,
}: {
  title: string;
  description: string;
  children: React.ReactNode;
}) {
  return (
    <section className="gui-section">
      <div className="gui-section-head">
        <h3>{title}</h3>
        <p>{description}</p>
      </div>
      <div className="gui-section-body">{children}</div>
    </section>
  );
}

function ServerRow({
  value,
  onChange,
  onRemove,
}: {
  value: UpstreamServerSpec;
  onChange: (next: UpstreamServerSpec) => void;
  onRemove: () => void;
}) {
  return (
    <div className="gui-list-row">
      <Field label="Address">
        <input
          className="form-input mono"
          value={value.address}
          placeholder="app:8080"
          onChange={(event) => onChange(patch(value, { address: event.target.value }))}
        />
      </Field>
      <Field label="Weight">
        <input
          className="form-input"
          type="number"
          min={1}
          value={value.weight}
          onChange={(event) => onChange(patch(value, { weight: Number(event.target.value) || 1 }))}
        />
      </Field>
      <Field label="Max fails">
        <input
          className="form-input"
          type="number"
          min={1}
          value={value.max_fails}
          onChange={(event) => onChange(patch(value, { max_fails: Number(event.target.value) || 1 }))}
        />
      </Field>
      <Field label="Fail timeout">
        <input
          className="form-input mono"
          value={value.fail_timeout}
          placeholder="10s"
          onChange={(event) => onChange(patch(value, { fail_timeout: event.target.value }))}
        />
      </Field>
      <div className="gui-row-actions">
        <label className="gui-check"><input type="checkbox" checked={value.backup} onChange={(e) => onChange(patch(value, { backup: e.target.checked }))} /> backup</label>
        <label className="gui-check"><input type="checkbox" checked={value.down} onChange={(e) => onChange(patch(value, { down: e.target.checked }))} /> down</label>
        <button className="icon-button" type="button" onClick={onRemove} aria-label="Remove upstream server" title="Remove upstream server">
          <Icon name="trash" size={15} />
        </button>
      </div>
    </div>
  );
}

/** Structured per-route nginx config builder backed by `RouteTemplateSpec`. */
export function RouteTemplateForm({ spec, onChange }: Props) {
  const set = <K extends keyof RouteTemplateSpec>(key: K, value: RouteTemplateSpec[K]) =>
    onChange(patch(spec, { [key]: value }));

  const target = spec.target;
  const upstream = spec.upstream;
  const headers = spec.proxy_headers;
  const cors = spec.cors;

  const updateTarget = (change: Partial<typeof target>) => set("target", patch(target, change));
  const updateUpstream = (change: Partial<typeof upstream>) => set("upstream", patch(upstream, change));
  const updateHeaders = (change: Partial<typeof headers>) => set("proxy_headers", patch(headers, change));
  const updateCors = (change: Partial<CorsSpec>) => set("cors", cors ? patch(cors, change) : cors);

  return (
    <div className="gui-maker">
      <Section
        title="Target"
        description="Where requests for this route go."
      >
        <div className="gui-cards">
          {targetKinds.map(([kind, title, desc]) => (
            <button
              key={kind}
              type="button"
              className={`gui-card ${target.kind === kind ? "selected" : ""}`}
              onClick={() => updateTarget({ kind })}
            >
              <strong>{title}</strong>
              <span>{desc}</span>
            </button>
          ))}
        </div>
        <div className="form-grid">
          {target.kind === "proxy_pass" && (
            <Field label="Proxy URL" hint="Must start with http:// or https://">
              <input
                className="form-input mono"
                value={target.proxy_pass ?? ""}
                placeholder="http://backend:8080"
                onChange={(event) => updateTarget({ proxy_pass: event.target.value })}
              />
            </Field>
          )}
          {target.kind === "static" && (
            <Field label="Root path" hint="Absolute path without '..'">
              <input
                className="form-input mono"
                value={target.root ?? ""}
                placeholder="/usr/share/nginx/html"
                onChange={(event) => updateTarget({ root: event.target.value })}
              />
            </Field>
          )}
          {target.kind === "return" && (
            <>
              <Field label="Status code">
                <input
                  className="form-input"
                  type="number"
                  min={200}
                  max={599}
                  value={target.status ?? 404}
                  onChange={(event) => updateTarget({ status: Number(event.target.value) || 404 })}
                />
              </Field>
              <Field label="Response text">
                <input
                  className="form-input mono"
                  value={target.body_or_url ?? ""}
                  placeholder="Not found"
                  onChange={(event) => updateTarget({ body_or_url: event.target.value })}
                />
              </Field>
            </>
          )}
          {target.kind === "redirect" && (
            <>
              <Field label="Redirect code">
                <select
                  className="form-select"
                  value={target.redirect_code ?? 301}
                  onChange={(event) => updateTarget({ redirect_code: Number(event.target.value) })}
                >
                  {[301, 302, 307, 308].map((code) => <option key={code} value={code}>{code}</option>)}
                </select>
              </Field>
              <Field label="Destination URL">
                <input
                  className="form-input mono"
                  value={target.body_or_url ?? ""}
                  placeholder="https://example.com/"
                  onChange={(event) => updateTarget({ body_or_url: event.target.value })}
                />
              </Field>
            </>
          )}
        </div>
      </Section>

      <Section
        title="Custom upstream"
        description="Leave servers empty to use the upstream discovered from the container's labels."
      >
        <div className="form-grid">
          <Field label="Load balancing">
            <select
              className="form-select"
              value={upstream.algorithm || "round_robin"}
              onChange={(event) => updateUpstream({ algorithm: event.target.value })}
            >
              {algorithms.map(([value, label]) => <option key={value} value={value}>{label}</option>)}
            </select>
          </Field>
          {upstream.algorithm === "hash" && (
            <Field label="Hash key" hint="nginx variable, e.g. $remote_addr">
              <input
                className="form-input mono"
                value={upstream.hash_key ?? ""}
                placeholder="$remote_addr"
                onChange={(event) => updateUpstream({ hash_key: event.target.value })}
              />
            </Field>
          )}
          <Field label="Keepalive connections">
            <input
              className="form-input"
              type="number"
              min={0}
              value={upstream.keepalive}
              onChange={(event) => updateUpstream({ keepalive: Number(event.target.value) || 0 })}
            />
          </Field>
        </div>
        <div className="gui-list">
          {upstream.servers.map((server, index) => (
            <ServerRow
              key={index}
              value={server}
              onChange={(next) =>
                updateUpstream({ servers: upstream.servers.map((item, i) => (i === index ? next : item)) })
              }
              onRemove={() =>
                updateUpstream({ servers: upstream.servers.filter((_, i) => i !== index) })
              }
            />
          ))}
        </div>
        <button
          type="button"
          className="button button-subtle"
          onClick={() => updateUpstream({ servers: [...upstream.servers, {
            address: "", weight: 1, max_fails: 1, fail_timeout: "10s", backup: false, down: false,
          }] })}
        >
          <Icon name="plus" size={14} /> Add upstream server
        </button>
      </Section>

      <Section title="Proxy behaviour" description="Headers, timeouts, buffering, caching and body limits.">
        <div className="gui-check-grid">
          <Toggle label="Host header" checked={headers.host} onChange={(v) => updateHeaders({ host: v })} />
          <Toggle label="X-Real-IP" checked={headers.real_ip} onChange={(v) => updateHeaders({ real_ip: v })} />
          <Toggle label="Forwarded headers" checked={headers.forwarded} onChange={(v) => updateHeaders({ forwarded: v })} />
          <Toggle label="Upgrade headers" checked={headers.upgrade} onChange={(v) => updateHeaders({ upgrade: v })} />
          <Toggle label="WebSocket support" checked={spec.websocket} onChange={(v) => set("websocket", v)} />
          <Toggle label="Proxy buffering" checked={spec.proxy_buffering} onChange={(v) => set("proxy_buffering", v)} />
        </div>
        <div className="form-grid">
          <Field label="Connect timeout" hint="e.g. 5s">
            <input className="form-input mono" value={spec.proxy_connect_timeout ?? ""} placeholder="5s"
              onChange={(event) => set("proxy_connect_timeout", event.target.value || null)} />
          </Field>
          <Field label="Read timeout" hint="e.g. 60s">
            <input className="form-input mono" value={spec.proxy_read_timeout ?? ""} placeholder="60s"
              onChange={(event) => set("proxy_read_timeout", event.target.value || null)} />
          </Field>
          <Field label="Send timeout" hint="e.g. 60s">
            <input className="form-input mono" value={spec.proxy_send_timeout ?? ""} placeholder="60s"
              onChange={(event) => set("proxy_send_timeout", event.target.value || null)} />
          </Field>
          <Field label="Cache zone" hint="Built-in nginz_cache zone (100m max)">
            <select className="form-select" value={spec.proxy_cache ?? ""}
              onChange={(event) => set("proxy_cache", event.target.value || null)}>
              <option value="">Disabled</option>
              <option value="nginz_cache">nginz_cache</option>
              {spec.proxy_cache && spec.proxy_cache !== "nginz_cache" && (
                <option value={spec.proxy_cache}>{spec.proxy_cache}</option>
              )}
            </select>
          </Field>
          <Field label="Cache validity" hint="e.g. 10m or 200 10m">
            <input className="form-input mono" value={spec.proxy_cache_valid ?? ""} placeholder="10m"
              onChange={(event) => set("proxy_cache_valid", event.target.value || null)} />
          </Field>
          <Field label="Max body size" hint="e.g. 10m">
            <input className="form-input mono" value={spec.client_max_body_size ?? ""} placeholder="10m"
              onChange={(event) => set("client_max_body_size", event.target.value || null)} />
          </Field>
        </div>
      </Section>

      <Section title="Rate limiting" description="Apply a built-in nginx limit_req zone to this route.">
        <div className="form-grid">
          <Field label="Zone name" hint="nginz_per_ip: 10 req/s per client IP">
            <select className="form-select" value={spec.limit_req_zone ?? ""}
              onChange={(event) => set("limit_req_zone", event.target.value || null)}>
              <option value="">Disabled</option>
              <option value="nginz_per_ip">nginz_per_ip</option>
              {spec.limit_req_zone && spec.limit_req_zone !== "nginz_per_ip" && (
                <option value={spec.limit_req_zone}>{spec.limit_req_zone}</option>
              )}
            </select>
          </Field>
          <Field label="Burst">
            <input className="form-input" type="number" min={0} value={spec.limit_req_burst ?? ""} placeholder="10"
              onChange={(event) => set("limit_req_burst", event.target.value ? Number(event.target.value) : null)} />
          </Field>
        </div>
      </Section>

      <Section title="Access & auth" description="IP allow/deny rules and nginx basic or subrequest auth.">
        <div className="form-grid">
          <Field label="Allow CIDRs" hint="One CIDR or address per line">
            <textarea className="form-input mono gui-textarea" rows={3} value={spec.allow.join("\n")}
              onChange={(event) => set("allow", event.target.value.split("\n").map((s) => s.trim()).filter(Boolean))} />
          </Field>
          <Field label="Deny CIDRs" hint="One CIDR or address per line">
            <textarea className="form-input mono gui-textarea" rows={3} value={spec.deny.join("\n")}
              onChange={(event) => set("deny", event.target.value.split("\n").map((s) => s.trim()).filter(Boolean))} />
          </Field>
        </div>
        <div className="form-grid">
          <Field label="Basic auth realm">
            <input className="form-input mono" value={spec.auth_basic ?? ""} placeholder="Restricted"
              onChange={(event) => set("auth_basic", event.target.value || null)} />
          </Field>
          <Field label="Htpasswd file" hint="Filename under /config/auth/">
            <input className="form-input mono" value={spec.auth_basic_file ?? ""} placeholder="users.htpasswd"
              onChange={(event) => set("auth_basic_file", event.target.value || null)} />
          </Field>
          <Field label="Auth request URI" hint="Subrequest endpoint, e.g. /auth">
            <input className="form-input mono" value={spec.auth_request ?? ""} placeholder="/auth"
              onChange={(event) => set("auth_request", event.target.value || null)} />
          </Field>
        </div>
      </Section>

      <Section title="CORS" description="Emit Access-Control-Allow-* headers on every response.">
        <Toggle label="Enable CORS headers" checked={cors !== null}
          onChange={(enabled) => set("cors", enabled ? { allow_origin: "*", allow_methods: "GET, POST, PUT, DELETE, OPTIONS", allow_headers: "Authorization, Content-Type" } : null)} />
        {cors && (
          <div className="form-grid">
            <Field label="Allow origin">
              <input className="form-input mono" value={cors.allow_origin} onChange={(e) => updateCors({ allow_origin: e.target.value })} />
            </Field>
            <Field label="Allow methods">
              <input className="form-input mono" value={cors.allow_methods} onChange={(e) => updateCors({ allow_methods: e.target.value })} />
            </Field>
            <Field label="Allow headers">
              <input className="form-input mono" value={cors.allow_headers} onChange={(e) => updateCors({ allow_headers: e.target.value })} />
            </Field>
          </div>
        )}
      </Section>

      <Section title="Response headers" description="Add custom add_header directives.">
        <div className="gui-list">
          {spec.headers.map((header: HeaderSpec, index) => (
            <div className="gui-list-row" key={index}>
              <Field label="Name">
                <input className="form-input mono" value={header.name} placeholder="X-Frame-Options"
                  onChange={(e) => set("headers", spec.headers.map((h, i) => i === index ? patch(h, { name: e.target.value }) : h))} />
              </Field>
              <Field label="Value">
                <input className="form-input mono" value={header.value} placeholder="DENY"
                  onChange={(e) => set("headers", spec.headers.map((h, i) => i === index ? patch(h, { value: e.target.value }) : h))} />
              </Field>
              <label className="gui-check"><input type="checkbox" checked={header.always}
                onChange={(e) => set("headers", spec.headers.map((h, i) => i === index ? patch(h, { always: e.target.checked }) : h))} /> always</label>
              <button type="button" className="icon-button" aria-label="Remove header" title="Remove header"
                onClick={() => set("headers", spec.headers.filter((_, i) => i !== index))}>
                <Icon name="trash" size={15} />
              </button>
            </div>
          ))}
        </div>
        <button type="button" className="button button-subtle"
          onClick={() => set("headers", [...spec.headers, { name: "", value: "", always: true }])}>
          <Icon name="plus" size={14} /> Add header
        </button>
      </Section>

      <Section title="Rewrites" description="nginx rewrite directives applied in order.">
        <div className="gui-list">
          {spec.rewrites.map((rewrite: RewriteSpec, index) => (
            <div className="gui-list-row" key={index}>
              <Field label="Pattern">
                <input className="form-input mono" value={rewrite.pattern} placeholder="^/old/(.*)$"
                  onChange={(e) => set("rewrites", spec.rewrites.map((r, i) => i === index ? patch(r, { pattern: e.target.value }) : r))} />
              </Field>
              <Field label="Replacement">
                <input className="form-input mono" value={rewrite.replacement} placeholder="/new/$1"
                  onChange={(e) => set("rewrites", spec.rewrites.map((r, i) => i === index ? patch(r, { replacement: e.target.value }) : r))} />
              </Field>
              <Field label="Flag">
                <select className="form-select" value={rewrite.flag ?? ""}
                  onChange={(e) => set("rewrites", spec.rewrites.map((r, i) => i === index ? patch(r, { flag: e.target.value || null }) : r))}>
                  <option value="">none</option>
                  {["last", "break", "redirect", "permanent"].map((flag) => <option key={flag} value={flag}>{flag}</option>)}
                </select>
              </Field>
              <button type="button" className="icon-button" aria-label="Remove rewrite" title="Remove rewrite"
                onClick={() => set("rewrites", spec.rewrites.filter((_, i) => i !== index))}>
                <Icon name="trash" size={15} />
              </button>
            </div>
          ))}
        </div>
        <button type="button" className="button button-subtle"
          onClick={() => set("rewrites", [...spec.rewrites, { pattern: "", replacement: "", flag: "last" }])}>
          <Icon name="plus" size={14} /> Add rewrite
        </button>
      </Section>
    </div>
  );
}
