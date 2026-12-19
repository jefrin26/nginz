import { useState, type FormEvent } from "react";
import { Icon } from "../components/Icon";
import { useTheme } from "../hooks/useTheme";

type Props = {
  mode: "setup" | "login";
  error?: string | null;
  onSubmit: (username: string, password: string) => Promise<void>;
};

export function AuthScreen({ mode, error, onSubmit }: Props) {
  const [username, setUsername] = useState(mode === "setup" ? "admin" : "");
  const [password, setPassword] = useState("");
  const [confirm, setConfirm] = useState("");
  const [busy, setBusy] = useState(false);
  const [localError, setLocalError] = useState<string | null>(null);
  const { theme, toggle } = useTheme();
  const setup = mode === "setup";

  const submit = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    setLocalError(null);

    if (!username.trim()) {
      setLocalError("Enter a username.");
      return;
    }
    if (!password) {
      setLocalError("Enter a password.");
      return;
    }
    if (setup && password.length < 8) {
      setLocalError("Use at least 8 characters for the admin password.");
      return;
    }
    if (setup && password !== confirm) {
      setLocalError("Passwords do not match.");
      return;
    }

    setBusy(true);
    try {
      await onSubmit(username.trim(), password);
    } catch (cause) {
      setLocalError(cause instanceof Error ? cause.message : "Could not sign in.");
    } finally {
      setBusy(false);
    }
  };

  const message = localError ?? error ?? null;

  return (
    <div className="auth-shell">
      <button
        className="icon-button auth-theme-toggle"
        onClick={toggle}
        aria-label={`Switch to ${theme === "dark" ? "light" : "dark"} mode`}
        title={`Switch to ${theme === "dark" ? "light" : "dark"} mode`}
      >
        <Icon name={theme === "dark" ? "sun" : "moon"} size={18} />
      </button>

      <form className="auth-card" onSubmit={(event) => void submit(event)}>
        <div className="auth-brand">
          <span className="brand-mark">n</span>
          <span className="brand-text">
            <strong>nginz</strong>
            <small>edge control plane</small>
          </span>
        </div>

        <div className="auth-heading">
          <span className={`auth-icon ${setup ? "auth-icon-setup" : ""}`}>
            <Icon name={setup ? "shield" : "settings"} size={20} />
          </span>
          <h1>{setup ? "Set up admin access" : "Welcome back"}</h1>
          <p>
            {setup
              ? "Choose the password for this nginz console. It is stored as a bcrypt hash on the shared config volume."
              : "Sign in to routes, live stats and the running nginx configuration."}
          </p>
        </div>

        <label className="auth-field">
          <span>Username</span>
          <input
            type="text"
            value={username}
            onChange={(event) => {
              setUsername(event.target.value);
              setLocalError(null);
            }}
            autoComplete="username"
            autoFocus
            spellCheck={false}
            placeholder="admin"
          />
        </label>

        <label className="auth-field">
          <span>Password</span>
          <input
            type="password"
            value={password}
            onChange={(event) => {
              setPassword(event.target.value);
              setLocalError(null);
            }}
            autoComplete={setup ? "new-password" : "current-password"}
            placeholder={setup ? "at least 8 characters" : "your password"}
          />
        </label>

        {setup && (
          <label className="auth-field">
            <span>Confirm password</span>
            <input
              type="password"
              value={confirm}
              onChange={(event) => {
                setConfirm(event.target.value);
                setLocalError(null);
              }}
              autoComplete="new-password"
              placeholder="repeat password"
            />
          </label>
        )}

        {message && (
          <div className="auth-error" role="alert">
            <Icon name="alert" size={15} />
            <span>{message}</span>
          </div>
        )}

        <button className="auth-submit" type="submit" disabled={busy}>
          {busy
            ? setup
              ? "Saving…"
              : "Signing in…"
            : setup
              ? "Create admin password"
              : "Sign in"}
        </button>

        <p className="auth-footnote">
          {setup
            ? "The first visitor claims this console. Do the setup from a trusted network."
            : "Password lost? Delete /config/auth/admin.json in the control container and restart it to set up again."}
        </p>
      </form>
    </div>
  );
}
