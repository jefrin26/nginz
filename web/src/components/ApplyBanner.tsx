import type { ApplyStatusDto } from "../bindings/ApplyStatusDto";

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

  return (
    <div className={`banner banner-${tone}`}>
      <span className="dot" />
      <span className="banner-text">{text}</span>
      {stale && <span className="badge badge-warn">stale</span>}
      <span className={`badge ${live ? "badge-ok" : "badge-warn"}`}>{live ? "live" : "polling"}</span>
    </div>
  );
}
