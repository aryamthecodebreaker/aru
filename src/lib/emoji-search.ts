// Finds emoji the way people ask for them: by name, by what they mean ("lol",
// "good luck", "wfh"), with several words in any order, and with a typo.
// Fixed word lists, no AI: the names and tags that come with the list, the
// chat apps' shortcodes, and src/lib/emoji-more.json.

export type Emoji = {
  unicode: string;
  label: string;
  tags?: string[];
  group?: number;
  /** The same emoji in other skin tones. */
  skins?: string[];
  /** A character or a text face, drawn in the text colour. */
  text?: boolean;
};

export type EmojiList = {
  all: Emoji[];
  /** Everyday words and slang: "lol" -> "😂🤣💀", best first. */
  words: Record<string, string>;
};

/** Emoji by position in the list, with how well they fit. */
type Hits = Map<number, number>;
type Index = { words: Map<string, Hits>; phrases: Map<string, Hits>; at: Map<string, number> };

const plain = (s: string) => s.replace(/\ufe0f/g, "");
const norm = (s: string) =>
  s
    .toLowerCase()
    .normalize("NFKD")
    .replace(/[\u0300-\u036f'’]/g, "")
    // "+1" and "-1" are thumbs up and down: keep the sign as a word before the clean-up drops it.
    .replace(/(^|[\s:])\+1\b/g, "$1plus1")
    .replace(/(^|[\s:])-1\b/g, "$1minus1")
    .replace(/[^\p{L}\p{N}]+/gu, " ")
    .trim();

/** Words that say nothing about which emoji. */
const FILLER = new Set("a an the of to in on at my me i im is am are its it and or for with so very feeling feel emoji emojis symbol sign".split(" "));

/** "dancing", "danced" and "dances" -> "danc", so any finds the others. */
function stem(w: string): string {
  if (w.length < 5) return w.length === 4 && /[^s]s$/.test(w) ? w.slice(0, -1) : w;
  return w
    .replace(/(?:ies|ied)$/, "y")
    .replace(/(?:ing|ed|es|s|e)$/, "")
    .replace(/([^aeiouls])\1$/, "$1");
}

function put(map: Map<string, Hits>, key: string, at: number, score: number) {
  let hits = map.get(key);
  if (!hits) map.set(key, (hits = new Map()));
  if (score > (hits.get(at) ?? 0)) hits.set(at, score);
}

function build({ all, words: slang }: EmojiList): Index {
  const words: Index["words"] = new Map();
  const phrases: Index["phrases"] = new Map();
  const at: Index["at"] = new Map();
  all.forEach((e, i) => {
    at.set(plain(e.unicode), i);
    for (const s of e.skins ?? []) at.set(plain(s), i);
    const label = norm(e.label);
    put(phrases, label, i, 200);
    const parts = label.split(" ");
    for (const w of parts) put(words, w, i, parts.length === 1 ? 90 : 60);
    for (const t of e.tags ?? []) {
      const tag = norm(t);
      if (!tag) continue;
      put(phrases, tag, i, 100);
      for (const w of tag.split(" ")) put(words, w, i, tag === w ? 70 : 50);
    }
  });
  const pieces = new Intl.Segmenter(undefined, { granularity: "grapheme" });
  for (const [said, emoji] of Object.entries(slang)) {
    let rank = 0;
    for (const { segment } of pieces.segment(emoji)) {
      const i = at.get(plain(segment));
      if (i == null) continue;
      put(phrases, said, i, 180 - rank);
      if (!said.includes(" ")) put(words, said, i, 88 - rank);
      rank++;
    }
  }
  return { words, phrases, at };
}

/** Letters that are wrong, missing, extra or swapped with their neighbour,
 *  or `most` + 1 when there are more. */
function typos(a: string, b: string, most: number): number {
  if (Math.abs(a.length - b.length) > most) return most + 1;
  let before: number[] = [];
  let last = Array.from({ length: b.length + 1 }, (_, j) => j);
  for (let i = 1; i <= a.length; i++) {
    const row = [i];
    for (let j = 1; j <= b.length; j++) {
      let n = Math.min(last[j] + 1, row[j - 1] + 1, last[j - 1] + (a[i - 1] === b[j - 1] ? 0 : 1));
      if (i > 1 && j > 1 && a[i - 1] === b[j - 2] && a[i - 2] === b[j - 1]) n = Math.min(n, before[j - 2] + 1);
      row[j] = n;
    }
    if (Math.min(...row) > most) return most + 1;
    before = last;
    last = row;
  }
  return last[b.length];
}

/** How well each emoji fits one typed word. */
function word(ix: Index, w: string): Hits {
  const out: Hits = new Map();
  const add = (hits: Hits, part: number) => {
    for (const [i, s] of hits) if (s * part > (out.get(i) ?? 0)) out.set(i, s * part);
  };
  const root = stem(w);
  for (const [known, hits] of ix.words) {
    if (known === w) add(hits, 1);
    else if (known.startsWith(w)) add(hits, w.length > 2 ? 0.6 : 0.4);
    else if (w.length > 3 && stem(known) === root) add(hits, 0.8);
    // Not "unhappy" for "happy".
    else if (w.length > 3 && known.includes(w) && !known.startsWith("un")) add(hits, 0.2);
  }
  if (out.size || w.length < 4) return out;
  // Nothing like it: the words it nearly is.
  const most = w.length < 7 ? 1 : 2;
  for (const [known, hits] of ix.words) {
    if (known.length < 3) continue;
    // The start of a longer word may have the typo too: "brithd".
    const n = Math.min(typos(w, known, most), known.length > w.length ? typos(w, known.slice(0, w.length), most) : Infinity);
    if (n <= most) add(hits, n === 1 ? 0.4 : 0.15);
  }
  return out;
}

const indexes = new WeakMap<EmojiList, Index>();

/** Emoji that fit `query`, best first. The index is made on the first search
 *  and goes when the list does. */
export function searchEmoji(list: EmojiList, query: string): Emoji[] {
  let ix = indexes.get(list);
  if (!ix) indexes.set(list, (ix = build(list)));
  // A pasted emoji, character or text face finds itself.
  const pasted = plain(query.trim());
  const self = ix.at.get(pasted);
  const q = norm(query);
  const total: Hits = new Map();
  if (q) {
    for (const [said, hits] of ix.phrases) {
      const part = said === q ? 1 : q.length > 2 && said.startsWith(q) ? 0.4 : q.length > 6 && typos(q, said, 2) <= 2 ? 0.5 : 0;
      if (part) for (const [i, s] of hits) if (s * part > (total.get(i) ?? 0)) total.set(i, s * part);
    }
    const typed = [...new Set(q.split(" "))].slice(0, 8);
    const telling = typed.filter((w) => !FILLER.has(w));
    const found = (telling.length ? telling : typed).map((w) => word(ix, w));
    const count = new Map<number, number>();
    for (const hits of found) for (const i of hits.keys()) count.set(i, (count.get(i) ?? 0) + 1);
    // Those that fit the most words. The others follow when that's only a few.
    const most = Math.max(0, ...count.values());
    const few = [...count.values()].filter((n) => n === most).length < 8;
    for (const [i, n] of count) {
      if (n < most && !(few && found.some((hits) => (hits.get(i) ?? 0) >= 50))) continue;
      const s = (found.reduce((sum, hits) => sum + (hits.get(i) ?? 0), 0) / found.length) * (n < most ? 0.2 : 1);
      if (s > (total.get(i) ?? 0)) total.set(i, s);
    }
  }
  // Emoji before characters and text faces that fit as well.
  for (const [i, s] of total) if (list.all[i].text) total.set(i, s * 0.85);
  if (self != null) total.set(self, Infinity);
  return [...total]
    .sort(([a, x], [b, y]) => (x === y ? a - b : y - x))
    .map(([i]) => {
      const e = list.all[i];
      // Pasted in one skin tone, it stays in that one, whichever is set.
      const toned = i === self && e.skins?.find((s) => plain(s) === pasted);
      return toned ? { ...e, unicode: toned, skins: undefined } : e;
    });
}
