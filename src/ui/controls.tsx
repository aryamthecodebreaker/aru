import { Loader2 } from "lucide-react";
import type { ReactNode } from "react";

export function Switch({ on, onChange, label }: { on: boolean; onChange: (v: boolean) => void; label: string }) {
  return <button type="button" role="switch" aria-checked={on} aria-label={label} className="switch" onClick={() => onChange(!on)} />;
}

export function Seg<T extends string | number>({
  value,
  options,
  onChange,
  label,
}: {
  value: T;
  options: { value: T; label: ReactNode }[];
  onChange: (v: T) => void;
  label: string;
}) {
  return (
    <div className="seg" role="group" aria-label={label}>
      {options.map((o) => (
        <button key={String(o.value)} type="button" aria-pressed={o.value === value} onClick={() => onChange(o.value)}>
          {o.label}
        </button>
      ))}
    </div>
  );
}

/** Segmented LED bar. `value` 0..100; turns red past `hot`. */
export function Meter({ value, segments = 20, hot = 90, label }: { value: number; segments?: number; hot?: number; label: string }) {
  const lit = Math.round((Math.max(0, Math.min(100, value)) / 100) * segments);
  return (
    <div className="meter" role="meter" aria-label={label} aria-valuenow={Math.round(value)} aria-valuemin={0} aria-valuemax={100}>
      {Array.from({ length: segments }, (_, i) => (
        <i key={i} className={i < lit ? (value >= hot ? "hot" : "lit") : ""} />
      ))}
    </div>
  );
}

export function Range({
  value,
  onChange,
  onCommit,
  label,
  min = 0,
  max = 100,
  step = 1,
}: {
  value: number;
  onChange: (v: number) => void;
  onCommit?: (v: number) => void;
  label: string;
  min?: number;
  max?: number;
  /** How far one arrow key press goes. */
  step?: number;
}) {
  const fill = `${((value - min) / (max - min)) * 100}%`;
  return (
    <input
      type="range"
      aria-label={label}
      min={min}
      max={max}
      step={step}
      value={value}
      style={{ ["--fill" as string]: fill }}
      onChange={(e) => onChange(Number(e.target.value))}
      onPointerUp={(e) => onCommit?.(Number((e.target as HTMLInputElement).value))}
      onKeyUp={(e) => onCommit?.(Number((e.target as HTMLInputElement).value))}
    />
  );
}

export function Spinner({ size = 16 }: { size?: number }) {
  return <Loader2 className="spin" width={size} height={size} aria-label="Loading" />;
}

export function Notice({ children, info }: { children: ReactNode; info?: boolean }) {
  return (
    <div className={`notice ${info ? "info" : ""}`} role={info ? "status" : "alert"}>
      {children}
    </div>
  );
}
