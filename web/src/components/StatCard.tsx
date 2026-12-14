import { Icon, type IconName } from "./Icon";
import { Sparkline } from "./Sparkline";

export type Accent = "teal" | "blue" | "violet" | "amber";

type Props = {
  label: string;
  value: string;
  hint?: string;
  accent?: Accent;
  icon?: IconName;
  spark?: number[];
  compact?: boolean;
};

export function StatCard({ label, value, hint, accent = "teal", icon, spark, compact = false }: Props) {
  return (
    <div className={`metric-card accent-${accent} ${compact ? "metric-compact" : ""}`}>
      <div className="metric-top">
        {icon && (
          <span className="metric-icon">
            <Icon name={icon} size={17} />
          </span>
        )}
        <span className="metric-label">{label}</span>
      </div>
      <div className="metric-value">{value}</div>
      <div className="metric-foot">
        {hint && <span className="metric-hint">{hint}</span>}
        {spark && spark.length > 1 && (
          <span className="metric-spark">
            <Sparkline values={spark} stroke={`var(--${accent})`} height={30} label={`${label} trend`} />
          </span>
        )}
      </div>
    </div>
  );
}
