import { Icon } from "./Icon";
import { messageFrom } from "../api/client";

type Props = {
  error: unknown;
  title?: string;
  fallback?: string;
  onDismiss?: () => void;
  onRetry?: () => void;
};

/** Render API failures explicitly instead of leaving them silently swallowed. */
export function ErrorNotice({ error, title = "Request failed", fallback, onDismiss, onRetry }: Props) {
  if (!error) return null;
  return (
    <div className="notice notice-error" role="alert">
      <span className="notice-icon"><Icon name="alert" size={17} /></span>
      <span className="notice-text">
        <strong>{title}: </strong>
        {messageFrom(error, fallback)}
      </span>
      {onRetry && (
        <button className="button button-subtle" onClick={onRetry}>
          <Icon name="refresh" size={14} />
          Retry
        </button>
      )}
      {onDismiss && (
        <button className="icon-button" onClick={onDismiss} aria-label="Dismiss error" title="Dismiss error">
          <Icon name="close" size={15} />
        </button>
      )}
    </div>
  );
}
