import type { ApplyStatusDto } from "../bindings/ApplyStatusDto";
import { Icon } from "./Icon";
import { LiveBadge } from "./LiveBadge";

type Props = {
  status: ApplyStatusDto | null;
  stale: boolean;
  sourceError: string | null;
  live: boolean;
};

export function ApplyBanner({ status, stale, sourceError, live }: Props) {
  let tone: "ok" | "error" | "pending" = "pending";
  let text = "Waiting for the nginx agent…";

  if (sourceError) {
    tone = "error";
    text = `Discovery error: ${sourceError}`;
  } else if (status?.ok === true) {
    tone = "ok";
    text = `Configuration applied (${status.hash?.slice(0, 8)})`;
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
      {stale && <span className="badge badge-warn">stale</span>}
      <LiveBadge live={live} size="sm" />
    </div>
  );
}
