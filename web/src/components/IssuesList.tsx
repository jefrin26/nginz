import type { IssueDto } from "../bindings/IssueDto";

export function IssuesList({ issues }: { issues: IssueDto[] }) {
  if (issues.length === 0) {
    return <p className="muted">No rejected containers.</p>;
  }

  return (
    <ul className="issues">
      {issues.map((issue) => (
        <li key={`${issue.container}-${issue.code}`}>
          <span className="badge badge-error">{issue.code}</span>
          <strong>{issue.container}</strong>
          <span className="muted">{issue.message}</span>
        </li>
      ))}
    </ul>
  );
}
