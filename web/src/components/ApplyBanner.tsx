import type { ApplyStatusDto } from "../bindings/ApplyStatusDto";
import type { TelemetryState } from "../viewmodels/TelemetryContext";
import { Icon } from "./Icon";
import { LiveBadge } from "./LiveBadge";

type Props = {
  status: ApplyStatusDto | null;
  stale: boolean;
  sourceError: string | null;
  telemetryState: TelemetryState;
  /** Hash of the desired rendered config; prevents showing a green verdict for an older config. */
  renderHash?: string | null;
};

export function ApplyBanner({ status, stale, sourceError, telemetryState, renderHash }: Props) {
  let tone: "ok" | "error" | "pending" = "pending";
  let text = "Waiting for the nginx agent…";
  const matchesDesired = !renderHash || !status?.hash || status.hash === renderHash;

  if (sourceError) {
    tone = "error";
    text = `Discovery or render error: ${sourceError}`;
  } else if (renderHash && status?.hash && !matchesDesired) {
    tone = "pending";
    text = `Reconciling ${renderHash.slice(0, 8)} — nginx has not confirmed this configuration yet`;
  } else if (status?.ok === true) {
    tone = "ok";
    text = `Configuration applied (${status.hash?.slice(0, 8) ?? "hash unavailable"})`;
  } else if (status?.ok === false) {
    tone = "error";
    const first = status.error?.split("\n")[0];
    text = `nginx rejected the configuration${first ? `: ${first}` : ""}`;
  } else if (status?.hash) {
    tone = "pending";
    text = `Submitted ${status.hash.slice(0, 8)} — awaiting agent confirmation`;
  }

  const icon = tone === "ok" ? "shield" : tone === "error" ? "alert" : "clock";

  return (
    <div className={`notice notice-${tone}`} role="status">
      <span className="notice-icon"><Icon name={icon} size={17} /></span>
      <span className="notice-text">{text}</span>
      {stale && <span className="badge badge-warn">stale discovery</span>}
      <LiveBadge state={telemetryState} size="sm" />
    </div>
  );
}
