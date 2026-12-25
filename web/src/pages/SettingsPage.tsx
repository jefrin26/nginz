import { useEffect, useState, type FormEvent } from "react";
import type { SettingsDto } from "../bindings/SettingsDto";
import type { UpdateSettingsDto } from "../bindings/UpdateSettingsDto";
import { api } from "../api/client";
import { ErrorNotice } from "../components/ErrorNotice";
import { Icon } from "../components/Icon";
import { PageHeader } from "../components/PageHeader";

type FormState = {
  addresses: string;
  consoleTls: boolean;
  consoleCert: string;
  acmeEmail: string;
  acmeStaging: boolean;
  acmeRenewDays: string;
  acmeDnsProvider: string;
  dnsCredentials: string;
};

const emptyForm: FormState = {
  addresses: "",
  consoleTls: false,
  consoleCert: "",
  acmeEmail: "",
  acmeStaging: false,
  acmeRenewDays: "30",
  acmeDnsProvider: "",
  dnsCredentials: "",
};

function fromSettings(settings: SettingsDto): FormState {
  return {
    addresses: settings.addresses,
    consoleTls: settings.console_tls,
    consoleCert: settings.console_cert ?? "",
    acmeEmail: settings.acme_email ?? "",
    acmeStaging: settings.acme_staging,
    acmeRenewDays: String(settings.acme_renew_days),
    acmeDnsProvider: settings.acme_dns_provider ?? "",
    dnsCredentials: "",
  };
}

export function SettingsPage() {
  const [form, setForm] = useState<FormState>(emptyForm);
  const [saved, setSaved] = useState<SettingsDto | null>(null);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [clearingCredentials, setClearingCredentials] = useState(false);
  const [error, setError] = useState<unknown>(null);
  const [success, setSuccess] = useState(false);

  const load = async () => {
    setLoading(true);
    setError(null);
    try {
      const settings = await api.settings();
      setSaved(settings);
      setForm(fromSettings(settings));
      setClearingCredentials(false);
    } catch (loadError) {
      setError(loadError);
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void load();
  }, []);

  const update = <K extends keyof FormState>(key: K, value: FormState[K]) => {
    setForm((current) => ({ ...current, [key]: value }));
    setSuccess(false);
  };

  const submit = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    setSaving(true);
    setError(null);
    setSuccess(false);
    const renewDays = Number(form.acmeRenewDays);
    if (!Number.isInteger(renewDays) || renewDays < 1 || renewDays > 365) {
      setError(new Error("Renewal interval must be a whole number from 1 to 365 days."));
      setSaving(false);
      return;
    }

    const input: UpdateSettingsDto = {
      addresses: form.addresses,
      console_tls: form.consoleTls,
      console_cert: form.consoleCert.trim() || null,
      acme_email: form.acmeEmail.trim() || null,
      acme_staging: form.acmeStaging,
      acme_renew_days: renewDays,
      acme_dns_provider: form.acmeDnsProvider.trim() || null,
      ...(clearingCredentials
        ? { dns_credentials: "" }
        : form.dnsCredentials
          ? { dns_credentials: form.dnsCredentials }
          : {}),
    };

    try {
      const next = await api.updateSettings(input);
      setSaved(next);
      setForm(fromSettings(next));
      setSuccess(true);
      setClearingCredentials(false);
    } catch (saveError) {
      setError(saveError);
    } finally {
      setSaving(false);
    }
  };

  const credentialsConfigured = saved?.dns_credentials_configured ?? false;

  return (
    <div className="stack">
      <PageHeader
        eyebrow="Deployment configuration"
        title="Settings"
        description="Configure the public edge and certificate automation from the console."
        aside={
          <span className={`badge ${credentialsConfigured ? "badge-ok" : "badge-neutral"}`}>
            <Icon name={credentialsConfigured ? "check" : "shield"} size={12} />
            {credentialsConfigured ? "DNS credentials saved" : "DNS credentials not set"}
          </span>
        }
      />

      <ErrorNotice error={error} title="Settings unavailable" onRetry={() => void load()} />
      {success && (
        <div className="banner banner-ok" role="status">
          <strong>Settings saved.</strong>
          <span>nginz will reconcile routes and certificate intent automatically.</span>
        </div>
      )}

      {loading ? (
        <div className="empty-state"><span className="muted">Loading settings…</span></div>
      ) : (
        <form className="settings-form" onSubmit={(event) => void submit(event)}>
          <section className="panel">
            <div className="panel-head">
              <div>
                <span className="eyebrow">Traffic boundary</span>
                <h2>Deployment addresses</h2>
                <p>Names and IPs served by the edge and allowed for labelled routes.</p>
              </div>
            </div>
            <div className="form-field form-field-first">
              <label htmlFor="addresses">Addresses</label>
              <textarea
                id="addresses"
                className="form-input settings-textarea mono"
                value={form.addresses}
                onChange={(event) => update("addresses", event.target.value)}
                placeholder="*.example.com,203.0.113.10"
                rows={3}
              />
              <span className="gui-hint">
                Comma-separated. Leave empty to allow any route host and keep the console on its direct listener only.
              </span>
            </div>
          </section>

          <section className="panel">
            <div className="panel-head">
              <div>
                <span className="eyebrow">Admin console</span>
                <h2>Console TLS</h2>
                <p>The public listeners are fixed at HTTP :80 and HTTPS :443.</p>
              </div>
            </div>
            <label className="toggle-row">
              <input
                type="checkbox"
                checked={form.consoleTls}
                onChange={(event) => update("consoleTls", event.target.checked)}
              />
              <span>
                <strong>Serve the console over HTTPS</strong>
                <small>Requires an issued certificate for the slug below.</small>
              </span>
            </label>
            <div className="form-field">
              <label htmlFor="console-cert">Certificate slug</label>
              <input
                id="console-cert"
                className="form-input mono"
                value={form.consoleCert}
                onChange={(event) => update("consoleCert", event.target.value)}
                placeholder="console"
              />
              <span className="gui-hint">Use the same slug in a TLS route if the certificate should contain both names.</span>
            </div>
          </section>

          <section className="panel">
            <div className="panel-head">
              <div>
                <span className="eyebrow">Certificate automation</span>
                <h2>ACME / Certbot</h2>
                <p>Exact names use HTTP-01. Wildcards require a preinstalled certbot DNS plugin.</p>
              </div>
            </div>
            <div className="form-grid settings-grid">
              <div className="form-field form-field-first">
                <label htmlFor="acme-email">Account email</label>
                <input
                  id="acme-email"
                  className="form-input"
                  type="email"
                  value={form.acmeEmail}
                  onChange={(event) => update("acmeEmail", event.target.value)}
                  placeholder="admin@example.com"
                />
              </div>
              <div className="form-field form-field-first">
                <label htmlFor="acme-provider">DNS provider</label>
                <input
                  id="acme-provider"
                  className="form-input mono"
                  value={form.acmeDnsProvider}
                  onChange={(event) => update("acmeDnsProvider", event.target.value)}
                  placeholder="cloudflare"
                />
              </div>
              <div className="form-field form-field-first">
                <label htmlFor="acme-renew-days">Renew before expiry (days)</label>
                <input
                  id="acme-renew-days"
                  className="form-input"
                  type="number"
                  min={1}
                  max={365}
                  value={form.acmeRenewDays}
                  onChange={(event) => update("acmeRenewDays", event.target.value)}
                />
              </div>
            </div>
            <label className="toggle-row">
              <input
                type="checkbox"
                checked={form.acmeStaging}
                onChange={(event) => update("acmeStaging", event.target.checked)}
              />
              <span>
                <strong>Use the ACME staging CA</strong>
                <small>Use this while testing to avoid production issuance rate limits.</small>
              </span>
            </label>
            <div className="settings-callout">
              <Icon name="server" size={16} />
              <span>
                The DNS provider plugin must be included when the nginx image is built, for example
                <code>certbot-dns-cloudflare</code>. The page configures the provider but does not install packages.
              </span>
            </div>
          </section>

          <section className="panel">
            <div className="panel-head">
              <div>
                <span className="eyebrow">DNS-01 secret</span>
                <h2>DNS credentials</h2>
                <p>Credentials are stored on the config volume and never returned by the API.</p>
              </div>
              <span className={`badge ${credentialsConfigured ? "badge-ok" : "badge-neutral"}`}>
                {credentialsConfigured ? "Configured" : "Not configured"}
              </span>
            </div>
            <div className="form-field form-field-first">
              <label htmlFor="dns-credentials">Credentials file contents</label>
              <textarea
                id="dns-credentials"
                className="form-input settings-textarea mono"
                value={form.dnsCredentials}
                onChange={(event) => {
                  update("dnsCredentials", event.target.value);
                  setClearingCredentials(false);
                }}
                placeholder={credentialsConfigured ? "Leave blank to keep the saved credentials" : "dns_cloudflare_api_token = …"}
                rows={5}
                spellCheck={false}
              />
              <span className="gui-hint">Entering new contents replaces the saved file. The file is written with mode 0600.</span>
            </div>
            {credentialsConfigured && (
              <label className="toggle-row settings-clear-row">
                <input
                  type="checkbox"
                  checked={clearingCredentials}
                  onChange={(event) => {
                    setClearingCredentials(event.target.checked);
                    if (event.target.checked) update("dnsCredentials", "");
                  }}
                />
                <span>
                  <strong>Clear saved DNS credentials</strong>
                  <small>Wildcard certificate issuance will fail until credentials are entered again.</small>
                </span>
              </label>
            )}
          </section>

          <div className="settings-actions">
            <span className="muted">Changes apply on the next reconciliation.</span>
            <button className="button" type="submit" disabled={saving}>
              <Icon name={saving ? "refresh" : "check"} size={15} className={saving ? "spin" : undefined} />
              {saving ? "Saving…" : "Save settings"}
            </button>
          </div>
        </form>
      )}
    </div>
  );
}
