const DAY = 24 * 60;

/** "19:30" -> minutes since midnight. */
export const minutesOf = (hhmm: string): number => {
  const [h, m] = hhmm.split(":").map(Number);
  return h * 60 + (m || 0);
};

/** The switch that comes next, and how many minutes away it is (null when
 *  both times are the same: then nothing ever switches). */
export function nextSwitch(dark: string, light: string, now: number): { to: "dark" | "light"; mins: number } | null {
  if (dark === light) return null;
  const until = (t: string) => (minutesOf(t) - now + DAY) % DAY || DAY;
  return until(dark) < until(light) ? { to: "dark", mins: until(dark) } : { to: "light", mins: until(light) };
}

/** The light part of the day as pieces of a midnight-to-midnight bar, in
 *  percent. Two pieces when it runs past midnight. */
export function lightParts(dark: string, light: string): { left: number; width: number }[] {
  const from = minutesOf(light);
  const to = minutesOf(dark);
  const piece = (a: number, b: number) => ({ left: (a / DAY) * 100, width: ((b - a) / DAY) * 100 });
  return from <= to ? [piece(from, to)] : [piece(0, to), piece(from, DAY)];
}
