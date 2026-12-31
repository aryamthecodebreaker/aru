// What Dot looks like, and what the person chose for it in Settings (saved
// together as the `dot` setting).
import { setGlyph } from "../lib/ledfont";

export const DOT_KEY = "dot";
export const DOT_COLS = 9;
export const DOT_ROWS = 7;

type Drawing = {
  label: string;
  /** Standing: 7 rows of 9 lights. */
  stand: string[];
  /** The feet halfway through a step. */
  feet: string;
  /** The rows that change when the eyes close, by their number. */
  shut: Record<number, string>;
  /** What it does instead of a hop. */
  hop?: string[];
};

export const PETS = {
  cat: { label: "Cat", stand: ["#.......#", "##.....##", "#########", "##.###.##", "#########", ".#######.", ".##...##."], feet: "...##.##.", shut: { 3: "#########", 4: "#..###..#" } },
  dog: { label: "Dog", stand: ["..#####..", "#########", "##.###.##", "#########", "#.##.##.#", "..#####..", "..#...#.."], feet: "...#.#...", shut: { 2: "#########" } },
  bunny: { label: "Bunny", stand: ["..#...#..", "..#...#..", "..##.##..", ".#######.", ".#.###.#.", ".#######.", "..##.##.."], feet: "...###...", shut: { 4: ".#######." } },
  bear: { label: "Bear", stand: ["##.....##", "#########", ".#.###.#.", ".#######.", ".###.###.", "..#####..", "..#...#.."], feet: "...#.#...", shut: { 2: ".#######." } },
  duck: { label: "Duck", stand: ["....###..", "....#.##.", "#...#####", "##.####..", "#######..", ".#####...", "..#.#...."], feet: "...#.....", shut: { 1: "....####." } },
  crab: {
    label: "Crab",
    stand: ["##.....##", "#..#.#..#", "##.#.#.##", ".#######.", ".#######.", "..#####..", ".#.#.#.#."],
    feet: "#.#...#.#",
    shut: { 1: "#.......#" },
    // It snaps its claws where the others hop.
    hop: [".........", "##.#.#.##", "##.#.#.##", ".#######.", ".#######.", "..#####..", "#.#...#.#"],
  },
  ghost: { label: "Ghost", stand: ["..#####..", ".#######.", ".#.###.#.", ".#######.", ".#######.", ".#######.", ".#.#.#.#."], feet: "..#.#.#..", shut: { 2: ".#######." } },
  robot: { label: "Robot", stand: ["....#....", ".#######.", ".#.###.#.", ".#######.", ".#.....#.", ".#######.", "..#...#.."], feet: "...#.#...", shut: { 2: ".#######." } },
} satisfies Record<string, Drawing>;
export type Pet = keyof typeof PETS | "own";

export const SPEEDS = { calm: 220, normal: 170, quick: 110 } as const;
export type DotSpeed = keyof typeof SPEEDS;
/** Dot comes by every this many rounds of the readings. */
export const VISITS = [1, 3, 10] as const;

export type DotLook = {
  /** Shown on the pill and the ticket; "" for plain Dot. */
  name: string;
  pet: Pet;
  /** "" is the sign's own amber; "rainbow", or a colour. */
  color: string;
  every: (typeof VISITS)[number];
  speed: DotSpeed;
  /** Moments switched off (dot.ts). */
  off: string[];
  /** The person's own drawing, like a Drawing's `stand`. */
  own: string[];
};
export const DOT_DEFAULT: DotLook = { name: "", pet: "cat", color: "", every: 1, speed: "normal", off: [], own: PETS.cat.stand };
export const NAME_MAX = 8;

const drawn = (v: unknown): v is string[] => Array.isArray(v) && v.length === DOT_ROWS && v.every((r) => typeof r === "string" && /^[#.]{9}$/.test(r));

/** The name as it's kept: no odd characters, and short enough for the pill. */
export const tidyName = (v: string) => Array.from(v.replace(/[\p{C}\s]+/gu, " ").trimStart()).slice(0, NAME_MAX).join("");

/** The saved choices; anything missing or unreadable is the default. */
export function dotLook(saved: string | undefined): DotLook {
  let v: Partial<Record<keyof DotLook, unknown>> = {};
  try {
    const read: unknown = JSON.parse(saved || "{}");
    if (read && typeof read === "object") v = read;
  } catch {
    // An unreadable setting is no choice at all.
  }
  return {
    name: typeof v.name === "string" ? tidyName(v.name).trim() : "",
    pet: v.pet === "own" || (typeof v.pet === "string" && Object.keys(PETS).includes(v.pet)) ? (v.pet as Pet) : DOT_DEFAULT.pet,
    color: typeof v.color === "string" && /^(rainbow|#[0-9a-f]{6})?$/i.test(v.color) ? v.color : "",
    every: VISITS.find((n) => n === v.every) ?? DOT_DEFAULT.every,
    speed: typeof v.speed === "string" && Object.keys(SPEEDS).includes(v.speed) ? (v.speed as DotSpeed) : DOT_DEFAULT.speed,
    off: Array.isArray(v.off) ? v.off.filter((x): x is string => typeof x === "string") : [],
    own: drawn(v.own) ? v.own : DOT_DEFAULT.own,
  };
}

const POSES = ["stand", "step", "blink", "crouch", "nap"] as const;
export type Body = Record<(typeof POSES)[number], string>;

/** This pet's rows of lights in each pose. A drawing of your own has no eyes
 *  we know of, so it doesn't blink; it still walks, hops and naps. */
export function posesOf(look: Pick<DotLook, "pet" | "own">): Record<keyof Body, string[]> {
  const own = look.pet === "own";
  const d: Drawing = own ? { label: "", stand: look.own, feet: look.own[6], shut: {} } : PETS[look.pet as keyof typeof PETS];
  const shut = d.stand.map((row, i) => d.shut[i] ?? row);
  // Down on its feet: everything a row lower, and the row above the feet gone.
  const down = (rows: string[]) => [".".repeat(DOT_COLS), ...rows.slice(0, 5), rows[6]];
  return { stand: d.stand, step: [...d.stand.slice(0, 6), d.feet], blink: shut, crouch: d.hop ?? down(d.stand), nap: down(shut) };
}

/** The letters that draw this pet in each pose. */
export function bodyOf(look: Pick<DotLook, "pet" | "own">): Body {
  const rows = posesOf(look);
  const first = 0xe100 + (look.pet === "own" ? 0 : Object.keys(PETS).indexOf(look.pet) + 1) * 8;
  return Object.fromEntries(
    POSES.map((pose, i) => {
      const letter = String.fromCharCode(first + i);
      setGlyph(letter, rows[pose]);
      return [pose, letter];
    }),
  ) as Body;
}
