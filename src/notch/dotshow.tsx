import { useEffect, useMemo, useState } from "react";
import { columns } from "../lib/ledfont";
import { Led } from "../ui/Led";
import { dotSays, dotSteps, type Mood } from "./dot";
import { SPEEDS, type DotLook } from "./dotlook";

const width = (text: string) => columns(text).length;

/** One visit from Dot: it walks in, does its thing and holds still. */
export function DotShow({ mood, look, dot, still, className }: { mood: Mood; look: DotLook; dot: number; still?: boolean; className?: string }) {
  const held = still || matchMedia("(prefers-reduced-motion: reduce)").matches;
  const steps = useMemo(() => dotSteps(mood, width, held, look), [mood, held, look]);
  const [n, setN] = useState(0);
  const last = steps.length - 1;
  useEffect(() => {
    if (n >= last) return;
    const id = window.setTimeout(() => setN(n + 1), SPEEDS[look.speed]);
    return () => window.clearTimeout(id);
  }, [n, last, look.speed]);
  // A redrawn pet keeps its letters, so the drawing itself has to redraw the sign.
  return (
    <Led
      key={look.own.join()}
      text={steps[Math.min(n, last)]}
      dot={dot}
      align="center"
      color={look.color && look.color !== "rainbow" ? look.color : undefined}
      effect={look.color === "rainbow" ? "rainbow" : "static"}
      className={className}
      frozen
      label={dotSays(mood, look)}
    />
  );
}
