import { forwardRef, useSyncExternalStore, type ForwardRefExoticComponent, type RefAttributes, type SVGProps } from "react";
import type { LucideIcon } from "lucide-react";

/** `solid`: filled in, whatever the style: Play, a starred message. */
type IconProps = Omit<SVGProps<SVGSVGElement>, "ref"> & { solid?: boolean; size?: number };
export type IconType = ForwardRefExoticComponent<IconProps & RefAttributes<SVGSVGElement>>;
export type Shapes = Record<string, string[]>;

// The style in use, one per window. None: Lucide, Aru's own look.
let shapes: Shapes | null = null;
const subs = new Set<() => void>();
const inUse = () => shapes;
const subscribe = (f: () => void) => {
  subs.add(f);
  return () => void subs.delete(f);
};

export function showShapes(next: Shapes | null) {
  if (next === shapes) return;
  shapes = next;
  subs.forEach((f) => f());
}

/** One icon drawn from a style's shapes. */
export const ShapeIcon = forwardRef<SVGSVGElement, IconProps & { shapes: Shapes; name: string }>(function ShapeIcon({ shapes: all, name, solid, size = 24, ...rest }, ref) {
  const named = "aria-label" in rest || "role" in rest;
  return (
    <svg ref={ref} xmlns="http://www.w3.org/2000/svg" width={size} height={size} viewBox="0 0 256 256" fill="currentColor" aria-hidden={named ? undefined : true} {...rest}>
      {((solid && all[`${name}+`]) || all[name] || []).map((d) => (
        <path key={d} d={d} />
      ))}
    </svg>
  );
});

/** An icon that follows the style picked in Settings. */
export function styled(name: string, Own: LucideIcon): IconType {
  const Styled = forwardRef<SVGSVGElement, IconProps>(function Styled({ solid, ...rest }, ref) {
    const now = useSyncExternalStore(subscribe, inUse, inUse);
    // In Aru's own look, `solid` is only a colour: the CSS fills the outline.
    if (!now?.[name]) return <Own ref={ref} {...rest} />;
    return <ShapeIcon ref={ref} shapes={now} name={name} solid={solid} {...rest} />;
  });
  Styled.displayName = name;
  return Styled;
}
