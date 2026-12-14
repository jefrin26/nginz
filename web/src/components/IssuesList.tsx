import type { IssueDto } from "../bindings/IssueDto";
import { Icon } from "./Icon";

export function IssuesList({ issues }: { issues: IssueDto[] }) {
  if (issues.length === 0) {
    return (
      <div className="empty-state empty-state-compact">
        <span className="empty-icon"><Icon name="check" size={20} /></span>
        <strong>All clear</strong>
        <span className="muted">No containers were rejected during discovery.</span>
      </div>
    );
  }

  return (
    <ul className="issues">
      {issues.map((issue) => (
        <li key={`${issue.container}-${issue.code}`}>
          <span className="issue-icon"><Icon name="alert" size={16} /></span>
          <div className="issue-body">
            <div className="issue-title">
              <strong>{issue.container}</strong>
              <span className="badge badge-error">{issue.code}</span>
            </div>
            <span className="muted">{issue.message}</span>
          </div>
        </li>
      ))}
    </ul>
  );
}
