import { openUrl } from "@tauri-apps/plugin-opener";
import { ChevronLeft, ChevronRight, ExternalLink, MapPin, Video, X } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { api, type CalEvent } from "../lib/api";
import { startOfDay, time } from "../lib/format";
import { useAsync, useEvent, useJsonSetting, useNow } from "../lib/hooks";
import { meetingUrl } from "../lib/links";
import { CopyLink, Linked } from "../ui/links";
import { Notice, Spinner } from "../ui/controls";

const DAY = 86_400_000;
const HOUR_PX = 48;

function mondayOf(ms: number) {
  const d = new Date(startOfDay(ms));
  return d.getTime() - ((d.getDay() + 6) % 7) * DAY;
}

/** Side-by-side lanes for overlapping events within one day. */
function lanes(evs: CalEvent[]) {
  const out = new Map<CalEvent, { lane: number; of: number }>();
  const sorted = [...evs].sort((a, b) => a.start - b.start || b.end - a.end);
  let group: CalEvent[] = [];
  let groupEnd = 0;
  const flush = () => {
    const ends: number[] = [];
    const lane = new Map<CalEvent, number>();
    for (const e of group) {
      let i = ends.findIndex((end) => end <= e.start);
      if (i < 0) i = ends.push(0) - 1;
      ends[i] = e.end;
      lane.set(e, i);
    }
    for (const e of group) out.set(e, { lane: lane.get(e)!, of: ends.length });
    group = [];
  };
  for (const e of sorted) {
    if (group.length && e.start >= groupEnd) flush();
    group.push(e);
    groupEnd = Math.max(groupEnd, e.end);
  }
  flush();
  return out;
}

export function CalendarView({ goSettings }: { goSettings: () => void }) {
  const now = useNow(60_000);
  const [week, setWeek] = useState(() => mondayOf(Date.now()));
  const accounts = useAsync(() => api.accounts(), []);
  const [hidden, setHidden] = useJsonSetting<string[]>("calendar.hidden", []);
  const shown = (accounts.data ?? []).filter((a) => !hidden.includes(a.email)).map((a) => a.email);
  const page = useAsync(() => (shown.length ? api.calendarEvents(shown, week / 1000, (week + 7 * DAY) / 1000) : Promise.resolve({ events: [], errors: {} })), [week, shown.join(",")]);
  useEvent("calendar:changed", () => void page.reload());
  useEvent("accounts:changed", () => void accounts.reload());
  const [sel, setSel] = useState<CalEvent | null>(null);
  const grid = useRef<HTMLDivElement>(null);

  // Open scrolled to an hour before now (or 8 am).
  useEffect(() => {
    const h = new Date().getHours();
    grid.current?.scrollTo({ top: Math.max(0, (Math.min(h, 20) - 1) * HOUR_PX) });
  }, []);

  const days = Array.from({ length: 7 }, (_, i) => week + i * DAY);
  const events = page.data?.events ?? [];
  const byDay = useMemo(
    () =>
      days.map((d) => {
        const s = d / 1000;
        const e = s + 86_400;
        return {
          allDay: events.filter((x) => x.all_day && x.start < e && x.end > s),
          timed: events.filter((x) => !x.all_day && x.start < e && x.end > s),
        };
      }),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [events, week],
  );
  const today = startOfDay(now);
  const nowTop = ((now - today) / 3_600_000) * HOUR_PX;
  const label = `${new Date(week).toLocaleDateString("en-GB", { day: "numeric", month: "short" })} – ${new Date(week + 6 * DAY).toLocaleDateString("en-GB", { day: "numeric", month: "short", year: "numeric" })}`;

  if (accounts.data?.length === 0)
    return (
      <div className="empty">
        <h3>No calendars yet</h3>
        <p>Add your email in Settings with its calendar link, and your calendars show up here side by side.</p>
        <button className="btn primary" onClick={goSettings}>
          Open Settings
        </button>
      </div>
    );

  return (
    <div className="cal">
      <header className="view-head">
        <h1>Calendar</h1>
        <div className="row">
          <button className="btn sm" onClick={() => setWeek(mondayOf(Date.now()))} disabled={week === mondayOf(now)}>
            This week
          </button>
          <button className="icon-btn" aria-label="Previous week" onClick={() => setWeek((w) => w - 7 * DAY)}>
            <ChevronLeft />
          </button>
          <button className="icon-btn" aria-label="Next week" onClick={() => setWeek((w) => w + 7 * DAY)}>
            <ChevronRight />
          </button>
          <span className="cal-range num">{label}</span>
          {page.loading && <Spinner size={14} />}
        </div>
        <span className="grow" />
        <div className="cal-accts" role="group" aria-label="Show calendars">
          {(accounts.data ?? []).map((a) => {
            const on = !hidden.includes(a.email);
            return (
              <button
                key={a.email}
                className={`cal-acct ${on ? "on" : ""}`}
                aria-pressed={on}
                onClick={() => void setHidden(on ? [...hidden, a.email] : hidden.filter((h) => h !== a.email))}
                title={a.calendar_default ? `${a.email} (default)` : a.email}
              >
                <i style={{ background: on ? a.color : "transparent", borderColor: a.color }} />
                <span className="truncate">{a.email.split("@")[0]}</span>
                {a.calendar_default && <span className="faint">default</span>}
              </button>
            );
          })}
        </div>
      </header>
      {Object.entries(page.data?.errors ?? {}).map(([a, e]) => (
        <Notice key={a}>
          {a}: {e}
        </Notice>
      ))}

      <div className="week">
        <div className="week-head">
          <span />
          {days.map((d, i) => (
            <div key={d} className={`wday ${d === today ? "today" : ""}`}>
              <span className="faint">{new Date(d).toLocaleDateString("en-GB", { weekday: "short" })}</span>
              <span className="wday-n num">{new Date(d).getDate()}</span>
              <div className="allday">
                {byDay[i].allDay.map((e) => (
                  <button key={e.account + e.id} className="ev-chip" style={{ ["--c" as string]: e.color }} onClick={() => setSel(e)}>
                    <span className="truncate">{e.title}</span>
                  </button>
                ))}
              </div>
            </div>
          ))}
        </div>
        <div className="week-body" ref={grid}>
          <div className="hours" aria-hidden>
            {Array.from({ length: 24 }, (_, h) => (
              <span key={h} style={{ top: h * HOUR_PX }}>
                {h === 0 ? "" : new Date(2000, 0, 1, h).toLocaleTimeString(undefined, { hour: "numeric" })}
              </span>
            ))}
          </div>
          {days.map((d, i) => {
            const L = lanes(byDay[i].timed);
            return (
              <div key={d} className={`wcol ${d === today ? "today" : ""}`} style={{ height: 24 * HOUR_PX }}>
                {byDay[i].timed.map((e) => {
                  const s = Math.max(e.start * 1000, d);
                  const en = Math.min(e.end * 1000, d + DAY);
                  const top = ((s - d) / 3_600_000) * HOUR_PX;
                  const h = Math.max(20, ((en - s) / 3_600_000) * HOUR_PX - 2);
                  const { lane, of } = L.get(e)!;
                  const live = e.start * 1000 <= now && now < e.end * 1000;
                  return (
                    <button
                      key={e.account + e.id}
                      className={`ev ${live ? "live" : ""} ${e.end * 1000 < now ? "past" : ""}`}
                      style={{ top, height: h, left: `calc(${(lane / of) * 100}% + 2px)`, width: `calc(${100 / of}% - 4px)`, ["--c" as string]: e.color }}
                      onClick={() => setSel(e)}
                    >
                      <span className="ev-t truncate">{e.title || "(no title)"}</span>
                      {h > 34 && <span className="ev-time num">{time(e.start * 1000)}</span>}
                    </button>
                  );
                })}
                {d === today && <div className="now-line" style={{ top: nowTop }} aria-label="Now" />}
              </div>
            );
          })}
        </div>
      </div>
      {sel && <EventCard e={sel} onClose={() => setSel(null)} />}
    </div>
  );
}

function EventCard({ e, onClose }: { e: CalEvent; onClose: () => void }) {
  useEffect(() => {
    const k = (ev: KeyboardEvent) => ev.key === "Escape" && onClose();
    window.addEventListener("keydown", k);
    return () => window.removeEventListener("keydown", k);
  }, [onClose]);
  const when = e.all_day
    ? new Date(e.start * 1000).toLocaleDateString("en-GB", { weekday: "long", day: "numeric", month: "long" })
    : `${new Date(e.start * 1000).toLocaleDateString("en-GB", { weekday: "long", day: "numeric", month: "long" })} · ${time(e.start * 1000)} – ${time(e.end * 1000)}`;
  const join = meetingUrl(e);
  return (
    <div className="scrim" onClick={onClose}>
      <div className="ev-card" role="dialog" aria-modal aria-label={e.title} onClick={(x) => x.stopPropagation()}>
        <div className="row">
          <i className="ev-swatch" style={{ background: e.color }} />
          <h2 className="grow">{e.title ? <Linked text={e.title} /> : "(no title)"}</h2>
          <button className="icon-btn" aria-label="Close" onClick={onClose} autoFocus>
            <X />
          </button>
        </div>
        <p className="muted">{when}</p>
        <p className="faint">
          {e.calendar} · {e.account}
        </p>
        {e.location && (
          <p className="row">
            <MapPin width={15} className="faint" /> <span><Linked text={e.location} /></span>
          </p>
        )}
        {e.description && (
          <p className="ev-desc">
            <Linked text={e.description.replace(/<a\s[^>]*href="([^"]+)"[^>]*>/gi, " $1 ").replace(/<br\s*\/?>/gi, "\n").replace(/<[^>]+>/g, " ")} />
          </p>
        )}
        <div className="row">
          {join && (
            <>
              <button className="btn primary" title={join} onClick={() => void openUrl(join)}>
                <Video /> Join
              </button>
              <CopyLink url={join} label="Copy meeting link" />
            </>
          )}
          {e.link && (
            <button className="btn" onClick={() => void openUrl(e.link)}>
              <ExternalLink /> {e.link.includes("google.com") ? "Open in Google Calendar" : "Open event"}
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
