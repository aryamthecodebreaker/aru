/** Helpers for the user's own calendar events (My events). */
import { MY_EVENTS, type CalEvent } from "./api";

/** The database id of one of the user's own events, from its CalEvent id. */
export function myEventId(e: Pick<CalEvent, "account" | "id">): number | null {
  if (e.account !== MY_EVENTS) return null;
  const m = /^local:(\d+)@/.exec(e.id);
  return m ? Number(m[1]) : null;
}

const pad = (n: number) => String(n).padStart(2, "0");
/** "YYYY-MM-DD" and "HH:MM" in local time, for date and time inputs. */
export function toInputs(secs: number) {
  const d = new Date(secs * 1000);
  return { date: `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`, time: `${pad(d.getHours())}:${pad(d.getMinutes())}` };
}
/** Local date + time inputs back to unix secs (NaN if either is blank). */
export function fromInputs(date: string, t: string) {
  const [y, m, d] = date.split("-").map(Number);
  const [hh, mm] = (t || "00:00").split(":").map(Number);
  if (!y || !m || !d || Number.isNaN(hh) || Number.isNaN(mm)) return NaN;
  const at = new Date(y, m - 1, d, hh, mm);
  // A Date rolls Feb 30 into March and 99:99 into a later day; reject those.
  if (at.getFullYear() !== y || at.getMonth() !== m - 1 || at.getDate() !== d || at.getHours() !== hh || at.getMinutes() !== mm) return NaN;
  return Math.floor(at.getTime() / 1000);
}

/** Start/end secs from the editor fields. A timed event that ends at or
 *  before its start time runs past midnight; all-day events end the
 *  midnight after their last day. */
export function editorTimes(f: { date: string; endDate: string; from: string; to: string; allDay: boolean }): { start: number; end: number } {
  if (f.allDay) {
    const start = fromInputs(f.date, "00:00");
    const last = fromInputs(f.endDate || f.date, "00:00");
    const [y, m, d] = (f.endDate && last >= start ? f.endDate : f.date).split("-").map(Number);
    const end = Math.floor(new Date(y, m - 1, d + 1).getTime() / 1000);
    return { start, end };
  }
  const start = fromInputs(f.date, f.from);
  const to = f.to || "00:00";
  let end = fromInputs(f.date, to);
  if (end <= start) {
    const [y, m, d] = f.date.split("-").map(Number);
    const [hh, mm] = to.split(":").map(Number);
    end = Math.floor(new Date(y, m - 1, d + 1, hh, mm).getTime() / 1000);
  }
  return { start, end };
}

