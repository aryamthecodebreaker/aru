// The day ticket: today's numbers drawn as a train ticket, to save and share.
// Only counts go on it. Names of apps, projects, people and places stay off.
import type { AppTime, ClaudeStats, DayTotal } from "./api";
import { count, duration, isoDay } from "./format";
import { columns } from "./ledfont";

export type TicketLine = { label: string; value: string };
export type TicketInput = { now: number; week: DayTotal[]; apps: AppTime[]; claude: ClaudeStats | null };

/** Less than this isn't a day worth a ticket yet. */
const MIN_SECS = 5 * 60;

/** What there is to print, at most four lines; empty when the day has barely started. */
export function ticketLines({ now, week, apps, claude }: TicketInput): TicketLine[] {
  const out: TicketLine[] = [];
  const secs = week.find((d) => d.day === isoDay(now))?.seconds ?? 0;
  if (secs >= MIN_SECS) {
    out.push({ label: "At the screen", value: duration(secs) });
    const used = apps.filter((a) => a.seconds >= 60).length;
    if (used) out.push({ label: "Apps used", value: String(used) });
  }
  if (claude && claude.today.messages > 0) {
    out.push({ label: "Claude messages", value: count(claude.today.messages) });
    if (claude.streak > 1) out.push({ label: "Claude streak", value: `${claude.streak} days` });
  }
  return out;
}

export const TICKET_W = 1200;
export const TICKET_H = 630;
const STOCK = "#ffb23f";
const INK = "#17120a";
const FAINT = "rgba(23, 18, 10, 0.62)";
/** Where the stub tears off. */
const TEAR = 890;

/** Dots from the pill's own alphabet; returns how wide they came out. */
function dots(ctx: CanvasRenderingContext2D, text: string, x: number, y: number, pitch: number, on: string, off?: string) {
  const cols = columns(text);
  cols.forEach((col, i) =>
    col.forEach((lit, row) => {
      if (!lit && !off) return;
      ctx.fillStyle = lit ? on : off!;
      ctx.beginPath();
      ctx.arc(x + (i + 0.5) * pitch, y + (row + 0.5) * pitch, pitch * (lit ? 0.42 : 0.3), 0, Math.PI * 2);
      ctx.fill();
    }),
  );
  return cols.length * pitch;
}

export function drawTicket(ctx: CanvasRenderingContext2D, lines: TicketLine[], now: number, week: DayTotal[], cat: string, font: string) {
  const date = new Date(now);
  const day = (d: Date) => d.toLocaleDateString("en-GB", { weekday: "short" }).toUpperCase();
  const next = new Date(date.getFullYear(), date.getMonth(), date.getDate() + 1);
  const write = (text: string, x: number, y: number, size: number, weight = 500, fill = INK) => {
    ctx.font = `${weight} ${size}px ${font}`;
    ctx.fillStyle = fill;
    ctx.fillText(text, x, y);
  };

  ctx.fillStyle = "#0b0b0c";
  ctx.fillRect(0, 0, TICKET_W, TICKET_H);
  const [x0, y0, x1, y1, bite] = [50, 60, TICKET_W - 50, TICKET_H - 60, 22];
  ctx.fillStyle = STOCK;
  ctx.beginPath();
  ctx.roundRect(x0, y0, x1 - x0, y1 - y0, 22);
  ctx.fill();
  // Two bites where the stub tears off, and the perforation between them.
  ctx.fillStyle = "#0b0b0c";
  for (const y of [y0, y1]) {
    ctx.beginPath();
    ctx.arc(TEAR, y, bite, 0, Math.PI * 2);
    ctx.fill();
  }
  for (let y = y0 + bite + 14; y < y1 - bite; y += 18) {
    ctx.beginPath();
    ctx.arc(TEAR, y, 3.2, 0, Math.PI * 2);
    ctx.fill();
  }

  // The departure board: from today, to tomorrow.
  const left = x0 + 44;
  ctx.fillStyle = INK;
  ctx.beginPath();
  ctx.roundRect(left, y0 + 44, TEAR - 44 - left, 136, 12);
  ctx.fill();
  const board = `${day(date)} → ${day(next)}`;
  const pitch = 14;
  dots(ctx, board, left + (TEAR - 44 - left - columns(board).length * pitch) / 2, y0 + 44 + (136 - 7 * pitch) / 2, pitch, STOCK, "#33270f");

  // The day's numbers, two by two.
  const colW = (TEAR - 44 - left) / 2;
  lines.slice(0, 4).forEach((l, i) => {
    const x = left + (i % 2) * colW;
    const y = y0 + 226 + Math.floor(i / 2) * 112;
    write(l.label, x, y, 23, 500, FAINT);
    write(l.value, x, y + 56, 56, 600);
  });
  write("Made with Aru, free and open source · tryaru.app", left, y1 - 34, 21, 500, FAINT);

  // The stub: Dot, the date, and the last seven days as the bars of a barcode.
  const sx = TEAR + 38;
  const sw = x1 - 34 - sx;
  dots(ctx, cat, sx + (sw - 9 * 15) / 2, y0 + 48, 15, INK);
  ctx.textAlign = "center";
  write("Admit one day", sx + sw / 2, y0 + 208, 26, 600);
  write(date.toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric" }), sx + sw / 2, y0 + 242, 21, 500, FAINT);
  ctx.textAlign = "left";
  const most = Math.max(1, ...week.map((d) => d.seconds));
  const gap = 5;
  const lean = week.length ? (sw - gap * 20) / 21 : 0;
  ctx.fillStyle = INK;
  week.slice(-7).forEach((d, i) => {
    // Three lines a day; the busier the day, the thicker they are.
    for (let k = 0; k < 3; k++) {
      const w = lean * (0.25 + 0.75 * (k === 1 ? 1 - d.seconds / most / 2 : d.seconds / most));
      ctx.fillRect(sx + (i * 3 + k) * (lean + gap), y0 + 282, w, 150);
    }
  });
}

/** The name of the folder a saved ticket is in. Not always Pictures: a computer
 *  without one gets it in Downloads. */
export const folderOf = (path: string) => path.split(/[\\/]/).slice(-2)[0];
