// Dot: a tiny creature made of the pill's own lights (what it looks like and
// what the person chose for it: dotlook.ts). It takes a turn between
// the readings, does one small thing that fits the moment, then holds still.
// Pure, so it can be tested; Notch.tsx draws the steps.
import type { Agent, CalEvent, NowPlaying, Stats, Timer, Weather } from "../lib/api";

import { bodyOf, DOT_DEFAULT, type DotLook } from "./dotlook";

// Private-use letters in lib/ledfont.ts, so a step is an ordinary line of text.
/** One dark column. */
export const GAP = "\uE000";
const UMBRELLA = "\uE006";
const CAKE = "\uE007";
const BOLT = "\uE008";
const DROP = "\uE009";
const EMPTY = "\uE00A";
const STAR = "\uE00B";
const BURST = "\uE00C";
const SMALL_Z = "\uE00D";
const [PAW_UP, PAW_DOWN] = ["\uE012", "\uE013"];
const [BALL, BALL_TURNED, BALL_UP, BALL_UP_TURNED] = ["\uE00E", "\uE00F", "\uE010", "\uE011"];

export type Mood = "nap" | "newyear" | "cake" | "focus" | "hungry" | "eating" | "hot" | "working" | "dancing" | "rain" | "star" | "walk" | "asking" | "proud" | "dozing";

/** The moments a person can switch off, one chip each in Settings. Without
 *  them Dot just goes for a walk. */
export const MOMENTS = {
  music: { label: "Music", moods: ["dancing"] },
  agents: { label: "Agents working", moods: ["working"] },
  asking: { label: "Agent needs you", moods: ["asking"] },
  finished: { label: "Agent finished", moods: ["proud"] },
  quiet: { label: "Agents resting", moods: ["dozing"] },
  focus: { label: "Focus timer", moods: ["focus"] },
  battery: { label: "Low battery", moods: ["hungry", "eating"] },
  busy: { label: "Busy processor", moods: ["hot"] },
  rain: { label: "Rain", moods: ["rain"] },
  night: { label: "Night", moods: ["nap"] },
  birthday: { label: "Birthdays", moods: ["cake"] },
  newyear: { label: "New Year", moods: ["newyear"] },
} as const satisfies Record<string, { label: string; moods: readonly Mood[] }>;
export type Moment = keyof typeof MOMENTS;

/** For screen readers; the pet's own name takes Dot's place. */
export const DOT_SAYS: Record<Mood, string> = {
  nap: "Dot is asleep",
  newyear: "Dot wishes you a happy new year",
  cake: "Dot found a birthday cake",
  focus: "Dot is keeping quiet while you focus",
  hungry: "Dot is hungry: the battery is low",
  eating: "Dot is charging up",
  hot: "Dot is too hot: the processor is busy",
  working: "Dot is working with your agents",
  asking: "Dot is pawing at the screen: an agent needs you",
  proud: "Dot is celebrating: an agent finished",
  dozing: "Dot is asleep: your agents are resting",
  dancing: "Dot is dancing to your music",
  rain: "Dot brought an umbrella",
  star: "Dot found a star",
  walk: "Dot is out for a walk",
};

/** What screen readers hear for this visit. */
export function dotSays(mood: Mood, look: DotLook): string {
  const says = mood === "walk" && look.pet === "crab" ? "Dot is playing with a beach ball" : DOT_SAYS[mood];
  return look.name ? says.replace("Dot", () => look.name) : says;
}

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
  /** Moments switched off in Settings. */
  off?: readonly string[];
};

/** Every this many visits, Dot finds a star. */
export const STAR_EVERY = 20;
// Drizzle, rain and showers, and thunderstorms (WMO codes, as in the Weather panel).
const wet = (code: number) => (code >= 51 && code <= 67) || (code >= 80 && code <= 82) || code >= 95;

/** Seconds in which an agent that finished is worth a celebration. */
const FRESH = 30;
/** Seconds without any agent at work before Dot nods off. */
const QUIET = 600;

/** When the newest agent to finish did, in seconds, while that's still news.
 *  One with a note was stopped, not finished. */
export function justDone(agents: Agent[], now: number): number | null {
  const at = agents.filter((a) => a.state === "done" && !a.note && now / 1000 - a.since < FRESH).map((a) => a.since);
  return at.length ? Math.max(...at) : null;
}

export function dotMood(d: DotInput): Mood {
  if (d.resting) return "nap";
  const on = (m: Moment) => !d.off?.includes(m);
  if (on("asking") && d.agents.some((a) => a.state === "waiting")) return "asking";
  const at = new Date(d.now);
  const day = `${at.getMonth() + 1}/${at.getDate()}`;
  if (on("focus") && d.timers.some((t) => t.kind === "focus" && t.ends_at != null && t.ends_at > d.now)) return "focus";
  if (on("finished") && justDone(d.agents, d.now) != null) return "proud";
  const bat = d.stats?.battery;
  if (on("battery") && bat != null && bat <= 20) return d.stats?.charging ? "eating" : "hungry";
  if (d.visit > 0 && d.visit % STAR_EVERY === 0) return "star";
  if (on("newyear") && (day === "12/31" || day === "1/1")) return "newyear";
  if (on("birthday") && d.events.some((e) => e.all_day && /\bbirthday\b/i.test(e.title) && e.start * 1000 <= d.now && e.end * 1000 > d.now)) return "cake";
  if (on("busy") && (d.stats?.cpu ?? 0) >= 90) return "hot";
  if (on("agents") && d.agents.some((a) => a.state === "working")) return "working";
  if (on("music") && d.media?.playing) return "dancing";
  if (on("night") && (at.getHours() >= 23 || at.getHours() < 5)) return "nap";
  if (on("rain") && d.weather && wet(d.weather.code)) return "rain";
  if (on("quiet") && d.agents.length && d.agents.every((a) => a.state !== "working" && d.now / 1000 - a.since >= QUIET)) return "dozing";
  return "walk";
}

/** Columns every step takes up, so Dot moves inside a frame that doesn't. */
export const STAGE = 80;
const SPOT = 20;

// What Dot does on its spot: the creature, then what's beside it.
type Pose = "stand" | "blink" | "crouch" | "nap";
const [STAND, BLINK, CROUCH, NAP]: Pose[] = ["stand", "blink", "crouch", "nap"];
const ACTS: Record<Mood, [Pose, string][]> = {
  nap: [[NAP, ""], [NAP, SMALL_Z], [NAP, SMALL_Z], [NAP, `${SMALL_Z} Z`]],
  newyear: [[STAND, ""], [CROUCH, "."], [STAND, "'"], [CROUCH, STAR], [STAND, BURST], [CROUCH, `${BURST} ${STAR}`], [STAND, `${BURST} ${STAR}`]],
  cake: [[STAND, CAKE], [CROUCH, CAKE], [STAND, CAKE], [CROUCH, CAKE], [BLINK, CAKE], [STAND, `${CAKE} ♪`]],
  focus: [[STAND, ""], [BLINK, ""], [STAND, "S"], [STAND, "SH"], [STAND, "SHH"]],
  hungry: [[STAND, EMPTY], [BLINK, EMPTY], [CROUCH, EMPTY], [CROUCH, `${EMPTY} ?`]],
  eating: [[STAND, `${BOLT} ${BOLT} ${BOLT}`], [CROUCH, `${BOLT} ${BOLT}`], [STAND, `${BOLT} ${BOLT}`], [CROUCH, BOLT], [STAND, BOLT], [CROUCH, ""], [BLINK, "♪"]],
  hot: [[STAND, ""], [CROUCH, DROP], [STAND, `${DROP} ${DROP}`], [CROUCH, `${DROP} ${DROP}`]],
  working: [[STAND, "_"], [CROUCH, "<_"], [STAND, "</_"], [CROUCH, "</>_"], [STAND, "</>"]],
  asking: [[STAND, PAW_UP], [STAND, PAW_DOWN], [STAND, PAW_UP], [STAND, PAW_DOWN], [BLINK, PAW_UP], [STAND, `${PAW_DOWN} !`], [STAND, `${PAW_UP} !`], [STAND, `${PAW_DOWN} !`]],
  proud: [[CROUCH, ""], [STAND, STAR], [CROUCH, BURST], [STAND, `${STAR} ${BURST}`], [CROUCH, `${BURST} ${STAR}`], [STAND, `${STAR} ${BURST}`], [BLINK, `${STAR} ♪`], [STAND, `${STAR} ♪`]],
  dozing: [[NAP, ""], [NAP, SMALL_Z], [NAP, `${SMALL_Z} Z`]],
  dancing: [[CROUCH, "♪"], [STAND, " ♪"], [CROUCH, "♪ ♪"], [STAND, " ♪"], [CROUCH, "♪"], [STAND, " ♪"], [CROUCH, "♪ ♪"], [STAND, "♪ ♪"]],
  rain: [[STAND, "'"], [BLINK, "' ,"], [STAND, UMBRELLA], [STAND, `${UMBRELLA} '`], [STAND, `${UMBRELLA} ' ,`]],
  star: [[STAND, `   ${STAR}`], [BLINK, `   ${STAR}`], [STAND, `  ${STAR}`], [CROUCH, ` ${STAR}`], [STAND, STAR], [CROUCH, STAR], [BLINK, `${STAR} !`]],
  walk: [[STAND, ""], [BLINK, ""], [STAND, ""], [STAND, "?"], [BLINK, "?"], [STAND, ""]],
};

// The crab takes its beach ball on a walk: a tap up, a bounce away, and back.
const PLAY: [Pose, string][] = [
  [STAND, GAP + BALL],
  [CROUCH, GAP + BALL_UP_TURNED],
  [STAND, GAP.repeat(7) + BALL_UP],
  [STAND, GAP.repeat(13) + BALL_TURNED],
  [BLINK, GAP.repeat(7) + BALL_UP],
  [CROUCH, GAP + BALL_TURNED],
  [STAND, GAP + BALL_UP],
  [STAND, GAP + BALL],
];

/** Each step as a line for the sign: Dot walks in, does its thing, and stays
 *  on the last one. With `still`, only that last one. */
export function dotSteps(mood: Mood, width: (text: string) => number, still = false, look: DotLook = DOT_DEFAULT): string[] {
  const body = bodyOf(look);
  const line = (at: number, pose: keyof typeof body, beside: string) => {
    let text = GAP.repeat(at) + body[pose] + (beside && (/^[\uE000\uE012\uE013]/.test(beside) ? beside : ` ${beside}`));
    // Only a long name can be too wide: it loses its end, never its place.
    while (width(text) > STAGE) text = Array.from(text).slice(0, -1).join("");
    return text + GAP.repeat(STAGE - width(text));
  };
  const act = (mood === "walk" && look.pet === "crab" ? PLAY : ACTS[mood]).map(([pose, beside]) => line(SPOT, pose, beside));
  // On a quiet walk, a pet with a name says it.
  if (mood === "walk" && look.name) act.push(line(SPOT, "stand", look.name.toUpperCase()));
  if (still) return act.slice(-1);
  // Asleep already: nobody walks in to go to bed.
  const walk = mood === "nap" || mood === "dozing" ? [] : Array.from({ length: SPOT / 2 }, (_, i) => line(i * 2, i % 2 ? "step" : "stand", ""));
  return [...walk, ...act];
}
