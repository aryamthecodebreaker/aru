import { memo, useEffect, useMemo, useRef, useState } from "react";
import { api, errText, type NowPlaying } from "../../lib/api";
import { LYRICS_NOTE, lineAt, livePosition, parseLrc, type Line, type Lyrics } from "../../lib/lyrics";
import { Notice, Spinner } from "../../ui/controls";

/** Shown once the switch is touched: nothing is sent until they agree. */
export function LyricsAsk({ onYes, onNo }: { onYes: () => void; onNo: () => void }) {
  return (
    <section className="lyr lyr-note" aria-label="Turn on lyrics">
      <h2 className="bay-h">Show lyrics here?</h2>
      <p>{LYRICS_NOTE}</p>
      <div className="row">
        <button className="btn primary" autoFocus onClick={onYes}>
          Turn on lyrics
        </button>
        <button className="btn ghost" onClick={onNo}>
          Not now
        </button>
      </div>
    </section>
  );
}

/** Words for the song playing. Mounted only while the panel is open and
 *  lyrics are on, so a song is only looked up when someone can read it.
 *  memo: the player beside it ticks every second, the words don't. */
export const LyricsView = memo(function LyricsView({ media }: { media: NowPlaying }) {
  const { title, artist } = media;
  const [got, setGot] = useState<Lyrics | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [attempt, setAttempt] = useState(0);
  // Players often name a song a moment before they give its length.
  const secs = Math.round(media.duration_s ?? 0);
  useEffect(() => {
    let current = true;
    setErr(null);
    // Skipping through songs shouldn't look up each one on the way.
    const id = window.setTimeout(() => {
      api
        .lyrics()
        .then((l) => current && setGot(l))
        .catch((e) => current && setErr(errText(e)));
    }, 400);
    return () => {
      current = false;
      window.clearTimeout(id);
    };
  }, [title, artist, secs, attempt]);

  const l = got?.title === title && got.artist === artist ? got : null;
  const lines = useMemo(() => (l?.synced ? parseLrc(l.synced) : []), [l]);
  const words = l?.plain ?? lines.map((x) => x.text).join("\n");

  let body;
  if (err)
    body = (
      <Notice>
        {err}{" "}
        <button className="btn sm" onClick={() => setAttempt((n) => n + 1)}>
          Try again
        </button>
      </Notice>
    );
  else if (!l) body = <p className="faint row"><Spinner size={12} /> Looking for lyrics</p>;
  else if (l.status === "not_a_song") body = <p className="faint">This doesn't look like a song, so Aru didn't look it up.</p>;
  else if (l.status === "instrumental") body = <p className="faint">Instrumental. No words in this one.</p>;
  else if (l.status === "missing") body = <p className="faint">LRCLIB has no lyrics for this one.</p>;
  else if (lines.length && media.position_s != null) body = <Timed key={`${title}\n${artist}`} lines={lines} media={media} />;
  else
    body = (
      <div className="lyr-lines plain" tabIndex={0} role="region" aria-label="Lyrics">
        {words}
      </div>
    );
  return (
    <section className="lyr" aria-label="Lyrics">
      {body}
      {l?.status === "found" && <p className="faint lyr-from">{lines.length ? "Lyrics from LRCLIB" : "Lyrics from LRCLIB, not timed for this recording"}</p>}
    </section>
  );
});

/** After someone scrolls to read ahead, leave the list alone this long. */
const HANDS_OFF_MS = 5000;

/** Wakes once per line, not on a clock: nothing redraws in between. */
function Timed({ lines, media }: { lines: Line[]; media: NowPlaying }) {
  const at = () => lineAt(lines, livePosition(media, Date.now()) ?? 0);
  const [cur, setCur] = useState(at);
  const box = useRef<HTMLDivElement>(null);
  const touched = useRef(0);
  const first = useRef(true);

  useEffect(() => {
    let id = 0;
    const step = () => {
      const pos = livePosition(media, Date.now()) ?? 0;
      const i = lineAt(lines, pos);
      setCur(i);
      const next = lines[i + 1];
      if (media.playing && next) id = window.setTimeout(step, Math.max(30, ((next.at - pos) / (media.rate ?? 1)) * 1000));
    };
    step();
    return () => window.clearTimeout(id);
  }, [lines, media]);

  useEffect(() => {
    const el = box.current;
    const line = el?.children[Math.max(0, cur)] as HTMLElement | undefined;
    if (!el || !line || Date.now() - touched.current < HANDS_OFF_MS) return;
    const still = first.current || matchMedia("(prefers-reduced-motion: reduce)").matches;
    first.current = false;
    el.scrollTo({ top: line.offsetTop - (el.clientHeight - line.offsetHeight) / 2, behavior: still ? "auto" : "smooth" });
  }, [cur]);

  const hold = () => {
    touched.current = Date.now();
  };
  return (
    <div className="lyr-lines" ref={box} tabIndex={0} role="region" aria-label="Lyrics" onWheel={hold} onPointerDown={hold} onKeyDown={hold}>
      {lines.map((x, i) => (
        <p key={i} className={i === cur ? "now" : i < cur ? "past" : undefined} aria-current={i === cur || undefined}>
          {x.text || "♪"}
        </p>
      ))}
    </div>
  );
}
