import { Retry } from "../ui/Retry";
import { openUrl } from "@tauri-apps/plugin-opener";
import { CalendarPlus, ChevronLeft, ChevronRight, Download, ExternalLink, FolderOpen, MapPin, Pencil, Plus, Repeat, Trash2, Video, X } from "../ui/icons";
import { useEffect, useMemo, useRef, useState, type MouseEvent as ReactMouseEvent } from "react";
import { api, errText, MY_EVENTS, type Account, type CalEvent, type EventsPage, type MyEvent } from "../lib/api";
import { addDays, dayMonthShort, mondayOf, relative, startOfDay, time, wallHours, weekDays, weekdayShort } from "../lib/format";
import { dateText } from "../lib/intl";
import { useAsync, useCached, useEvent, useJsonSetting, useNow } from "../lib/hooks";
import { calendarShortcut } from "../lib/calendar-shortcuts";
import { eventDescriptionText, isWebUrl, meetingUrl } from "../lib/links";
import { dayPlus, daysAfter, editorTimes, fromInputs, lastDayOf, myEventId, skippedTime, toInputs } from "../lib/myevents";
import { eventLength, eventWhen, lengthText } from "../lib/event-times";
import { FILE_MANAGER } from "../lib/platform";
import { folderOf } from "../lib/ticket";
import { CopyLink, Linked } from "../ui/links";
import { Notice, Spinner, Switch } from "../ui/controls";
import { SyncNotice } from "./SyncNotice";
import { useDialogFocus } from "../lib/dialog";
import { useSignInAgain } from "../lib/signin";
import { friendlySyncError, needsSignIn } from "../lib/syncerror";
import { AddAccount, CalendarStep } from "./AddAccount";

const HOUR_PX = 48;

/** Below this an event has one line: the title, with the time beside it if it fits. */
const ONE_LINE_PX = 33;
/** From this there's room for the whole time range and the place. */
const ROOMY_PX = 62;

/** An event is never drawn shorter than this (seconds). */
const LEAST_S = 15 * 60;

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
      // Drawn at least this tall, so a moment without an end still needs room.
      ends[i] = Math.max(e.end, e.start + LEAST_S);
      lane.set(e, i);
    }
    for (const e of group) out.set(e, { lane: lane.get(e)!, of: ends.length });
    group = [];
  };
  for (const e of sorted) {
    if (group.length && e.start >= groupEnd) flush();
    group.push(e);
    groupEnd = Math.max(groupEnd, e.end, e.start + LEAST_S);
  }
  flush();
  return out;
}

/** An account whose calendar already shows up in Aru. */
function hasCalendar(a: Account) {
  return a.kind === "google" || a.has_calendar;
}

export function CalendarView({ open, onOpened, goSettings }: { /** From the notch's buttons: "new" adds an event, "connect" brings in a calendar. */ open?: string; onOpened: () => void; goSettings: () => void }) {
  const now = useNow(60_000);
  const [week, setWeek] = useState(() => mondayOf(Date.now()));
  const accounts = useCached("accounts", () => api.accounts());
  const [hidden, setHidden] = useJsonSetting<string[]>("calendar.hidden", []);
  // Google's public holidays, off until asked for (commands.rs, events_for).
  const [holidays, setHolidays] = useJsonSetting<boolean>("calendar.holidays", false);
  // Calendars other people share, off until asked for (the same place).
  const [shared, setShared] = useJsonSetting<boolean>("calendar.shared", false);
  const [enableLater, setEnableLater] = useJsonSetting<boolean>("calendar.enable_later", false);
  const mineOn = !hidden.includes(MY_EVENTS);
  const shown = [...(accounts.data ?? []).filter((a) => !hidden.includes(a.email)).map((a) => a.email), ...(mineOn ? [MY_EVENTS] : [])];
  const page = useCached<EventsPage>(`calendar:${week}:${shown.join(",")}${holidays ? ":holidays" : ""}${shared ? ":shared" : ""}`, () =>
    shown.length ? api.calendarEvents(shown, week / 1000, addDays(week, 7) / 1000) : Promise.resolve({ events: [], errors: {} }),
  );
  useEvent("calendar:changed", () => void page.reload());
  useEvent("accounts:changed", () => void accounts.reload());
  const [sel, setSel] = useState<CalEvent | null>(null);
  const [editing, setEditing] = useState<MyEvent | null>(null);
  const [enabling, setEnabling] = useState(false);
  const [exported, setExported] = useState<{ path: string } | { error: string } | null>(null);
  const grid = useRef<HTMLDivElement>(null);

  // Open scrolled to an hour before now (or 8 am).
  useEffect(() => {
    const h = new Date().getHours();
    grid.current?.scrollTo({ top: Math.max(0, (Math.min(h, 20) - 1) * HOUR_PX) });
  }, []);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const target = event.target;
      const typing =
        target instanceof HTMLElement &&
        target.closest("input, textarea, select, [contenteditable]:not([contenteditable='false'])") !== null;
      const shortcut = calendarShortcut(event.key, {
        typing,
        ctrlKey: event.ctrlKey,
        altKey: event.altKey,
        metaKey: event.metaKey,
      });
      // Not while an event card or the editor is open over the week.
      if (!shortcut || document.querySelector("[role=dialog]")) return;

      event.preventDefault();
      if (shortcut === "today") {
        setWeek(mondayOf(Date.now()));
      } else {
        setWeek((current) => addDays(current, shortcut === "previous-week" ? -7 : 7));
      }
    };

    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  // Calendar dates, not 24-hour steps: a daylight-saving week is 167 or
  // 169 hours long but still has 7 days that each start at midnight.
  const { days } = weekDays(week);
  const events = page.data?.events ?? [];
  const byDay = useMemo(
    () =>
      days.map((d) => {
        const s = d / 1000;
        const e = addDays(d, 1) / 1000;
        return {
          allDay: events.filter((x) => x.all_day && x.start < e && x.end > s),
          timed: events.filter((x) => !x.all_day && x.start < e && x.end > s),
        };
      }),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [events, week],
  );
  const today = startOfDay(now);
  const nowTop = wallHours(now, today) * HOUR_PX;
  const label = `${dayMonthShort(week)} – ${dayMonthShort(addDays(week, 6), true)}`;
  const linkUnavailable = Object.values(page.data?.errors ?? {}).includes("CALENDAR_LINK_UNAVAILABLE");
  const linked = (accounts.data ?? []).some(hasCalendar);
  // Only Google accounts come with a holiday calendar.
  const hasHolidays = (accounts.data ?? []).some((a) => a.kind === "google" && !hidden.includes(a.email));
  const others = page.data?.shared ?? [];
  const loaded = accounts.data !== undefined && accounts.data !== null;

  /** A new event at `startMs` (default: the next whole hour today, or 9 am on another week). */
  const newEvent = (startMs?: number) => {
    let s = startMs;
    if (s === undefined) {
      const thisWeek = week === mondayOf(Date.now());
      // Local hours: in a half-hour zone such as India, a whole UTC hour is :30.
      const n = new Date();
      s = thisWeek ? new Date(n.getFullYear(), n.getMonth(), n.getDate(), n.getHours() + 1).getTime() : atHalfHour(week, 18);
    }
    setEditing(blankEvent(s));
  };

  useEffect(() => {
    if (open === "new") newEvent();
    else if (open === "connect") setEnabling(true);
    else return;
    onOpened();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  const editSel = async (e: CalEvent) => {
    const id = myEventId(e);
    if (id === null) return;
    const ev = await api.myEventGet(id).catch(() => null);
    setSel(null);
    if (ev) setEditing(ev);
  };

  const exportMine = () =>
    api
      .myEventsExport()
      .then((path) => setExported({ path }))
      .catch((e) => setExported({ error: errText(e) }));

  return (
    <div className="cal">
      <header className="view-head">
        <h1>Calendar</h1>
        <div className="row">
          <button className="btn sm" onClick={() => setWeek(mondayOf(Date.now()))} disabled={week === mondayOf(now)} title="Back to this week (T)">
            This week
          </button>
          <button className="icon-btn" aria-label="Previous week" title="Previous week (←)" onClick={() => setWeek((w) => addDays(w, -7))}>
            <ChevronLeft />
          </button>
          <button className="icon-btn" aria-label="Next week" title="Next week (→)" onClick={() => setWeek((w) => addDays(w, 7))}>
            <ChevronRight />
          </button>
          <span className="cal-range num">{label}</span>
          {page.loading && <Spinner size={14} />}
        </div>
        <span className="grow" />
        <div className="cal-accts" role="group" aria-label="Show calendars">
          <button
            className={`cal-acct short ${mineOn ? "on" : ""}`}
            aria-pressed={mineOn}
            onClick={() => void setHidden(mineOn ? [...hidden, MY_EVENTS] : hidden.filter((h) => h !== MY_EVENTS))}
            title="Events you add in Aru, kept on this computer"
          >
            <i style={{ background: mineOn ? MY_COLOR : "transparent", borderColor: MY_COLOR }} />
            <span className="truncate">My events</span>
          </button>
          {(accounts.data ?? []).filter(hasCalendar).map((a) => {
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
          {hasHolidays && (
            <button
              className={`cal-acct short ${holidays ? "on" : ""}`}
              aria-pressed={holidays}
              onClick={() => void setHolidays(!holidays)}
              title={holidays ? "Hide public holidays" : "Show public holidays from Google Calendar"}
            >
              <i style={{ background: holidays ? HOLIDAY_COLOR : "transparent", borderColor: HOLIDAY_COLOR }} />
              <span className="truncate">Holidays</span>
            </button>
          )}
          {(others.length > 0 || shared) && (
            <button
              className={`cal-acct short ${shared ? "on" : ""}`}
              aria-pressed={shared}
              onClick={() => void setShared(!shared)}
              title={`${shared ? "Hide" : "Show"} calendars other people share with you${others.length ? `: ${others.join(", ")}` : ""}`}
            >
              <i style={{ background: shared ? SHARED_COLOR : "transparent", borderColor: SHARED_COLOR }} />
              <span className="truncate">Shared</span>
            </button>
          )}
          {loaded && !linked && enableLater && (
            <button className="btn ghost sm" onClick={() => setEnabling(true)} title="Show your Google or iCloud calendar here">
              <CalendarPlus /> Connect calendar
            </button>
          )}
        </div>
        <button className="icon-btn" aria-label="Export .ics" title="Export My events as an .ics file, for another calendar app" onClick={() => void exportMine()}>
          <Download />
        </button>
        <button className="btn primary sm" onClick={() => newEvent()}>
          <Plus /> New event
        </button>
      </header>
      {exported && (
        <Notice info={"path" in exported}>
          <span className="grow">{"path" in exported ? `My events are saved in ${folderOf(exported.path)}, as ${exported.path.split(/[\\/]/).pop()}` : exported.error}</span>
          {"path" in exported && (
            <button className="btn ghost sm" onClick={() => void api.showInFolder(exported.path).catch((e) => setExported({ error: errText(e) }))}>
              <FolderOpen /> Show in {FILE_MANAGER}
            </button>
          )}
          <button className="icon-btn" aria-label="Close" onClick={() => setExported(null)}>
            <X />
          </button>
        </Notice>
      )}
      {loaded && !linked && !linkUnavailable && !enableLater && (
        <div className="cal-enable" role="region" aria-label="Enable calendar">
          <CalendarPlus aria-hidden />
          <div className="grow">
            <b>See your Google or iCloud calendar here</b>
            <span className="faint">One click to start. Your own events below work either way and stay on this computer.</span>
          </div>
          <button className="btn primary" onClick={() => setEnabling(true)}>
            Enable calendar
          </button>
          <button className="btn ghost sm" onClick={() => void setEnableLater(true)}>
            Not now
          </button>
        </div>
      )}
      <Retry label="calendar data" sources={[accounts, page]} />
      {Object.entries(page.data?.errors ?? {}).map(([a, e]) => (
        <SyncNotice key={a} account={a} error={e} onSignedIn={() => void page.reload()} />
      ))}

      {loaded && !linked && enableLater && page.data && !events.length && !Object.keys(page.data.errors).length && (
        <Notice info>No calendar connected. Connect a calendar to see your events here.</Notice>
      )}
      <div className="week">
        <div className="week-head">
          <span />
          {days.map((d, i) => (
            <div key={d} className={`wday ${d === today ? "today" : d < today ? "gone" : ""}`} aria-current={d === today ? "date" : undefined}>
              <span className="faint">{weekdayShort(d)}</span>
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
                {h === 0 ? "" : dateText(new Date(2000, 0, 1, h), undefined, { hour: "numeric" })}
              </span>
            ))}
          </div>
          {days.map((d, i) => {
            const L = lanes(byDay[i].timed);
            return (
              <div
                key={d}
                className={`wcol ${d === today ? "today" : ""}`}
                style={{ height: 24 * HOUR_PX }}
                onMouseMove={(ev) => {
                  // The slot a click would fill, drawn by CSS (.wcol::after).
                  // Set on the element, so moving the mouse renders nothing.
                  const half = halfHourAt(ev);
                  ev.currentTarget.style.setProperty("--slot", `${(half * HOUR_PX) / 2}px`);
                  ev.currentTarget.dataset.slot = `+ ${time(atHalfHour(d, half))}`;
                }}
                onClick={(ev) => {
                  // Only a click on empty space: events stop here themselves.
                  if (ev.target === ev.currentTarget) newEvent(atHalfHour(d, halfHourAt(ev)));
                }}
              >
                {byDay[i].timed.map((e) => {
                  // Placed by wall-clock time, so the grid's hour labels stay
                  // right on a day that skips or repeats an hour.
                  const s = Math.max(e.start * 1000, d);
                  const top = wallHours(s, d) * HOUR_PX;
                  const h = Math.max(20, (wallHours(e.end * 1000, d) - wallHours(s, d)) * HOUR_PX - 2);
                  const { lane, of } = L.get(e)!;
                  const live = e.start * 1000 <= now && now < e.end * 1000;
                  return (
                    <button
                      key={e.account + e.id}
                      className={`ev ${live ? "live" : ""} ${e.end * 1000 < now ? "past" : ""} ${h < ONE_LINE_PX ? "one-line" : ""}`}
                      title={`${e.title || "(no title)"}\n${eventWhen(e)}${e.location ? `\n${e.location}` : ""}`}
                      style={{ top, height: h, left: `calc(${(lane / of) * 100}% + 2px)`, width: `calc(${100 / of}% - 4px)`, ["--c" as string]: e.color }}
                      onClick={() => setSel(e)}
                    >
                      <span className="ev-t truncate">{e.title || "(no title)"}</span>
                      <span className="ev-time num truncate">
                        {time(e.start * 1000)}
                        {h >= ROOMY_PX && ` – ${time(e.end * 1000)}`}
                      </span>
                      {h >= ROOMY_PX && e.location && <span className="ev-time truncate">{e.location}</span>}
                    </button>
                  );
                })}
                {d === today && <div className="now-line" style={{ top: nowTop }} role="img" aria-label="Now" />}
              </div>
            );
          })}
        </div>
      </div>
      {sel && <EventCard e={sel} onClose={() => setSel(null)} onEdit={myEventId(sel) !== null ? () => void editSel(sel) : undefined} />}
      {editing && (
        <EventEditor
          initial={editing}
          onClose={() => setEditing(null)}
          // A calendar you just added to shows again, or the event looks lost.
          onSaved={(to) => void (hidden.includes(to) && setHidden(hidden.filter((h) => h !== to)))}
        />
      )}
      {enabling && (
        <EnableCalendar
          accounts={accounts.data ?? []}
          onClose={() => setEnabling(false)}
          onDone={() => {
            setEnabling(false);
            void accounts.reload();
            void page.reload();
          }}
          goSettings={goSettings}
        />
      )}
    </div>
  );
}

const MY_COLOR = "#f2a93b";
const HOLIDAY_COLOR = "#5fd39a";
const SHARED_COLOR = "#8fa3b8";
const COLORS = ["#f2a93b", "#7c9cff", "#5fd39a", "#ff7eb6", "#b48cff", "#ff6b6b"];
const REPEATS: { value: MyEvent["repeat"]; label: string }[] = [
  { value: "", label: "Doesn't repeat" },
  { value: "daily", label: "Every day" },
  { value: "weekdays", label: "Every weekday (Mon–Fri)" },
  { value: "weekly", label: "Every week" },
  { value: "monthly", label: "Every month" },
  { value: "yearly", label: "Every year" },
];

/** Local midnight of `dayMs` plus `half` half-hours (DST-safe). */
function atHalfHour(dayMs: number, half: number) {
  const d = new Date(dayMs);
  return new Date(d.getFullYear(), d.getMonth(), d.getDate(), Math.floor(half / 2), (half % 2) * 30).getTime();
}

/** Which half-hour of the day (0 to 47) the pointer is over in a day column. */
function halfHourAt(ev: ReactMouseEvent<HTMLElement>): number {
  const y = ev.clientY - ev.currentTarget.getBoundingClientRect().top;
  return Math.max(0, Math.min(47, Math.floor(y / (HOUR_PX / 2))));
}

function blankEvent(startMs: number): MyEvent {
  const start = Math.floor(startMs / 1000);
  return { id: 0, title: "", start, end: start + 3600, all_day: false, link: "", location: "", notes: "", color: "", repeat: "" };
}

/** Escape closes a dialog, but not while the user is typing in it: that would throw the edit away. */
function typingInDialog(target: EventTarget | null): boolean {
  return (
    target instanceof HTMLElement &&
    (target.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName))
  );
}

/** `untouched`: nothing typed yet, so Escape closes it from a text box too. */
function useEscape(onClose: () => void, untouched = false) {
  useEffect(() => {
    const k = (ev: KeyboardEvent) => {
      if (ev.key === "Escape" && (untouched || !typingInDialog(ev.target))) onClose();
    };
    window.addEventListener("keydown", k);
    return () => window.removeEventListener("keydown", k);
  }, [onClose, untouched]);
}

const SAVE_TO_KEY = "aru.eventSaveTo";

/** Where a new event goes: last choice if still there, else the default Google calendar, else this computer. */
function pickSaveTo(googles: Account[]): string {
  const last = localStorage.getItem(SAVE_TO_KEY);
  if (last === MY_EVENTS) return MY_EVENTS;
  if (last && googles.some((a) => a.email === last)) return last;
  return (googles.find((a) => a.calendar_default) ?? googles[0])?.email ?? MY_EVENTS;
}

/** Add or change one of the user's own events. */
function EventEditor({ initial, onClose, onSaved }: { initial: MyEvent; onClose: () => void; onSaved: (to: string) => void }) {
  const s = toInputs(initial.start);
  const e = toInputs(initial.end);
  const lastDay = lastDayOf(initial);
  const [title, setTitle] = useState(initial.title);
  const [date, setDate] = useState(s.date);
  const [endDate, setEndDate] = useState(lastDay);
  const [from, setFrom] = useState(s.time);
  const [to, setTo] = useState(e.time);
  const [allDay, setAllDay] = useState(initial.all_day);
  const [link, setLink] = useState(initial.link);
  const [location, setLocation] = useState(initial.location);
  const [notes, setNotes] = useState(initial.notes);
  const [color, setColor] = useState(initial.color || MY_COLOR);
  const [repeat, setRepeat] = useState<MyEvent["repeat"]>(initial.repeat);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const [confirmDel, setConfirmDel] = useState(false);
  const editing = initial.id > 0;
  // New events can go to a Google account's calendar, or stay on this computer.
  const googles = useAsync(() => api.accounts().then((l) => l.filter((a) => a.kind === "google")), []);
  const [saveTo, setSaveTo] = useState<string | null>(null);
  const target = editing ? MY_EVENTS : (saveTo ?? pickSaveTo(googles.data ?? []));
  const [reauth, setReauth] = useState(false);
  const signIn = useSignInAgain(
    () => {
      setReauth(false);
      setErr(null);
    },
    // The button lives inside the message, so that stays while Aru waits.
    (why) => why && setErr(why),
  );

  // Moving the first day keeps the length: a birthday set back to 1998 is
  // still one day, not 28 years. (Half-typed years pass through here too.)
  const span = useRef(daysAfter(s.date, lastDay));
  const moveDate = (v: string) => {
    setDate(v);
    const last = dayPlus(v, span.current);
    if (last) setEndDate(last);
  };
  const moveLast = (v: string) => {
    setEndDate(v);
    if (v) span.current = daysAfter(date, v);
  };

  // Moving the start time keeps the length, like Google Calendar.
  const moveFrom = (v: string) => {
    const len = eventLength(date, from, to);
    setFrom(v);
    const ns = fromInputs(date, v);
    if (!Number.isNaN(ns) && len > 0) setTo(toInputs(ns + len).time);
  };

  // A click outside closes an untouched form, but never throws away typing.
  const typed =
    title !== initial.title || link !== initial.link || location !== initial.location || notes !== initial.notes || date !== s.date || endDate !== lastDay || from !== s.time || to !== e.time || allDay !== initial.all_day || repeat !== initial.repeat || color !== (initial.color || MY_COLOR);
  useEscape(onClose, !typed);
  const box = useDialogFocus<HTMLFormElement>();
  const length = eventLength(date, from, to);

  const save = async () => {
    if (busy) return;
    const { start, end } = editorTimes({ date, endDate, from, to, allDay });
    if (Number.isNaN(start) || Number.isNaN(end)) {
      const day = fromInputs(date, "00:00");
      const gone = !allDay && !Number.isNaN(day) && [from, to].find((t) => t && skippedTime(fromInputs(date, t), t));
      return setErr(gone ? `The clocks go forward that day, so ${gone} never comes. Pick another time.` : "Pick a date and time.");
    }
    setBusy(true);
    setErr(null);
    setReauth(false);
    try {
      if (target !== MY_EVENTS) {
        await api.gcalEventCreate(target, { title, start, end, all_day: allDay, link, location, notes, repeat });
      } else {
        await api.myEventSave({ ...initial, title, start, end, all_day: allDay, link, location, notes, color: color === MY_COLOR ? "" : color, repeat });
      }
      if (!editing) {
        try {
          localStorage.setItem(SAVE_TO_KEY, target);
        } catch {
          // The event was saved even if we can't remember the calendar.
        }
      }
      onSaved(target);
      onClose();
    } catch (x) {
      const t = errText(x);
      // Accounts signed in before 0.2.11 can read the calendar but not add to it.
      if (target !== MY_EVENTS && (needsSignIn(t) || /missing a permission/i.test(t))) {
        setReauth(true);
        setErr(`Aru needs your OK to add events to ${target}'s Google Calendar. Sign in again and tick every box, then press Save.`);
      } else setErr(friendlySyncError(t));
    } finally {
      setBusy(false);
    }
  };
  const remove = async () => {
    setBusy(true);
    try {
      await api.myEventDelete(initial.id);
      onClose();
    } catch (x) {
      setErr(errText(x));
      setBusy(false);
    }
  };

  return (
    <div className="scrim" onClick={() => !typed && onClose()}>
      <form
        ref={box}
        tabIndex={-1}
        className="ev-card ev-edit"
        role="dialog"
        aria-modal
        aria-label={editing ? "Edit event" : "New event"}
        onClick={(x) => x.stopPropagation()}
        onSubmit={(x) => {
          x.preventDefault();
          void save();
        }}
      >
        <div className="row">
          <i className="ev-swatch" style={{ background: color }} />
          <input className="field ev-title" value={title} onChange={(x) => setTitle(x.target.value)} placeholder="Add a title" aria-label="Title" autoFocus maxLength={300} />
          <button type="button" className="icon-btn" aria-label="Close" onClick={onClose}>
            <X />
          </button>
        </div>
        <div className="ev-when">
          <input className="field" type="date" value={date} onChange={(x) => moveDate(x.target.value)} aria-label={allDay ? "First day" : "Date"} required />
          {allDay ? (
            <>
              <span className="faint">to</span>
              <input className="field" type="date" value={endDate < date ? date : endDate} min={date} onChange={(x) => moveLast(x.target.value)} aria-label="Last day" />
            </>
          ) : (
            <>
              <input className="field" type="time" value={from} onChange={(x) => moveFrom(x.target.value)} aria-label="Starts" required />
              <span className="faint">to</span>
              <input className="field" type="time" value={to} onChange={(x) => setTo(x.target.value)} aria-label="Ends" required />
              {length > 0 && (
                <span className="faint num ev-len">
                  {lengthText(length)}
                  {to <= from ? ", ends next day" : ""}
                </span>
              )}
            </>
          )}
        </div>
        <div className="row ev-opts">
          <label className="row">
            <Switch on={allDay} onChange={setAllDay} label="All day" /> All day
          </label>
          <label className="row">
            <Repeat width={14} className="faint" aria-hidden />
            <select className="field" value={repeat} onChange={(x) => setRepeat(x.target.value as MyEvent["repeat"])} aria-label="Repeat">
              {REPEATS.map((r) => (
                <option key={r.value} value={r.value}>
                  {r.label}
                </option>
              ))}
            </select>
          </label>
        </div>
        <input className="field mono" value={link} onChange={(x) => setLink(x.target.value)} placeholder="Link (Meet, Zoom, a doc…)" aria-label="Link" spellCheck={false} />
        <input className="field" value={location} onChange={(x) => setLocation(x.target.value)} placeholder="Location" aria-label="Location" />
        <textarea className="field" rows={3} value={notes} onChange={(x) => setNotes(x.target.value)} placeholder="Notes" aria-label="Notes" />
        <div className="row ev-colors" role="radiogroup" aria-label="Colour">
          {target === MY_EVENTS && COLORS.map((c) => (
            <button key={c} type="button" role="radio" aria-checked={c === color} aria-label={c} className={`ev-color ${c === color ? "on" : ""}`} style={{ background: c }} onClick={() => setColor(c)} />
          ))}
          <span className="grow" />
          {editing || !(googles.data ?? []).length ? (
            <span className="faint">Saved on this computer</span>
          ) : (
            <label className="row faint ev-saveto">
              Save to
              <select className="field" value={target} onChange={(x) => {
                  setSaveTo(x.target.value);
                  // The last error was about the other place.
                  setErr(null);
                  setReauth(false);
                }} aria-label="Save to">
                {(googles.data ?? []).map((a) => (
                  <option key={a.email} value={a.email}>
                    Google Calendar: {a.email}
                  </option>
                ))}
                <option value={MY_EVENTS}>This computer only</option>
              </select>
            </label>
          )}
        </div>
        {editing && repeat && <span className="faint">Changes apply to every repeat.</span>}
        {err && (
          <Notice>
            {err}
            {reauth && (
              <>
                {" "}
                <button
                  type="button"
                  className="btn primary sm"
                  disabled={busy}
                  onClick={() => signIn.start(target)}
                >
                  {signIn.waiting ? "Open Google again" : "Sign in again"}
                </button>
              </>
            )}
          </Notice>
        )}
        <div className="row">
          <button className="btn primary" disabled={busy || !title.trim()}>
            {busy ? <Spinner size={14} /> : null} Save
          </button>
          <button type="button" className="btn ghost" onClick={onClose} disabled={busy}>
            Cancel
          </button>
          <span className="grow" />
          {editing &&
            (confirmDel ? (
              <button type="button" className="btn danger" onClick={() => void remove()} disabled={busy}>
                <Trash2 /> {repeat ? "Delete every repeat" : "Delete event"}
              </button>
            ) : (
              <button type="button" className="btn ghost" onClick={() => setConfirmDel(true)} disabled={busy}>
                <Trash2 /> Delete
              </button>
            ))}
        </div>
      </form>
    </div>
  );
}

/** One click to bring a calendar in: add an email account (with its
 *  calendar step) if there's none, else the calendar link for one. */
function EnableCalendar({ accounts, onClose, onDone, goSettings }: { accounts: Account[]; onClose: () => void; onDone: () => void; goSettings: () => void }) {
  useEscape(onClose);
  const box = useDialogFocus<HTMLDivElement>();
  const without = accounts.filter((a) => a.kind === "imap" && !a.has_calendar);
  const [pick, setPick] = useState<string | null>(without.length === 1 ? without[0].email : null);
  const [guess, setGuess] = useState<{ gmail: boolean; provider: string | null } | null>(null);
  useEffect(() => {
    if (!pick) return;
    let live = true;
    setGuess(null);
    void api
      .mailGuess(pick)
      .then((g) => live && setGuess({ gmail: g.gmail, provider: g.provider ?? null }))
      .catch(() => live && setGuess({ gmail: /@(gmail|googlemail)\.com$/i.test(pick), provider: null }));
    return () => {
      live = false;
    };
  }, [pick]);

  let body;
  if (accounts.length === 0) {
    body = (
      <>
        <p className="muted">Sign in with your email first (it takes a minute). Aru then opens the page with your calendar link and picks it up when you copy it.</p>
        <AddAccount first onAdded={onDone} onCancel={onClose} />
      </>
    );
  } else if (!pick) {
    body = without.length ? (
      <>
        <p className="muted">Which account's calendar?</p>
        <div className="enable-picks">
          {without.map((a) => (
            <button key={a.email} className="cal-acct on" onClick={() => setPick(a.email)}>
              <i style={{ background: a.color, borderColor: a.color }} />
              <span className="truncate">{a.email}</span>
            </button>
          ))}
        </div>
      </>
    ) : (
      <>
        <p className="muted">Your accounts' calendars are already here. To add another, add its email in Settings.</p>
        <div className="row">
          <button className="btn primary" onClick={goSettings}>
            Open Settings
          </button>
        </div>
      </>
    );
  } else if (!guess) {
    body = <Spinner />;
  } else {
    body = <CalendarStep email={pick} gmail={guess.gmail} provider={guess.provider} fresh={false} autoOpen onDone={onDone} />;
  }

  return (
    <div className="scrim" onClick={onClose}>
      <div ref={box} tabIndex={-1} className="ev-card enable-card" role="dialog" aria-modal aria-label="Enable calendar" onClick={(x) => x.stopPropagation()}>
        <div className="row">
          <CalendarPlus className="faint" aria-hidden />
          <h2 className="grow">Enable calendar</h2>
          <button className="icon-btn" aria-label="Close" onClick={onClose}>
            <X />
          </button>
        </div>
        {body}
      </div>
    </div>
  );
}

function isGoogleSite(link: string): boolean {
  try {
    const host = new URL(link).hostname;
    return host === "google.com" || host.endsWith(".google.com");
  } catch {
    return false;
  }
}

function EventCard({ e, onClose, onEdit }: { e: CalEvent; onClose: () => void; onEdit?: () => void }) {
  useEscape(onClose);
  const box = useDialogFocus<HTMLDivElement>();
  const now = useNow(30_000);
  const live = !e.all_day && e.start * 1000 <= now && now < e.end * 1000;
  const soon = !e.all_day && !live && e.start * 1000 > now && e.start * 1000 - now < 86_400_000;
  const join = meetingUrl(e);
  return (
    <div className="scrim" onClick={onClose}>
      <div ref={box} tabIndex={-1} className="ev-card" role="dialog" aria-modal aria-label={e.title || "(no title)"} onClick={(x) => x.stopPropagation()}>
        <div className="row">
          <i className="ev-swatch" style={{ background: e.color }} />
          <h2 className="grow">{e.title ? <Linked text={e.title} /> : "(no title)"}</h2>
          <button className="icon-btn" aria-label="Close" onClick={onClose} autoFocus>
            <X />
          </button>
        </div>
        <p className="muted">
          {eventWhen(e)}
          {live && <span className="ev-now"> · on now</span>}
          {soon && ` · ${relative(e.start * 1000, now)}`}
        </p>
        <p className="faint">{onEdit ? "My events · on this computer" : `${e.calendar ? `${e.calendar} · ` : ""}${e.account}`}</p>
        {e.location && (
          <p className="row">
            <MapPin width={15} className="faint" /> <span><Linked text={e.location} /></span>
          </p>
        )}
        {e.description && (
          <p className="ev-desc">
            <Linked text={eventDescriptionText(e.description)} />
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
          {isWebUrl(e.link) && e.link !== join && (
            <button className="btn" title={e.link} onClick={() => void openUrl(e.link)}>
              <ExternalLink /> {onEdit ? "Open link" : isGoogleSite(e.link) ? "Open in Google Calendar" : "Open event"}
            </button>
          )}
          {onEdit && (
            <>
              <span className="grow" />
              <button className="btn" onClick={onEdit}>
                <Pencil /> Edit
              </button>
            </>
          )}
        </div>
      </div>
    </div>
  );
}
