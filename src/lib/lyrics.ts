// Reading timed lyrics (LRC) and working out which line a song is on.
// Pure, so it can be tested without a player.

export const LYRICS_KEY = "lyrics.on";

/** Said before lyrics are ever switched on, and again in Settings. */
export const LYRICS_NOTE =
  "While Now playing is open, Aru sends the title, artist and length of what's playing, videos in a browser included, to LRCLIB, a free public lyrics site. Nothing else about you is sent.";

export type Lyrics = {
  /** The track these belong to, as the player names it. */
  title: string;
  artist: string;
  status: "found" | "instrumental" | "missing" | "not_a_song";
  /** LRC text: "[01:23.45] words", one line each. */
  synced: string | null;
  plain: string | null;
};

export type Line = { at: number; text: string };

const TIME = /\[(\d{1,3}):(\d{1,2}(?:[.:]\d{1,3})?)\]/g;

/** Timed lines in order. An empty line is a break in the singing. */
export function parseLrc(lrc: string): Line[] {
  // "[offset:+500]" means the words should come half a second sooner.
  const offset = Number(/^\s*\[offset:\s*([+-]?\d+)\s*\]/im.exec(lrc)?.[1] ?? 0) / 1000;
  const out: Line[] = [];
  for (const raw of lrc.split(/\r?\n/)) {
    const times = [...raw.matchAll(TIME)];
    if (!times.length) continue;
    // Some files also time each word: "<00:12.30>".
    const text = raw.replace(TIME, "").replace(/<\d{1,3}:\d{1,2}(?:[.:]\d{1,3})?>/g, "").replace(/\s+/g, " ").trim();
    for (const [, m, s] of times) out.push({ at: Math.max(0, Number(m) * 60 + Number(s.replace(":", ".")) - offset), text });
  }
  return out.sort((a, b) => a.at - b.at);
}

/** The line being sung at `pos` seconds; -1 before the first. */
export function lineAt(lines: Line[], pos: number): number {
  let lo = 0;
  let hi = lines.length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (lines[mid].at <= pos) lo = mid + 1;
    else hi = mid;
  }
  return lo - 1;
}

type Playhead = { playing: boolean; position_s: number | null; duration_s: number | null; rate?: number | null; at_ms?: number | null };

/** Where the song is at `now` (ms): Aru hears about it only on a change, so
 *  this counts on from the last report. */
export function livePosition(m: Playhead, now: number): number | null {
  if (m.position_s == null) return null;
  const run = m.playing && m.at_ms != null ? (Math.max(0, now - m.at_ms) / 1000) * (m.rate ?? 1) : 0;
  return Math.min(m.duration_s ?? Infinity, m.position_s + run);
}
