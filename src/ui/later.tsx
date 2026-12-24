import { useEffect, useState, type ComponentType } from "react";

/** A part of a window whose code is read the first time it's shown, so
 *  opening the window doesn't wait for parts nobody asked for. `load` reads it
 *  ahead, when the pointer is on its button say. Once read, it draws at once,
 *  with no empty frame in between (which React's lazy() can't promise). */
export function later<P extends object>(get: () => Promise<ComponentType<P>>): ComponentType<P> & { load: () => Promise<void> } {
  let Part: ComponentType<P> | null = null;
  let loading: Promise<void> | null = null;
  const load = () =>
    (loading ??= get().then(
      (C) => void (Part = C),
      (e: unknown) => {
        loading = null; // the next look tries again
        throw e;
      },
    ));
  function Later(props: P) {
    const [, setReady] = useState(Part !== null);
    useEffect(() => {
      // It may have arrived since the draw above.
      if (Part) return setReady(true);
      let here = true;
      load().then(() => here && setReady(true)).catch((e) => console.error(e));
      return () => {
        here = false;
      };
    }, []);
    return Part && <Part {...props} />;
  }
  return Object.assign(Later, { load });
}
