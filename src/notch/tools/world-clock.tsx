import { ChevronDown, Copy, Globe2, Moon, RotateCcw, Search, Sun, Sunrise, Sunset, X } from "lucide-react";
import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { api } from "../../lib/api";
import { parseClock } from "../../lib/convert";
import { useJsonSetting, useNow } from "../../lib/hooks";
import {
  TOP_PLACES,
  atWallTime,
  dateIn,
  dayWord,
  diffLabel,
  herePlace,
  offsetAt,
  partOfDay,
  placeLabel,
  searchPlaces,
  shareText,
  shortName,
  timeIn,
  wallClock,
  type Place,
} from "../../lib/worldclock";
import { Range } from "../../ui/controls";
import type { ToolCtx, ToolDef } from "./types";

const MAX = 24;
const QUARTER = 15 * 60_000;
const same = (a: Place, b: Place) => a.zone === b.zone && a.city === b.city;

const DAY_ICON = { night: Moon, morning: Sunrise, work: Sun, evening: Sunset };
const DAY_WORD = { night: "Night", morning: "Morning", work: "Work hours", evening: "Evening" };

/** Type a country or city, pick one with the arrows and Enter. */
function PlacePicker({ placeholder, onPick, onCancel, autoFocus }: { placeholder: string; onPick: (p: Place) => void; onCancel?: () => void; autoFocus?: boolean }) {
  const [q, setQ] = useState("");
  const [sel, setSel] = useState(0);
  const hits = useMemo(() => searchPlaces(q), [q]);
  useEffect(() => setSel(0), [q]);
  const pick = (p: Place | undefined) => {
    if (!p) return;
    onPick(p);
    setQ("");
  };
  const key = (e: KeyboardEvent) => {
    if (e.key === "ArrowDown") (e.preventDefault(), setSel((s) => Math.min(s + 1, hits.length - 1)));
    else if (e.key === "ArrowUp") (e.preventDefault(), setSel((s) => Math.max(s - 1, 0)));
    else if (e.key === "Enter") (e.preventDefault(), pick(hits[sel]));
    else if (e.key === "Escape") {
      e.stopPropagation();
      if (q) setQ("");
      else onCancel?.();
    }
  };
  return (
    <div className="wc-pick">
      <div className="search">
        <Search width={15} />
        <input
          className="field"
          placeholder={placeholder}
          value={q}
          onChange={(e) => setQ(e.target.value)}
          onKeyDown={key}
          onBlur={() => !q && onCancel?.()}
          autoFocus={autoFocus}
          aria-label={placeholder}
          role="combobox"
          aria-expanded={hits.length > 0}
          aria-controls="wc-hits"
          spellCheck={false}
        />
      </div>
      {q.trim() && (
        <ul className="wc-hits" id="wc-hits" role="listbox">
          {hits.map((p, i) => (
            <li key={`${p.zone}|${p.city}`} role="option" aria-selected={i === sel}>
              <button className={i === sel ? "on" : ""} onMouseDown={(e) => e.preventDefault()} onClick={() => pick(p)} onMouseEnter={() => setSel(i)}>
                <span className="grow">
                  {p.name}
                  {p.city !== p.name && <span className="faint"> · {p.city}</span>}
                </span>
                <span className="faint num">{timeIn(p.zone, Date.now())}</span>
              </button>
            </li>
          ))}
          {hits.length === 0 && <li className="wc-none muted">No country or city called “{q.trim()}”. Try a big city nearby.</li>}
        </ul>
      )}
    </div>
  );
}

function WorldClock({ flash }: ToolCtx) {
  const here = useMemo(herePlace, []);
  const [saved, setSaved] = useJsonSetting<Place[] | null>("tool.world-clock.places", null);
  const [fromSaved, setFromSaved] = useJsonSetting<Place | null>("tool.world-clock.from", null);
  const places = saved ?? TOP_PLACES.filter((p) => p.zone !== here.zone);
  const from = fromSaved ?? here;
  const fromIsHere = same(from, here);

  const [pinned, setPinned] = useState<number | null>(null);
  const [draft, setDraft] = useState<string | null>(null);
  const [bad, setBad] = useState(false);
  const [pickingFrom, setPickingFrom] = useState(false);
  // Minutes are all a clock shows: a slow tick is plenty (and cheap).
  const now = useNow(pinned == null ? 5_000 : 60_000);
  const at = pinned ?? now;
  const timeRef = useRef<HTMLInputElement>(null);
  const rootRef = useRef<HTMLDivElement>(null);
  const justFocused = useRef(false);
  // Escape blurs the input itself; the blur must know the edit was cancelled.
  const cancelled = useRef(false);

  const ahead = pinned == null ? 0 : Math.round((pinned - now) / 60_000);
  const slider = Math.max(-720, Math.min(720, ahead));

  const commitTime = () => {
    if (cancelled.current) {
      cancelled.current = false;
      return;
    }
    if (draft == null) return;
    const t = draft.trim();
    setDraft(null);
    if (!t || /^now$/i.test(t)) return setPinned(null), setBad(false);
    const hm = parseClock(t) ?? parseClock(/^\d{1,2}$/.test(t) ? `${t}:00` : t);
    if (!hm) return setBad(true);
    setBad(false);
    setPinned(atWallTime(from.zone, hm[0], hm[1], Date.now()));
  };
  const scrub = (v: number) => {
    setDraft(null);
    setBad(false);
    setPinned(v === 0 ? null : Math.round((Date.now() + v * 60_000) / QUARTER) * QUARTER);
  };
  const add = (p: Place) => {
    if (places.some((x) => same(x, p)) || same(p, from)) return flash(`${placeLabel(p)} is already on your clocks`);
    if (places.length >= MAX) return flash(`That's ${MAX} clocks`, "Remove one to add another");
    void setSaved([...places, p]);
  };
  const remove = (p: Place) => void setSaved(places.filter((x) => !same(x, p)));
  const useAsFrom = (p: Place) => {
    // Keep the shown moment: only the place you read it from changes.
    void setFromSaved(same(p, here) ? null : p);
    setDraft(null);
    rootRef.current?.closest(".tool-screen-body")?.scrollTo({ top: 0, behavior: "smooth" });
  };
  const copyAll = () =>
    void api
      .clipCopy(shareText(from, fromIsHere ? places : [here, ...places], at))
      .then(() => flash("Copied every clock", "Paste it into a chat to agree on a time"))
      .catch(() => flash("Couldn't copy"));

  const cards = (fromIsHere ? places : [here, ...places.filter((p) => !same(p, here))]).filter((p) => !same(p, from));
  const fromWall = wallClock(from.zone, at);
  const FromIcon = DAY_ICON[partOfDay(fromWall.h)];

  return (
    <div className="wc" ref={rootRef}>
      <section className="wc-from" aria-label="Convert from">
        <div className="wc-from-place">
          <span className="faint wc-label">{pinned == null ? "Now in" : "When it's this time in"}</span>
          {pickingFrom ? (
            <PlacePicker placeholder="Convert from… (country or city)" autoFocus onPick={(p) => (useAsFrom(p), setPickingFrom(false))} onCancel={() => setPickingFrom(false)} />
          ) : (
            <button className="wc-from-btn" onClick={() => setPickingFrom(true)} title="Pick another country to convert from">
              <span className="wc-from-name">{placeLabel(from)}</span>
              {fromIsHere && <span className="tool-chip">You</span>}
              <ChevronDown width={15} />
            </button>
          )}
          {!fromIsHere && !pickingFrom && (
            <button className="btn ghost sm wc-back" onClick={() => useAsFrom(here)}>
              Back to {here.name}
            </button>
          )}
        </div>
        <div className="wc-from-time">
          <input
            ref={timeRef}
            className={`wc-time num ${bad ? "bad" : ""}`}
            value={draft ?? timeIn(from.zone, at)}
            onFocus={(e) => {
              // Select it all so typing replaces it.
              cancelled.current = false;
              setDraft(timeIn(from.zone, at));
              e.target.select();
              justFocused.current = true;
            }}
            // The mouseup of the click that focused it would put the caret
            // in and drop the selection: keep it selected.
            onMouseUp={(e) => {
              if (justFocused.current) e.preventDefault();
              justFocused.current = false;
            }}
            onChange={(e) => (setDraft(e.target.value), setBad(false))}
            onBlur={commitTime}
            onKeyDown={(e) => {
              if (e.key === "Enter") timeRef.current?.blur();
              if (e.key === "Escape") (e.stopPropagation(), (cancelled.current = true), setDraft(null), setBad(false), timeRef.current?.blur());
            }}
            aria-label={`Time in ${from.name}. Type a time like 4:35 pm`}
            title="Type a time, like 4:35 pm or 18:00"
            spellCheck={false}
          />
          <span className="faint wc-date">
            <FromIcon width={13} aria-hidden /> {dateIn(from.zone, at)}
            {bad && <span className="wc-bad"> · Try 4:35 pm or 16:35</span>}
          </span>
        </div>
        <div className="wc-from-actions">
          <button className="btn sm" onClick={() => (setPinned(null), setDraft(null), setBad(false))} disabled={pinned == null} title="Back to the live time">
            <RotateCcw /> Now
          </button>
          <button className="btn sm" onClick={copyAll} title="Copy every clock as text">
            <Copy /> Copy all
          </button>
        </div>
        <div className="wc-scrub">
          <Range label="Move the time" min={-720} max={720} value={slider} onChange={(v) => scrub(Math.round(v / 15) * 15)} />
          <span className="faint wc-scrub-note num">{pinned == null ? "Drag to try another time" : ahead === 0 ? "Now" : `${diffLabel(ahead)} from now`}</span>
        </div>
      </section>

      <div className="wc-bar">
        <span className="bay-h wc-bar-h">
          Clocks <span className="faint num">{cards.length}</span>
        </span>
        <PlacePicker placeholder="Add a country or city (e.g. Brazil, Paris, Nepal)" onPick={add} />
        {saved && (
          <button className="btn ghost sm" onClick={() => void setSaved(null)} title="Go back to the ten starting clocks">
            Reset
          </button>
        )}
      </div>

      <ul className="wc-grid" aria-label="Clocks">
        {cards.map((p) => {
          const wall = wallClock(p.zone, at);
          const part = partOfDay(wall.h);
          const Icon = DAY_ICON[part];
          const dw = dayWord(at, from.zone, p.zone);
          const diff = offsetAt(p.zone, at) - offsetAt(from.zone, at);
          const isHere = same(p, here);
          return (
            <li key={`${p.zone}|${p.city}`} className={`wc-card ${part}`}>
              <button className="wc-card-main" onClick={() => useAsFrom(p)} title={`Convert from ${placeLabel(p)}`}>
                <span className="wc-card-top">
                  <span className="wc-name" title={p.name}>
                    {shortName(p.name)}
                  </span>
                  <Icon width={14} aria-label={DAY_WORD[part]} />
                </span>
                <span className="wc-card-mid">
                  <span className="wc-card-time num">{timeIn(p.zone, at)}</span>
                    {dw !== "Today" && (
                      <span className="wc-day" title={`${dw} there`}>
                        {dw === "Tomorrow" ? "+1 day" : "−1 day"}
                      </span>
                  )}
                </span>
                <span className="wc-card-foot">
                  <span className="faint wc-city">{isHere ? "You" : p.city !== p.name ? p.city : DAY_WORD[part]}</span>
                  <span className="faint num wc-diff">{diffLabel(diff)}</span>
                </span>
              </button>
              {!isHere && (
                <button className="icon-btn wc-x" onClick={() => remove(p)} aria-label={`Remove ${placeLabel(p)}`} title="Remove">
                  <X />
                </button>
              )}
            </li>
          );
        })}
      </ul>

      <p className="faint wc-hint">Click a clock to convert from there. Times come from your computer's own time zone data, so they work offline.</p>
    </div>
  );
}

export const tool: ToolDef = {
  id: "world-clock",
  name: "World clock",
  blurb: "Time in any country, and what your time is there.",
  icon: Globe2,
  platforms: ["windows", "mac", "linux"],
  status: "ready",
  words: ["compare time zones", "time zone", "timezone", "time converter", "countries", "clock", "ist", "convert time", "meeting time"],
  Comp: WorldClock,
};
