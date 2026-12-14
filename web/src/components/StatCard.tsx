type Props = {
  label: string;
  value: string;
  hint?: string;
  accent?: "teal" | "blue" | "violet" | "amber";
};

export function StatCard({ label, value, hint, accent = "teal" }: Props) {
  return (
    <div className={`card card-${accent}`}>
      <span className="card-orb" />
      <span className="card-label">{label}</span>
      <span className="card-value">{value}</span>
      {hint && <span className="card-hint">{hint}</span>}
    </div>
  );
}
