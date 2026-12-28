// Dot: a tiny creature made of the pill's own lights. It takes a turn between
// the readings, does one small thing that fits the moment, then holds still.
// Pure, so it can be tested; Notch.tsx draws the steps.
import type { Agent, CalEvent, NowPlaying, Stats, Timer, Weather } from "../lib/api";

// Private-use letters in lib/ledfont.ts, so a step is an ordinary line of text.
/** One dark column. */
export const GAP = "\uE000";
export const STAND = "\uE001";
const STEP = "\uE002";
const BLINK = "\uE003";
const CROUCH = "\uE004";
const NAP = "\uE005";
const UMBRELLA = "\uE006";
const CAKE = "\uE007";
const BOLT = "\uE008";
const DROP = "\uE009";
const EMPTY = "\uE00A";
const STAR = "\uE00B";
const BURST = "\uE00C";
const SMALL_Z = "\uE00D";

export type Mood = "nap" | "newyear" | "cake" | "focus" | "hungry" | "eating" | "hot" | "working" | "dancing" | "rain" | "star" | "walk";

export const DOT_SAYS: Record<Mood, string> = {
  nap: "Dot is asleep",
  newyear: "Dot wishes you a happy new year",
  cake: "Dot found a birthday cake",
  focus: "Dot is keeping quiet while you focus",
  hungry: "Dot is hungry: the battery is low",
  eating: "Dot is charging up",
  hot: "Dot is too hot: the processor is busy",
  working: "Dot is working with your agents",
  dancing: "Dot is dancing to your music",
  rain: "Dot brought an umbrella",
  star: "Dot found a star",
  walk: "Dot is out for a walk",
};

export type DotInput = {
  now: number;
  /** Nobody is at the computer. */
  resting?: boolean;
  /** How many times Dot has come by since Aru started. */
  visit: number;
  stats: Stats | null;
  agents: Agent[];
  media: NowPlaying | null;
  timers: Timer[];
  events: CalEvent[];
  weather: Weather | null;
};

/** Every this many visits, Dot finds a star. */
export const STAR_EVERY = 20;
// Drizzle, rain and showers, and thunderstorms (WMO codes, as in the Weather panel).
const wet = (code: number) => (code >= 51 && code <= 67) || (code >= 80 && code <= 82) || code >= 95;

export function dotMood(d: DotInput): Mood {
  if (d.resting) return "nap";
  const at = new Date(d.now);
  const day = `${at.getMonth() + 1}/${at.getDate()}`;
  if (d.timers.some((t) => t.kind === "focus" && t.ends_at != null && t.ends_at > d.now)) return "focus";
  const bat = d.stats?.battery;
  if (bat != null && bat <= 20) return d.stats?.charging ? "eating" : "hungry";
  if (d.visit > 0 && d.visit % STAR_EVERY === 0) return "star";
  if (day === "12/31" || day === "1/1") return "newyear";
  if (d.events.some((e) => e.all_day && /\bbirthday\b/i.test(e.title) && e.start * 1000 <= d.now && e.end * 1000 > d.now)) return "cake";
  if ((d.stats?.cpu ?? 0) >= 90) return "hot";
  if (d.agents.some((a) => a.state === "working")) return "working";
  if (d.media?.playing) return "dancing";
  if (at.getHours() >= 23 || at.getHours() < 5) return "nap";
  if (d.weather && wet(d.weather.code)) return "rain";
  return "walk";
}

/** Columns every step takes up, so Dot moves inside a frame that doesn't. */
export const STAGE = 56;
const SPOT = 18;

// What Dot does on its spot: the creature, then what's beside it.
const ACTS: Record<Mood, [string, string][]> = {
  nap: [[NAP, ""], [NAP, SMALL_Z], [NAP, SMALL_Z], [NAP, `${SMALL_Z} Z`]],
  newyear: [[STAND, ""], [CROUCH, "."], [STAND, "'"], [CROUCH, STAR], [STAND, BURST], [CROUCH, `${BURST} ${STAR}`], [STAND, `${BURST} ${STAR}`]],
  cake: [[STAND, CAKE], [CROUCH, CAKE], [STAND, CAKE], [CROUCH, CAKE], [BLINK, CAKE], [STAND, `${CAKE} ♪`]],
  focus: [[STAND, ""], [BLINK, ""], [STAND, "S"], [STAND, "SH"], [STAND, "SHH"]],
  hungry: [[STAND, EMPTY], [BLINK, EMPTY], [CROUCH, EMPTY], [CROUCH, `${EMPTY} ?`]],
  eating: [[STAND, `${BOLT} ${BOLT} ${BOLT}`], [CROUCH, `${BOLT} ${BOLT}`], [STAND, `${BOLT} ${BOLT}`], [CROUCH, BOLT], [STAND, BOLT], [CROUCH, ""], [BLINK, "♪"]],
  hot: [[STAND, ""], [CROUCH, DROP], [STAND, `${DROP} ${DROP}`], [CROUCH, `${DROP} ${DROP}`]],
  working: [[STAND, "_"], [CROUCH, "<_"], [STAND, "</_"], [CROUCH, "</>_"], [STAND, "</>"]],
  dancing: [[CROUCH, "♪"], [STAND, " ♪"], [CROUCH, "♪ ♪"], [STAND, " ♪"], [CROUCH, "♪"], [STAND, " ♪"], [CROUCH, "♪ ♪"], [STAND, "♪ ♪"]],
  rain: [[STAND, "'"], [BLINK, "' ,"], [STAND, UMBRELLA], [STAND, `${UMBRELLA} '`], [STAND, `${UMBRELLA} ' ,`]],
  star: [[STAND, `   ${STAR}`], [BLINK, `   ${STAR}`], [STAND, `  ${STAR}`], [CROUCH, ` ${STAR}`], [STAND, STAR], [CROUCH, STAR], [BLINK, `${STAR} !`]],
  walk: [[STAND, ""], [BLINK, ""], [STAND, ""], [STAND, "?"], [BLINK, "?"], [STAND, ""]],
};

/** Each step as a line for the sign: Dot walks in, does its thing, and stays
 *  on the last one. With `still`, only that last one. */
export function dotSteps(mood: Mood, width: (text: string) => number, still = false): string[] {
  const line = (at: number, body: string, beside: string) => {
    const text = GAP.repeat(at) + body + (beside && ` ${beside}`);
    return text + GAP.repeat(Math.max(0, STAGE - width(text)));
  };
  const act = ACTS[mood].map(([body, beside]) => line(SPOT, body, beside));
  if (still) return act.slice(-1);
  // Asleep already: nobody walks in to go to bed.
  const walk = mood === "nap" ? [] : Array.from({ length: SPOT / 2 }, (_, i) => line(i * 2, i % 2 ? STEP : STAND, ""));
  return [...walk, ...act];
}
