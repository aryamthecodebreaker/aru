// News: the user's own RSS/Atom sources, read by Rust (src-tauri/src/news.rs).
// This file only decides what the panel shows; it is pure and tested.

export type NewsSource = { url: string; title: string; local: boolean };
export type NewsStory = {
  id: string;
  source: string;
  title: string;
  link: string;
  /** Unix seconds, when the feed gives a date. */
  published: number | null;
  kind: "breaking" | "cool" | "other";
  seen_at: number;
};
export type NewsState = {
  on: boolean;
  sources: NewsSource[];
  stories: NewsStory[];
  errors: Record<string, string>;
  checked_at: number | null;
};

/** A story's time: the feed's date, or when Aru first saw it. */
export const storyTime = (s: NewsStory) => s.published ?? s.seen_at;

export type NewsView = {
  /** Breaking or cool stories from the last day, newest first. */
  worth: NewsStory[];
  /** The second list: local news, or everything when no source is marked local. */
  rest: NewsStory[];
  restTitle: string;
};

/** What the News panel shows. Worth-a-look stories lead; the rest is local
 *  news from sources the user marked local (never anything Aru picked), or
 *  the latest from all their sources when none is marked. */
export function newsView(st: Pick<NewsState, "sources" | "stories">, nowSecs: number, max = 8): NewsView {
  const known = new Set(st.sources.map((s) => s.url));
  const local = new Set(st.sources.filter((s) => s.local).map((s) => s.url));
  const stories = st.stories.filter((s) => known.has(s.source)).sort((a, b) => storyTime(b) - storyTime(a));
  const worth = stories.filter((s) => s.kind !== "other" && nowSecs - storyTime(s) <= 86_400).slice(0, 5);
  const shown = new Set(worth.map((s) => s.id));
  const pool = stories.filter((s) => !shown.has(s.id));
  if (local.size) return { worth, rest: pool.filter((s) => local.has(s.source)).slice(0, max), restTitle: "Local" };
  return { worth, rest: pool.slice(0, max), restTitle: "Latest from your sources" };
}

/** "12 min ago", "3 h ago", "2 d ago". */
export function ago(secs: number, nowSecs: number): string {
  const d = Math.max(0, nowSecs - secs);
  if (d < 60) return "just now";
  if (d < 3600) return `${Math.floor(d / 60)} min ago`;
  if (d < 86_400) return `${Math.floor(d / 3600)} h ago`;
  return `${Math.floor(d / 86_400)} d ago`;
}
