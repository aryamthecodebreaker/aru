// Demo mode: the real Aru UI in a browser, against a fake backend. Every
// name, email and number here is made up. Loaded before src/main.tsx.
//
//   npm run demo   then open http://localhost:1420/dev/demo/ (main window)
//                  or http://localhost:1420/dev/demo/?w=notch (the notch)
//                  or ?w=overlay&mode=ruler|zoom|jump|crop (the screen tools)
//                  add ?fresh (or &fresh) for a brand-new install with the tour
//                  add ?nocal for mail accounts whose calendars aren't linked yet
//                  add ?strict to make a command with no fake answer throw
//                  add ?fixture=mail-offline|collision for a seeded scenario
//                  (window.__aruStep() moves it on; see scripts/demo-check.mjs)
//
// A command with no fake answer warns once in the console. New commands need
// an answer here; window plumbing goes in the null list near the bottom.
//
// Handy for UI work without Rust or a Windows PC, and for screenshots.
// In the console, window.__aruEmit("notch:hover", true) opens the board.
import { mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import { version } from "../../package.json";
import { IS_MAC } from "../../src/lib/platform";
import { dialogOpen, toolAnswers } from "./tools";

// ?fresh: a brand-new install (no settings, accounts or history, tour not done).
const FRESH = new URLSearchParams(location.search).has("fresh");
const NOW = Date.now();
let startersBusy = false;
const S = Math.floor(NOW / 1000);
const H = 3600;
const today0 = new Date(NOW).setHours(0, 0, 0, 0) / 1000;
const at = (dayOff: number, h: number, m = 0) => today0 + dayOff * 86400 + h * H + m * 60;

const svgArt = (a: string, b: string) =>
  "data:image/svg+xml;utf8," +
  encodeURIComponent(
    `<svg xmlns='http://www.w3.org/2000/svg' width='300' height='300'><defs><linearGradient id='g' x1='0' y1='0' x2='1' y2='1'><stop offset='0' stop-color='${a}'/><stop offset='1' stop-color='${b}'/></linearGradient></defs><rect width='300' height='300' fill='url(#g)'/><circle cx='210' cy='95' r='46' fill='rgba(255,255,255,.85)'/><path d='M0 230 Q80 170 150 215 T300 200 V300 H0Z' fill='rgba(0,0,0,.25)'/></svg>`,
  );

const ACCOUNTS = [
  { email: "alex@example.com", color: "#5aa9ff", needs_auth: false, calendar_default: true, kind: "imap", has_calendar: true },
  { email: "alex.studio@example.com", color: "#c58bff", needs_auth: false, calendar_default: false, kind: "imap", has_calendar: true },
];

const msg = (i: number, account: string, from_name: string, subject: string, snippet: string, minsAgo: number, unread = true, starred = false, att = false) => ({
  account, id: `m${i}`, thread_id: `t${i}`, from: `${from_name.toLowerCase().replace(/[^a-z]+/g, ".")}@example.com`, from_name, subject, snippet,
  date: NOW - minsAgo * 60_000, unread, starred, has_attachment: att,
});
const A = ACCOUNTS[0].email, B = ACCOUNTS[1].email;
const MAIL = [
  msg(1, A, "Maya Chen", "Q1 roadmap: final draft", "Attached the final draft. Can we lock it before Thursday's review? Two open questions on page 4.", 4, true, true, true),
  msg(2, B, "Halden Air", "Your trip to Lisbon is confirmed", "Booking HX4R2T · Fri 18 Dec · Seat 14A. Check-in opens 24 hours before departure.", 22),
  msg(3, A, "Jonah Park", "Design review moved to 3 PM", "Quick heads-up: the review is now at 3. Same room, same link. Bring the notch mockups!", 48),
  msg(4, A, "Northwind Payments", "Payout of ₹48,500 is on its way", "Your payout for invoice #2041 has been sent and should arrive within one business day.", 95),
  msg(5, B, "Sofia Reyes", "Weekend plans?", "Thinking a hike Saturday morning, then brunch. You in? I'll bring the good coffee.", 140, false),
  msg(6, A, "Studio Weekly", "5 ideas worth stealing this week", "A calmer inbox, kinder deadlines, and the one shortcut everyone forgot about.", 260, false),
  msg(7, A, "Dev Raman", "Re: launch checklist", "Ticked off the installer and the website copy. Video is the last thing on the list.", 380, false, true),
  msg(8, B, "Fieldnotes", "Your notebook order has shipped", "Three dotted notebooks are on the way. Track your parcel any time.", 520, false),
  msg(9, A, "Priya Nair", "Coffee next week?", "Back in town Tuesday. Same spot as last time?", 700, false),
  msg(10, A, "Cloudline", "Your December storage report", "You're using 42% of your plan. Nothing to do right now.", 900, false),
];

const EVENTS = [
  { title: "Daily standup", h: 10, m: 0, len: 15, cal: A, color: "#5aa9ff", meet: true },
  { title: "Focus: launch video", h: 11, m: 0, len: 90, cal: A, color: "#5aa9ff" },
  { title: "Lunch with Sofia", h: 13, m: 0, len: 60, cal: B, color: "#c58bff", loc: "Kaapi House" },
  { title: "Design review", h: 15, m: 0, len: 45, cal: A, color: "#5aa9ff", meet: true },
  { title: "Gym", h: 18, m: 30, len: 60, cal: B, color: "#c58bff" },
];
const ev = (i: number, day: number, e: (typeof EVENTS)[number]) => ({
  account: e.cal, calendar: e.cal === A ? "Work" : "Personal", color: e.color, id: `e${day}-${i}`, title: e.title,
  location: (e as { loc?: string }).loc ?? "", description: "", start: at(day, e.h, e.m), end: at(day, e.h, e.m) + e.len * 60, all_day: false,
  link: "", meet: (e as { meet?: boolean }).meet ? "https://meet.example.com/abc" : "",
});
// ?calls: a focus block on now plus two calls at 15:00 (try the clock at 14:50).
const CALLS = new URLSearchParams(location.search).has("calls");
const WEEK = [
  ...EVENTS.map((e, i) => ev(i, 0, e)),
  ...(CALLS
    ? [
        ev(20, 0, { title: "Focus block", h: 14, m: 0, len: 120, cal: A, color: "#5aa9ff" }),
        { ...ev(21, 0, { title: "Client check-in", h: 15, m: 0, len: 30, cal: B, color: "#c58bff", meet: true }), meet: "https://zoom.us/j/555" },
      ]
    : []),
  ev(10, 1, { title: "Investor update call", h: 11, m: 30, len: 30, cal: A, color: "#5aa9ff", meet: true }),
  ev(11, 1, { title: "Ship v0.3", h: 16, m: 0, len: 60, cal: A, color: "#5aa9ff" }),
  ev(12, 2, { title: "1:1 with Jonah", h: 10, m: 30, len: 30, cal: A, color: "#5aa9ff" }),
  ev(13, 2, { title: "Pottery class", h: 19, m: 0, len: 90, cal: B, color: "#c58bff" }),
  ev(14, 3, { title: "Team offsite planning", h: 14, m: 0, len: 120, cal: A, color: "#5aa9ff" }),
  ev(15, 4, { title: "Dentist", h: 9, m: 30, len: 45, cal: B, color: "#c58bff" }),
  ev(16, 4, { title: "Demo day", h: 17, m: 0, len: 90, cal: A, color: "#5aa9ff" }),
  { ...ev(17, 10, { title: "Flight to Lisbon", h: 7, m: 15, len: 180, cal: B, color: "#c58bff" }) },
];

// ?holidays: both accounts are Google's, which bring public holidays along.
const HOLIDAYS = new URLSearchParams(location.search).has("holidays");
if (HOLIDAYS) for (const a of ACCOUNTS) a.kind = "google";
const holidays = () =>
  HOLIDAYS && SETTINGS["calendar.holidays"] === "true"
    ? ["Christmas Eve", "Christmas", "Boxing Day"].map((title, i) => ({
        ...ev(30 + i, i, { title, h: 0, m: 0, len: 24 * 60, cal: A, color: "#5fd39a" }), calendar: "Holidays", all_day: true,
      }))
    : [];

const txn = (id: number, dayOff: number, amt: number, dir: "in" | "out", counterparty: string, category: string, currency = "INR") => ({
  id, account: A, msg_id: `x${id}`, date: at(dayOff, 9) , amount_minor: amt * 100, currency, direction: dir, counterparty, category, source: "email",
  subject: counterparty, period: null, hidden: false,
});
function daySummary(from: number, to: number) {
  const totals: Record<string, { currency: string; income_minor: number; spent_minor: number }> = {};
  for (const t of TXNS.filter((t: any) => !t.hidden && t.date >= from && t.date < to) as any[]) {
    const x = (totals[t.currency] ??= { currency: t.currency, income_minor: 0, spent_minor: 0 });
    if (t.direction === "in") x.income_minor += t.amount_minor;
    else x.spent_minor += t.amount_minor;
  }
  return { totals: Object.values(totals), categories: [] };
}

const TXNS = [
  txn(1, 0, 48500, "in", "Northwind Payments", "Payout"),
  txn(2, 0, 420, "out", "Kaapi House", "Food"),
  txn(3, -1, 1899, "out", "Streamly", "Subscriptions"),
  txn(4, -2, 12000, "in", "Client: Bluebird Co", "Invoices"),
  txn(5, -3, 3200, "out", "Metro Grocers", "Groceries"),
  txn(6, -4, 20, "out", "Claude Pro", "AI", "USD"),
  txn(7, -5, 2499, "out", "Halden Air", "Travel"),
  txn(8, -6, 26000, "in", "App store payout", "Payout"),
  txn(9, -7, 650, "out", "City Cabs", "Transport"),
];

const NOTE = `# Launch plan

- [x] Installer on GitHub Releases
- [x] Website copy
- [ ] Launch video
- [ ] Post on Friday

## Notch ideas
The notch is the **main** thing. The window is just more room.

> Glance first. Click second.
`;

const VAULT_TREE = [
  { name: "Projects", rel: "Projects", dir: true, children: [
    { name: "Launch plan", rel: "Projects/Launch plan.md", dir: false, children: [] },
    { name: "Roadmap 2027", rel: "Projects/Roadmap 2027.md", dir: false, children: [] },
    { name: "Website", rel: "Projects/Website.md", dir: false, children: [] },
  ] },
  { name: "Daily", rel: "Daily", dir: true, children: [
    { name: "2026-12-08", rel: "Daily/2026-12-08.md", dir: false, children: [] },
    { name: "2026-12-07", rel: "Daily/2026-12-07.md", dir: false, children: [] },
  ] },
  { name: "Reading list", rel: "Reading list.md", dir: false, children: [] },
  { name: "Ideas", rel: "Ideas.md", dir: false, children: [] },
];

const SETTINGS: Record<string, string> = {
  "agents.approve": "1",
  "notch.position": "center",
  "tour.done": "1",
  "notch.panel": "home",
  "vault.current": "C:/Users/alex/Notes",
  "weather.place": JSON.stringify({ name: "Lisbon", lat: 38.72, lon: -9.14 }),
  "snippets.on": "1",
  "snippets.items": JSON.stringify([
    { trigger: ";addr", text: "12 Harbour Lane, Lisbon" },
    { trigger: ";sig", text: "Thanks,\nAlex" },
    { trigger: ";mtg", text: "Does Tuesday at 3 PM work for you?" },
    { trigger: ";em", text: "alex@example.com" },
  ]),
  "links.items": JSON.stringify([
    { name: "Roadmap", url: "https://example.com/roadmap" },
    { name: "Analytics", url: "https://example.com/stats", chrome: "Profile 1" },
    { name: "Design files", url: "https://example.com/design" },
    { name: "Docs", url: "https://example.com/docs" },
  ]),
  "shelf.items": JSON.stringify([
    { kind: "file", value: "C:/Users/alex/Desktop/notch-hero.png", at: NOW - 60000 },
    { kind: "file", value: "C:/Users/alex/Documents/Q1 roadmap.pdf", at: NOW - 120000 },
    { kind: "text", value: "Glance first. Click second.", at: NOW - 300000 },
  ]),
  "color.recent": JSON.stringify(["#FFB23F", "#3B6CFF", "#0B0B0C", "#ECECEE", "#FF7A6B"]),
  "emoji.recent": JSON.stringify(["🚀", "✨", "☕", "🎉", "👀", "🔥"]),
  "message.text": "SHIP IT",
  "hydration.on": "1",
  "water.goal": "8",
  scratchpad: "Call Dev about the installer\nBuy coffee beans\nIdea: LED countdown to launch",
};

// Timers: mutable so starting, pausing and cancelling can be tried.
const TIMERS: any[] = [
  { id: 1, label: "Deep work", kind: "focus", duration_ms: 50 * 60000, ends_at: NOW + 32 * 60000 + 14000, paused_left: null, cycles: 2 },
  { id: 2, label: "Tea", kind: "timer", duration_ms: 4 * 60000, ends_at: NOW + 2 * 60000 + 41000, paused_left: null, cycles: 0 },
];

// Coding agents: mutable so the demo can play a permission request.
let judge = { mode: "manual", assist: false, session: null, cwd: null, history: [] };
const AGENTS: any[] = [
  { id: "a1", tool: "claude", project: "website", cwd: "C:/code/website", state: "waiting", prompt: "Make the hero load faster", note: "Allow Bash?", started: S - 900, since: S - 8, updated: S - 8,
    ask: { id: 1, tool: "Bash", detail: "npm run build && npx lighthouse http://localhost:4173", full: "npm run build && npx lighthouse http://localhost:4173", at: S - 8, until: S + 600, can_answer: true, kind: "tool", questions: [], always: { scope: "project", rules: [{ what: "Any command that starts with", value: "npm run" }, { what: "Any command that starts with", value: "npx lighthouse" }] } }, place: "terminal" },
  { id: "a2", tool: "claude", project: "aru", cwd: "C:/code/aru", state: "working", prompt: "Write tests for the money parser", note: null, started: S - 2400, since: S - 252, updated: S - 3, ask: null, place: "terminal" },
  { id: "a3", tool: "codex", project: "api", cwd: "C:/code/api", state: "working", prompt: null, note: null, started: S - 600, since: S - 95, updated: S - 5, ask: null, place: "window" },
  { id: "a4", tool: "claude", project: "notes", cwd: "C:/code/notes", state: "done", prompt: "Summarise this week's meetings", note: null, started: S - 4000, since: S - 1260, updated: S - 1260, ask: null, place: "app" },
  { id: "agy:a5", tool: "antigravity", project: "shop", cwd: "c:/code/shop", state: "working", prompt: "Add a dark mode toggle", note: null, started: S - 300, since: S - 300, updated: S - 40, ask: null },
];
function demoAnswered(id: number, state: string): boolean {
  const ag = AGENTS.find((x) => x.ask?.id === id);
  if (!ag) return false;
  Object.assign(ag, { ask: null, note: null, state, since: Math.floor(Date.now() / 1000) });
  agentsChanged();
  return true;
}
const agentsChanged = () => void emit("agents:changed", AGENTS.map((a) => ({ ...a })));

const mediaArt = svgArt("#ff8a3d", "#6a2cff");
// News: made-up sources and stories (example.com addresses only).
const NEWS = {
  on: true,
  sources: [
    { url: "https://riverside.example.com/rss", title: "Riverside Gazette", local: true },
    { url: "https://science.example.com/feed", title: "Science Weekly", local: false },
    { url: "https://wire.example.com/atom.xml", title: "Morning Wire", local: false },
  ],
  stories: [
    { id: "n1", source: "https://wire.example.com/atom.xml", title: "Breaking: Coastal rail line reopens a week early after repairs", link: "https://wire.example.com/a", published: S - 1500, kind: "breaking", seen_at: S - 1400 },
    { id: "n2", source: "https://science.example.com/feed", title: "Telescope spots a comet that will be visible without binoculars next month", link: "https://science.example.com/b", published: S - 5400, kind: "cool", seen_at: S - 5000 },
    { id: "n3", source: "https://science.example.com/feed", title: "Students build a robot that sorts recycling by sound", link: "https://science.example.com/c", published: S - 4 * 3600, kind: "cool", seen_at: S - 4 * 3600 },
    { id: "n4", source: "https://riverside.example.com/rss", title: "Library extends weekend hours through the winter holidays", link: "https://riverside.example.com/d", published: S - 2 * 3600, kind: "other", seen_at: S - 2 * 3600 },
    { id: "n5", source: "https://riverside.example.com/rss", title: "Farmers' market moves indoors to the old town hall", link: "https://riverside.example.com/e", published: S - 6 * 3600, kind: "other", seen_at: S - 6 * 3600 },
    { id: "n6", source: "https://riverside.example.com/rss", title: "New cycle path links the river walk to the station", link: "https://riverside.example.com/f", published: S - 20 * 3600, kind: "other", seen_at: S - 20 * 3600 },
    { id: "n7", source: "https://wire.example.com/atom.xml", title: "Markets steady ahead of holiday week", link: "https://wire.example.com/g", published: S - 3 * 3600, kind: "other", seen_at: S - 3 * 3600 },
  ],
  errors: {} as Record<string, string>,
  checked_at: S - 240 as number | null,
};
const newsNow = () => ({ ...NEWS, sources: NEWS.sources.map((x) => ({ ...x })), stories: [...NEWS.stories] });

// Windows notifications: made-up apps and messages.
const chatApp = { id: "Demo.Chat", name: "Chatter" };
const filesApp = { id: "Demo.Files", name: "Cloud Files" };
const demoIcon = (bg: string, path: string) => `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect width="64" height="64" rx="14" fill="${bg}"/><path d="${path}" fill="#fff"/></svg>`)}`;
const NOTIF_ICONS: Record<string, string> = {
  "Demo.Chat": demoIcon("#2f9e6e", "M14 16h36a4 4 0 0 1 4 4v20a4 4 0 0 1-4 4H30L18 54V44h-4a4 4 0 0 1-4-4V20a4 4 0 0 1 4-4z"),
  "Demo.Files": demoIcon("#3b6fd4", "M20 46a11 11 0 0 1-1-22 15 15 0 0 1 28-2 12 12 0 0 1-1 24z"),
};
const batteryNotice = { id: "Windows.SystemToast.Demo", name: "Power & Battery" };
const NOTIFS = {
  support: "ok",
  on: !FRESH,
  quiet: false,
  items: [
    { id: 3, app: chatApp, title: "Maya", body: "Are we still on for eight? I can bring the projector if you book the room.", at: S - 40 },
    { id: 2, app: filesApp, title: "Upload finished", body: "12 files are now in Holiday photos", at: S - 900 },
    { id: 1, app: chatApp, title: "Design team", body: "Leo: new icons are up", at: S - 5400 },
    { id: 4, app: batteryNotice, title: "Battery saver is on", body: "Some apps may not run in the background", at: S - 7200 },
  ],
  apps: [{ ...chatApp, shown: true, system: false }, { ...filesApp, shown: true, system: false }, { ...batteryNotice, shown: false, system: true }],
};
const notifsNow = () => ({ ...NOTIFS, apps: NOTIFS.apps.map((x) => ({ ...x })), items: NOTIFS.on ? NOTIFS.items.filter((i) => NOTIFS.apps.find((x) => x.id === i.app.id)?.shown) : [] });

const responses: Record<string, (a: any) => unknown> = {
  notifs_state: () => notifsNow(),
  notifs_set_on: (a: any) => { NOTIFS.on = !!a.on; return notifsNow(); },
  notifs_set_app: (a: any) => { for (const x of NOTIFS.apps) if (x.id === a.id) x.shown = !!a.shown; return notifsNow(); },
  notifs_dismiss: (a: any) => { NOTIFS.items = NOTIFS.items.filter((x) => !a.ids.includes(x.id)); return notifsNow(); },
  news_state: () => newsNow(),
  news_set_on: (a: any) => { NEWS.on = !!a.on; return newsNow(); },
  news_add_source: (a: any) => {
    const raw = String(a.url ?? "").trim();
    const url = /^https?:\/\//.test(raw) ? raw : `https://${raw}`;
    if (NEWS.sources.some((x) => x.url === url)) throw "You already follow that";
    let title = url;
    try { title = new URL(url).hostname.replace(/^www\./, ""); } catch { throw "That isn't a web address"; }
    NEWS.sources.push({ url, title, local: !!a.local });
    NEWS.on = true;
    return newsNow();
  },
  news_remove_source: (a: any) => { NEWS.sources = NEWS.sources.filter((x) => x.url !== a.url); NEWS.stories = NEWS.stories.filter((x) => x.source !== a.url); return newsNow(); },
  news_set_local: (a: any) => { for (const x of NEWS.sources) if (x.url === a.url) x.local = !!a.local; return newsNow(); },
  news_refresh: () => { NEWS.checked_at = Math.floor(Date.now() / 1000); return newsNow(); },
  judge_status: () => judge,
  judge_clear: () => { judge.history = []; return null; },
  judge_configure: (a) => {
    judge = { ...judge, mode: a.mode, assist: a.mode === "auto" ? judge.assist : a.mode === "assisted", session: a.session, cwd: a.cwd };
    return null;
  },
  agents_list: () => AGENTS.map((a) => ({ ...a })),
  agents_here: () => new URLSearchParams(location.search).get("here")?.split(",").filter(Boolean) ?? ["claude"],
  agents_decide: (a) => {
    const ag = AGENTS.find((x) => x.ask?.id === a.id);
    if (!ag) return false;
    Object.assign(ag, { ask: null, note: null, state: a.allow ? "working" : "done", since: Math.floor(Date.now() / 1000) });
    agentsChanged();
    return true;
  },
  agents_always: (a) => { w.__aruAnswered = { ...a, always: true }; return demoAnswered(a.id, "working"); },
  agents_answer: (a) => { w.__aruAnswered = a; return demoAnswered(a.id, "working"); },
  agents_answer_plan: (a) => { w.__aruAnswered = a; return demoAnswered(a.id, "working"); },
  agents_show: (a) => { w.__aruShown = a.id; return null; },
  codex_connect: () => { SETTINGS["agents.codex"] = "1"; void emit("settings:changed", ["agents.codex", "1"]); return null; },
  terminal_cat: () => SETTINGS["demo.cat"] === "1",
  terminal_cat_set: (a: any) => { SETTINGS["demo.cat"] = a.drawing ? "1" : "0"; return null; },
  agent_connect: (a: any) => { SETTINGS[`agents.${a.tool}_fresh`] = "1"; void emit("settings:changed", [`agents.${a.tool}_fresh`, "1"]); SETTINGS[`agents.${a.tool}`] = "1"; void emit("settings:changed", [`agents.${a.tool}`, "1"]); return null; },
  agent_disconnect: (a: any) => { SETTINGS[`agents.${a.tool}`] = "0"; void emit("settings:changed", [`agents.${a.tool}`, "0"]); return null; },
  codex_disconnect: () => { SETTINGS["agents.codex"] = "0"; void emit("settings:changed", ["agents.codex", "0"]); return null; },
  agents_hand_off: (a) => {
    const ag = AGENTS.find((x) => x.ask?.id === a.id);
    if (ag) ag.ask = { ...ag.ask, can_answer: false };
    agentsChanged();
    return null;
  },
  command_status: () => ({ hotkey: "auto", active: "Alt+Space", bind: null }),
  command_open: () => { void emit("notch:command", true); return null; },
  command_close: () => { void emit("notch:command", false); void emit("notch:hover", false); return null; },
  notch_open: () => { void emit("notch:hover", true); return null; },
  font_pick: () => null,
  launcher_apps: () => [
    { name: "Code editor", id: "demo.code" },
    { name: "Browser", id: "demo.browser" },
    { name: "Terminal", id: "demo.terminal" },
    { name: "Music", id: "demo.music" },
    { name: "Calculator", id: "demo.calc" },
  ],
  launcher_icon: (a: any) => NOTIF_ICONS[a.id] ?? null,
  launcher_open: () => null,
  chrome_profiles: () => [
    { dir: "Default", name: "Alex", email: "alex@example.com", color: "#1a73e8", picture: null },
    { dir: "Profile 1", name: "Studio", email: "alex.studio@example.com", color: "#a142f4", picture: null },
    { dir: "Profile 2", name: "Side projects", email: null, color: "#188038", picture: null },
  ],
  chrome_open: (a) => { console.log("chrome_open", JSON.stringify(a)); (window as any).__chromeOpened = a; return null; },
  agents_set_approve: (a) => { SETTINGS["agents.approve"] = a.on ? "1" : "0"; return null; },
  update_status: () => ({ current: version, ready: null, manual: null }),
  settings_all: () => SETTINGS,
  settings_set: (a) => { SETTINGS[a.key] = a.value; void emit("settings:changed", [a.key, a.value]); return null; },
  snippets_access: ({ ask }) => ask || new URLSearchParams(location.search).get("access") !== "no",
  waiting_alerts: ({ clear }) => (clear ? ((window as any).__aruWaiting = []) : (window as any).__aruWaiting ?? []),
  notch_shortcut: ({ value }) => {
    if (value === (window as any).__aruTakenKey) throw "That shortcut is already taken. Pick another.";
    SETTINGS["notch.hide_key"] = value;
    void emit("settings:changed", ["notch.hide_key", value]);
  },
  screens_info: () => ({
    screens: [
      { id: "built-in", name: "Built-in screen", main: true },
      { id: "desk", name: "DELL U2720Q", main: false },
    ],
    current: SETTINGS["notch.screen"] === "desk" ? "desk" : "built-in",
    follow_mouse: true,
    can_hide: true,
    can_stay_over: !IS_MAC,
    can_hide_key: true,
    hide_key_active: !!SETTINGS["notch.hide_key"] && SETTINGS["notch.hide_key"] !== "off",
  }),
  autostart_get: () => true,
  google_client_ready: () => (!FRESH && !(window as any).__aruNoGoogleKey),
  google_client_find: (a) => ((window as any).__aruKeyDownloaded && !a.not.includes("1-a.apps.googleusercontent.com") ? { id: "1-a.apps.googleusercontent.com", file: "client_secret_1-a.apps.googleusercontent.com.json" } : null),
  google_client_use: () => null,
  google_apis_off: () => ((window as any).__aruApisOff ? "https://console.cloud.google.com/flows/enableapi" : null),
  google_client_save: () => null,
  account_add_cancel: () => null,
  account_add: (a) => { if ((window as any).__aruClosedGoogle) { (window as any).__aruPages = ((window as any).__aruPages ?? 0) + 1; return new Promise((done) => { (window as any).__aruAllow = () => done(a.hint ?? "you@gmail.com"); }); } if ((window as any).__aruBlocked) throw "Sign-in didn't finish."; return a.hint ?? "you@gmail.com"; },
  mail_guess: (a) => {
    const d = String(a.email).split("@")[1]?.toLowerCase() ?? "";
    const ms = /^(outlook|hotmail|live|msn)\./.test(d);
    const gmail = d === "gmail.com";
    return {
      host: ms ? "outlook.office365.com" : gmail ? "imap.gmail.com" : `imap.${d}`,
      port: 993,
      app_password_url: gmail ? `https://myaccount.google.com/apppasswords?authuser=${encodeURIComponent(a.email)}` : null,
      gmail,
      provider: ms ? "Microsoft" : gmail ? "Google" : null,
      unsupported: ms ? "Microsoft no longer lets apps sign in to Outlook, Hotmail or Microsoft 365 mail with a password, so Aru can't read this inbox yet. Gmail, iCloud, Yahoo, Zoho and Fastmail all work." : null,
    };
  },
  // Demo: "wrong" in the password shows the error path.
  imap_account_add: (a) => {
    if (String(a.password).includes("wrong"))
      throw `Google didn't accept that password. Aru needs an app password, not your normal Gmail password, and it must be made while signed in as ${a.email}. Press Get an app password, check that account is the one shown at the top right, then copy the 16 letters.`;
    (window as any).__aruAdded = a;
    return a.email;
  },
  clipboard_app_password: () => (window as any).__aruClipboard ?? null,
  clipboard_calendar_link: () => (window as any).__aruCalClipboard ?? null,
  accounts_list: () => ACCOUNTS,
  mail_list: (a) => ({ messages: MAIL.filter((m) => a.accounts.includes(m.account)), pages: {}, errors: {} }),
  mail_last: () => null,
  mail_get: (a) => {
    const m = MAIL.find((x) => x.id === a.id)!;
    const pixel = m.id === "m6" ? `<img src="https://news.example.com/open.gif?u=alex" width="1" height="1" alt="">` : "";
    return { summary: m, to: m.account, cc: "", html: `<p>Hi Alex,</p><p>${m.snippet}</p><p>Thanks,<br>${m.from_name}</p>${pixel}`, text: m.snippet, attachments: m.has_attachment ? ["Q1-roadmap-final.pdf"] : [], web_url: "" };
  },
  mail_unread: () => [
    { account: A, primary: 3, inbox: 41, error: null },
    { account: B, primary: 1, inbox: 12, error: null },
  ],
  calendar_events: (a) => ({ events: [...(FRESH ? [] : WEEK), ...holidays(), ...((a.accounts as string[]).includes("local") ? myEvents() : [])], errors: {} }),
  calendar_upcoming: () => [...(FRESH ? [] : WEEK), ...holidays(), ...myEvents()],
  calendar_status: () => ({ checked: FRESH ? 1 : 3, hidden: 0, attention: [], refreshed_at: Math.floor(NOW / 1000) }),
  // Saving to Google Calendar: a signed-out (or pre-0.2.11) account needs a new sign-in first.
  gcal_event_create: (a) => {
    const acct = ACCOUNTS.find((x) => x.email === a.account);
    if (acct?.needs_auth) throw "Aru is missing a permission for this account. Sign in again and tick every box.";
    return null;
  },
  // My events: kept in memory (repeats show only their first time here).
  my_event_get: (a) => MINE.find((e) => e.id === a.id) ?? null,
  my_event_save: (a) => {
    const e = { ...a.event };
    if (!String(e.title).trim()) throw "Give the event a name.";
    if (e.end <= e.start) throw "The event has to end after it starts.";
    if (e.link && !String(e.link).includes("://")) e.link = `https://${e.link}`;
    if (e.id > 0) MINE.splice(MINE.findIndex((x) => x.id === e.id), 1, e);
    else MINE.push({ ...e, id: (e.id = MINE.length + 1) });
    void emit("calendar:changed", null);
    return e.id;
  },
  my_events_export: () => {
    if (!MINE.length) throw "You haven't added any events of your own yet.";
    return "C:\\Users\\you\\Downloads\\Aru events 2026-12-28.ics";
  },
  my_event_delete: (a) => {
    MINE.splice(MINE.findIndex((x) => x.id === a.id), 1);
    void emit("calendar:changed", null);
    return null;
  },
  // One day (Home's tile) adds up the demo rows for real; longer ranges keep the showcase numbers.
  money_summary: (a) => (a.to - a.from <= 2 * 86400 ? daySummary(a.from, a.to) : {
    totals: [{ currency: "INR", income_minor: 86500_00, spent_minor: 8669_00 }, { currency: "USD", income_minor: 0, spent_minor: 20_00 }],
    categories: [
      { category: "Payout", direction: "in", currency: "INR", amount_minor: 74500_00, count: 2 },
      { category: "Invoices", direction: "in", currency: "INR", amount_minor: 12000_00, count: 1 },
      { category: "Groceries", direction: "out", currency: "INR", amount_minor: 3200_00, count: 1 },
      { category: "Travel", direction: "out", currency: "INR", amount_minor: 2499_00, count: 1 },
      { category: "Subscriptions", direction: "out", currency: "INR", amount_minor: 1899_00, count: 1 },
      { category: "Transport", direction: "out", currency: "INR", amount_minor: 650_00, count: 1 },
      { category: "Food", direction: "out", currency: "INR", amount_minor: 420_00, count: 1 },
    ],
  }),
  money_list: () => TXNS,
  money_recent: () => TXNS,
  money_sync: () => [],
  subs_list: () => [
    { name: "Claude Pro", amount_minor: 20_00, currency: "USD", period: "month", last_charged: at(-4, 9), next_renewal: at(26, 9), charges: 6, ai: true, basis: "stated", dates: [at(-4, 9)] },
    { name: "Streamly", amount_minor: 1899_00, currency: "INR", period: "month", last_charged: at(-1, 9), next_renewal: at(29, 9), charges: 11, ai: false, basis: "repeated", dates: [at(-31, 9), at(-1, 9)] },
    { name: "Cloudline storage", amount_minor: 1300_00, currency: "INR", period: "year", last_charged: at(-80, 9), next_renewal: at(285, 9), charges: 2, ai: false, basis: "stated", dates: [at(-445, 9), at(-80, 9)] },
  ],
  usage_snapshot: () => ({
    claude: { five_hour: { used_percent: 38, resets_at: S + 2 * H + 1200, window_minutes: 300 }, weekly: { used_percent: 21, resets_at: S + 4 * 86400, window_minutes: 10080 }, read_at: S },
    codex: { five_hour: { used_percent: 12, resets_at: S + 3 * H, window_minutes: 300 }, weekly: { used_percent: 9, resets_at: S + 5 * 86400, window_minutes: 10080 }, read_at: S },
    claude_connected: true,
    claude_plan: "Max",
    antigravity: {
      today: { calls: 26, input: 1_598_000, output: 21_200, conversations: 3 },
      week: { calls: 337, input: 41_250_000, output: 474_500, conversations: 9 },
      last_used: S - 40 * 60,
    },
    t3code: new URLSearchParams(location.search).has("t3") ? [{ id: "cursor", name: "Grok Build", plan: null, windows: [{ label: "Monthly", used_percent: 27, resets_at: S + 12 * 86400, window_minutes: null }], read_at: S - 600 }] : [],
  }),
  claude_stats: () => ({
    today: { messages: 412, input: 1_820_000, output: 96_000, cache_read: 14_200_000, tool_calls: 388 },
    sessions_today: 7,
    // 16 weeks, like the real app: quiet at first, busier lately.
    days: Array.from({ length: 112 }, (_, i) => ({
      day: new Date(NOW - (111 - i) * 86400000).toISOString().slice(0, 10),
      messages: i >= 98 ? [120, 340, 280, 90, 0, 410, 380, 300, 520, 260, 180, 450, 390, 412][i - 98] : (i * 37) % 11 < 4 ? 0 : ((i * 53) % 9) * 20 + i * 2,
    })),
    streak: 9,
    active_days: 13,
    busiest: { day: new Date(NOW - 5 * 86400000).toISOString().slice(0, 10), messages: 520 },
    projects_today: [{ project: "aru", messages: 260 }, { project: "website", messages: 110 }, { project: "notes", messages: 42 }],
    projects_week: [{ project: "aru", messages: 1400 }, { project: "website", messages: 640 }, { project: "notes", messages: 210 }],
  }),
  clip_history: () => [
    { id: 1, text: "https://example.com/roadmap/q1", at: S - 40, pinned: false },
    { id: 2, text: "Does Tuesday at 3 PM work for you?", at: S - 300, pinned: true },
    { id: 3, text: "npm run build && npm run release", at: S - 900, pinned: false },
    { id: 4, text: "#FFB23F", at: S - 1500, pinned: false },
    { id: 5, text: "12 Harbour Lane, Lisbon", at: S - 4000, pinned: false },
    { id: 6, text: "Glance first. Click second.", at: S - 7000, pinned: false },
  ],
  clip_clean: () => null,
  media_now: () => ({ title: "Golden Hour Drive", artist: "Lumen Tide", album: "Coastline", app: "Spotify", playing: true, art: mediaArt, position_s: 84, duration_s: 214, can_seek: true }),
  ticket_save: () => "C:\\Users\\you\\Pictures\\Aru day ticket.png",
  screentime_day: () => [
    { app: "code", name: "Code editor", seconds: 10200 },
    { app: "browser", name: "Browser", seconds: 5400 },
    { app: "docs", name: "Documents", seconds: 3000 },
    { app: "figma", name: "Design tool", seconds: 2100 },
    { app: "music", name: "Music", seconds: 1500 },
    { app: "terminal", name: "Terminal", seconds: 840 },
  ],
  screentime_week: () => Array.from({ length: 7 }, (_, i) => ({ day: new Date(NOW - (6 - i) * 86400000).toISOString().slice(0, 10), seconds: i === 6 && (window as any).__aruScreen != null ? (window as any).__aruScreen : [5.2, 6.8, 4.1, 7.3, 6.0, 2.4, 6.4][i] * H })),
  fx_rates: () => ({ base: "EUR", date: "2026-12-09", fetched_at: S, rates: { EUR: 1, USD: 1.16, INR: 98.4, GBP: 0.86, JPY: 178.2, AUD: 1.77, CAD: 1.6, SGD: 1.52 } }),
  weather_get: () => ({
    place: "Lisbon", temp_c: 18, feels_c: 17, code: 1, label: "Mostly sunny", is_day: true, humidity: 62, wind_kmh: 12, rain_pct: 5,
    hours: Array.from({ length: 12 }, (_, i) => ({ time: new Date(NOW + i * 3600000).toISOString(), temp_c: [18, 19, 20, 20, 21, 20, 19, 17, 16, 15, 15, 14][i], code: i < 7 ? 1 : 2, rain_pct: i < 8 ? 5 : 20 })),
    days: Array.from({ length: 7 }, (_, i) => ({ date: new Date(NOW + i * 86400000).toISOString().slice(0, 10), max_c: [21, 20, 18, 17, 19, 22, 21][i], min_c: [13, 12, 11, 11, 12, 14, 13][i], code: [1, 2, 61, 3, 1, 0, 1][i] })),
    fetched_at: S,
  }),
  // A few real answers, including old names, so the city picker can be tried.
  weather_search: (a) => {
    const q = String(a.q ?? "").toLowerCase().replace(/[^a-z ]/g, " ").trim();
    const all = [
      { keys: ["bengaluru", "bangalore"], name: "Bengaluru, Karnataka, India", lat: 12.97, lon: 77.59 },
      { keys: ["mumbai", "bombay"], name: "Mumbai, Maharashtra, India", lat: 19.07, lon: 72.88 },
      { keys: ["london"], name: "London, England, United Kingdom", lat: 51.51, lon: -0.13 },
      { keys: ["london"], name: "London, Ontario, Canada", lat: 42.98, lon: -81.23 },
      { keys: ["lisbon", "lisboa"], name: "Lisbon, Portugal", lat: 38.72, lon: -9.14 },
    ];
    return all.filter((p) => p.keys.some((k) => k.startsWith(q.split(" ")[0]))).map(({ name, lat, lon }) => ({ name, lat, lon }));
  },
  notes_list: () => [
    { id: 1, body: "Launch Friday 🚀\nVideo, site, release notes.", pinned: true, updated: S - 600 },
    { id: 2, body: "Gift ideas\n- Film camera for Sofia\n- Pottery class voucher", pinned: false, updated: S - 86400 },
    { id: 3, body: "Book recs from Priya", pinned: false, updated: S - 3 * 86400 },
  ],
  timers_list: () => TIMERS.map((t) => ({ ...t })),
  screentime_clear: () => null,
  vault_list: () => [{ path: "C:/Users/alex/Notes", name: "Notes", exists: true }, { path: "C:/Users/alex/Work vault", name: "Work vault", exists: true }],
  vault_tree: () => VAULT_TREE,
  vault_read: () => NOTE,
  vault_search: (a) => NOTE.split("\n").filter((line) => line.toLowerCase().includes(String(a.q).toLowerCase())).map((line) => ({ rel: "Projects/Launch plan.md", line })),
  stats_now: () => ({ cpu: 14 + Math.random() * 8, mem_used: 9.6e9, mem_total: 16e9, disk_used: 312e9, disk_total: 512e9, battery: 86, charging: false, saver: false, net_down: 2.4e6 * (0.5 + Math.random()), net_up: 3.1e5 * (0.5 + Math.random()), uptime_secs: 5 * H + 1320 }),
  bluetooth_devices: () => [
    { id: "a", name: "Studio Headphones", battery: 80, parts: null },
    { id: "b", name: "Travel Buds", battery: 62, parts: "Left 62%, right 70%, case 45%" },
    { id: "c", name: "Desk Mouse", battery: 12, parts: null },
  ],
  audio_mixer: () => ({ volume: 0.62, muted: false, mic_muted: false, apps: [
    { pid: 1, name: "Spotify", volume: 0.8, muted: false, active: true },
    { pid: 2, name: "Browser", volume: 0.55, muted: false, active: true },
    { pid: 3, name: "Video call", volume: 1, muted: false, active: false },
  ] }),
  awake_get: () => 0,
  dark_mode_get: () => true,
  downloads_list: () => [
    { name: "Q1 roadmap.pdf", path: "C:/Users/alex/Downloads/Q1 roadmap.pdf", size: 2.4e6, modified: NOW - 600000, is_dir: false },
    { name: "boarding-pass.pdf", path: "C:/Users/alex/Downloads/boarding-pass.pdf", size: 180e3, modified: NOW - 3600000, is_dir: false },
    { name: "notch-hero.png", path: "C:/Users/alex/Downloads/notch-hero.png", size: 3.1e6, modified: NOW - 7200000, is_dir: false },
    { name: "Aru_0.3.0_x64-setup.exe", path: "C:/Users/alex/Downloads/Aru_0.3.0_x64-setup.exe", size: 6.2e6, modified: NOW - 86400000, is_dir: false },
  ],
  // Tools panel: one command, tool + action (answers in ./tools.ts).
  tool_call: (a: any) => {
    const f = TOOL_ANSWERS[`${a?.tool}:${a?.action}`];
    if (!f) throw `${a?.tool} has no action "${a?.action}" yet`;
    return f(a.args ?? {});
  },
  pick_files: dialogOpen,
};
const TOOL_ANSWERS = toolAnswers(SETTINGS);

// Answers for actions and the System panel's task manager. Each changes the
// in-memory state the real command would, so clicking through panels shows
// the result, and every name stays made up.
const timersChanged = () => {
  const list = TIMERS.map((t) => ({ ...t }));
  void emit("timers:changed", list);
  return list;
};
const CLIPS = responses.clip_history!(null) as any[];
const NOTES = responses.notes_list!(null) as any[];
const STARTUP = [
  { id: "hkcu:Music", name: "Music", command: "C:/Program Files/Music/music.exe --minimized", exe: "C:/Program Files/Music/music.exe", scope: "user", enabled: true, can_change: true },
  { id: "hkcu:Chat", name: "Team chat", command: "C:/Users/alex/AppData/Local/Chat/chat.exe", exe: null, scope: "user", enabled: false, can_change: true },
  { id: "hklm:Drivers", name: "Audio helper", command: "C:/Program Files/Audio/helper.exe", exe: null, scope: "machine", enabled: true, can_change: false },
];
let water = 5;
let restarting: any = null;
const tellRestart = (now: object) => (window as any).__aruEmit("procs:restart", (restarting = { ...restarting, ...now }));
const finishRestart = () => {
  setTimeout(() => tellRestart({ stage: "starting" }), 500);
  setTimeout(() => tellRestart({ stage: "done", why: `Restarted ${restarting.name} and cleared 340 MB of its cache.` }), 1500);
};
Object.assign(responses, {
  timer_start: (a: any) => {
    TIMERS.push({ id: Math.max(0, ...TIMERS.map((t) => t.id)) + 1, label: a.label, kind: a.kind, duration_ms: a.secs * 1000, ends_at: Date.now() + a.secs * 1000, paused_left: null, cycles: 0 });
    return timersChanged();
  },
  timer_action: (a: any) => {
    const i = TIMERS.findIndex((t) => t.id === a.id);
    if (i < 0) throw "That timer has already finished.";
    const t = TIMERS[i];
    if (a.action === "cancel") TIMERS.splice(i, 1);
    else if (a.action === "pause" && t.ends_at != null) Object.assign(t, { paused_left: Math.max(0, t.ends_at - Date.now()), ends_at: null });
    else if (a.action === "resume" && t.paused_left != null) Object.assign(t, { ends_at: Date.now() + t.paused_left, paused_left: null });
    return timersChanged();
  },
  water_add: (a: any) => ({ today: (water = Math.max(0, water + a.delta)), goal: 8 }),
  water_get: () => ({ today: water, goal: 8 }),
  clip_history: () => CLIPS.map((c) => ({ ...c })),
  clip_copy: (a: any) => { (window as any).__aruCopied = a.text; return null; },
  clip_delete: (a: any) => { CLIPS.splice(CLIPS.findIndex((c) => c.id === a.id) >>> 0, 1); return null; },
  clip_pin: (a: any) => { const c = CLIPS.find((x) => x.id === a.id); if (c) c.pinned = a.pinned; return null; },
  clip_clear: () => { for (let i = CLIPS.length - 1; i >= 0; i--) if (!CLIPS[i].pinned) CLIPS.splice(i, 1); return null; },
  notes_list: () => NOTES.map((n) => ({ ...n })),
  note_save: (a: any) => {
    const n = a.id != null ? NOTES.find((x) => x.id === a.id) : null;
    if (n) return Object.assign(n, { body: a.body, pinned: a.pinned, updated: Math.floor(Date.now() / 1000) }).id;
    const id = Math.max(0, ...NOTES.map((x) => x.id)) + 1;
    NOTES.unshift({ id, body: a.body, pinned: a.pinned, updated: Math.floor(Date.now() / 1000) });
    return id;
  },
  note_delete: (a: any) => { NOTES.splice(NOTES.findIndex((x) => x.id === a.id) >>> 0, 1); return null; },
  procs_snapshot: () => ({
    processes: 214,
    cpu_name: "Demo CPU 8-core",
    physical_cores: 8,
    cores: Array.from({ length: 8 }, (_, i) => ({ usage: [22, 9, 31, 4, 12, 7, 18, 3][i], mhz: 3200 })),
    groups: [
      { key: "browser", name: "Browser", exe: "C:/Program Files/Browser/browser.exe", pids: [4100, 4120, 4188], cpu: 6.2, mem: 1.4e9, disk: 2.1e5, app: true, critical: false, restart: true },
      { key: "code", name: "Code editor", exe: "C:/Program Files/Code/code.exe", pids: [5200, 5230], cpu: 3.8, mem: 9.2e8, disk: 6.4e4, app: true, critical: false, restart: true },
      { key: "aru", name: "Aru", exe: "C:/Program Files/Aru/aru.exe", pids: [6100], cpu: 0.4, mem: 1.1e8, disk: 0, app: true, critical: true, restart: false },
      { key: "music", name: "Music", exe: "C:/Program Files/Music/music.exe", pids: [7300], cpu: 1.1, mem: 2.6e8, disk: 0, app: true, critical: false, restart: true },
      { key: "search", name: "Search indexer", exe: null, pids: [880], cpu: 0.8, mem: 6.1e7, disk: 4.0e5, app: false, critical: false, restart: true },
      { key: "system", name: "System", exe: null, pids: [4], cpu: 0.6, mem: 1.2e7, disk: 1.0e5, app: false, critical: true, restart: false },
    ],
  }),
  // Browser closes at once, Code editor has unsaved work, and the indexer has no window.
  procs_restart: (a: any) => {
    const name = ({ browser: "Browser", code: "Code editor", music: "Music", search: "Search indexer" } as any)[a.key];
    restarting = { id: Date.now(), key: a.key, name, stage: "closing", why: "" };
    tellRestart({});
    if (a.key === "code") setTimeout(() => tellRestart({ stage: "asking", why: `${name} is still open, probably because it has unsaved work. If you restart it now, that work is lost.` }), 700);
    else if (a.key === "search") tellRestart({ stage: "sure", why: `${name} is working in the background and can't ask you to save. Anything it hasn't saved is lost.` });
    else finishRestart();
    return null;
  },
  procs_restart_answer: (a: any) => {
    (window as any).__aruAnswered = a.answer;
    if (a.answer === "yes") finishRestart();
    else if (a.answer === "wait") tellRestart({ stage: "waiting", why: `${restarting.name} restarts once you've saved and it closes.` });
    else (window as any).__aruEmit("procs:restart", (restarting = null));
    return null;
  },
  procs_restart_now: () => restarting,
  procs_end: (a: any) => { (window as any).__aruEnded = a.pids; return a.pids.length; },
  running_look: () => {
    const now = Math.floor(Date.now() / 1000);
    const p = (name: string, file: string, dir: string, by: string | null, more: object = {}) => ({
      key: `${dir}\\${file}`.toLowerCase(), name, file, exe: `${dir}\\${file}`, pids: [4000 + name.length], app: false, in_windows: dir.startsWith("C:\\Windows"), me: false,
      maker: { trust: "signed", name: by }, flags: [], commands: [`${dir}\\${file}`], since: Math.floor(NOW / 1000) - 8000, added: now - 40 * 86400, mic: false, camera: false, servers: [], ...more,
    });
    const programs = [
      p("Aru", "aru.exe", "C:\\Users\\alex\\AppData\\Local\\Aru", null, { me: true, maker: { trust: "unsigned", name: "Aru contributors" } }),
      p("Browser", "browser.exe", "C:\\Program Files\\Browser", "Example Browser Company", { app: true, pids: [4100, 4120, 4188], servers: ["203.0.113.7:443", "203.0.113.20:443", "[2001:db8::5]:443"] }),
      p("Video calls", "calls.exe", "C:\\Program Files\\Calls", "Example Calls Inc.", { app: true, mic: true, camera: true, servers: ["198.51.100.4:443"] }),
      p("Audio helper", "helper.exe", "C:\\Program Files\\Audio", "Example Audio Ltd"),
      p("Desktop Window Manager", "dwm.exe", "C:\\Windows\\System32", "Microsoft Corporation"),
      p("Host Process for Windows Services", "svchost.exe", "C:\\Windows\\System32", "Microsoft Corporation", { pids: Array.from({ length: 74 }, (_, i) => 900 + i), commands: ["C:\\Windows\\System32\\svchost.exe -k netsvcs -p"] }),
      ...((window as any).__aruEnded ? [] : [p("svchost", "svchost.exe", "C:\\Users\\alex\\AppData\\Local\\Temp\\a1", null, { ...((window as any).__aruReopened ? { pids: [7770], since: Math.floor(NOW / 1000) + 5 } : { pids: [6660] }), maker: { trust: "unsigned", name: null }, flags: ["pretends", "unsigned", "temp"], servers: ["192.0.2.66:8080"] })]),
      p("Little tool", "tool.exe", "C:\\Tools", null, { maker: { trust: "unsigned", name: "Sam Example" }, flags: ["unsigned"] }),
    ];
    return {
      programs, checking: 0,
      uses: [
        { what: "mic", name: "Video calls", exe: "C:\\Program Files\\Calls\\calls.exe", from: now - 900, to: null },
        { what: "camera", name: "Video calls", exe: "C:\\Program Files\\Calls\\calls.exe", from: now - 880, to: null },
        { what: "mic", name: "Browser", exe: "C:\\Program Files\\Browser\\browser.exe", from: now - 90000, to: now - 88000 },
      ],
    };
  },
  running_starters: (a: any) => {
    // Reading them all takes a moment, and must not start twice meanwhile.
    if (startersBusy) (window as any).__aruTwice = true;
    const now = Math.floor(Date.now() / 1000);
    const s = (id: string, name: string, how: string, by: string | null, more: object = {}) => ({
      id: `${how}|${id}`, name, how, when: how === "task" ? ["signin"] : [], command: `"C:\\Program Files\\${name}\\${id}.exe" /background`, exe: `C:\\Program Files\\${name}\\${id}.exe`, me: false, maker: { trust: "signed", name: by }, flags: [], added: now - 60 * 86400, ...more,
    });
    const all = [
      s("music", "Music", "signin", "Example Music AB"),
      s("audiosvc", "Audio helper", "service", "Example Audio Ltd"),
      s("update", "Browser updater", "task", "Example Browser Company", { when: ["signin", "time"] }),
      s("nightly", "Nightly sync", "task", "Microsoft Corporation", { exe: "C:\\Windows\\System32\\WindowsPowerShell\\v1.0\\powershell.exe", command: "powershell.exe -WindowStyle Hidden -File C:\\Users\\alex\\sync.ps1", when: ["time"], flags: ["script", "hidden"] }),
      s("wuauserv", "Windows Update", "service", "Microsoft Corporation"),
    ];
    if ((window as any).__aruNoStarters) throw "Task Scheduler didn't answer.";
    if (!a.fresh) return all;
    startersBusy = true;
    return new Promise((done) => setTimeout(() => ((startersBusy = false), done(all)), 300));
  },
  running_security: () => { (window as any).__aruSecurity = true; return null; },
  startup_apps_list: () => STARTUP.map((x) => ({ ...x })),
  startup_app_set: (a: any) => { const x = STARTUP.find((y) => y.id === a.id); if (!x?.can_change) throw "Windows doesn't let Aru change this one."; x.enabled = a.enabled; return null; },
  audio_set_master: () => null,
  audio_set_master_mute: () => null,
  audio_set_mic_mute: () => null,
  audio_set_app: () => null,
  audio_set_app_mute: () => null,
  awake_set: (a: any) => a.minutes,
  dark_mode_set: () => null,
  autostart_set: () => null,
  mail_modify: () => null,
  mail_open: (a) => ({ ...(responses.mail_get(a) as object), mark_read: MAIL.find((x) => x.id === a.id)!.unread }),
  mail_ahead: () => null,
  money_override: () => null,
  account_remove: (a: any) => { ACCOUNTS.splice(ACCOUNTS.findIndex((x) => x.email === a.email) >>> 0, 1); void emit("accounts:changed", null); return null; },
  account_set_calendar: (a: any) => { const x = ACCOUNTS.find((y) => y.email === a.email); if (x) x.has_calendar = true; return null; },
  weather_set_place: (a: any) => { SETTINGS["weather.place"] = JSON.stringify(a.place); void emit("settings:changed", ["weather.place", SETTINGS["weather.place"]]); return null; },
  vault_add: () => "C:/Users/alex/Work vault",
  vault_remove: () => null,
  vault_write: () => null,
  vault_create: () => null,
  claude_connect: () => null,
  claude_disconnect: () => null,
  image_convert: (a: any) => a.paths.map((src: string) => ({ src, out: src.replace(/\.[^.]+$/, `.${a.format}`), error: null })),
  notch_test_alert: () => null,
  // Words written for this demo, not from any real song.
  lyrics_now: () => {
    if (SETTINGS["lyrics.on"] !== "1") throw "Lyrics are off.";
    const m = responses.media_now!(null) as any;
    if (!m) return null;
    const words = ["Windows down along the bay", "Radio on low", "Every light a little gold", "Nowhere we should go", "", "Hold the wheel and hum with me", "Let the evening slow", "All the miles we haven't seen", "Waiting in the glow", "", "Golden hour, golden hour", "Stay a minute more", "Paint the road in amber light", "All along the shore"];
    const at = (i: number) => { const t = 62 + i * 5; return `[${String(Math.floor(t / 60)).padStart(2, "0")}:${String(t % 60).padStart(2, "0")}.00]`; };
    const found = m.title === "Golden Hour Drive";
    return { title: m.title, artist: m.artist, status: found ? "found" : "missing", synced: found ? words.map((w, i) => at(i) + w).join("\n") : null, plain: found ? words.join("\n") : null };
  },
  media_seek: (a: any) => {
    const m = { ...responses.media_now!(null) as any, position_s: a.seconds, at_ms: Date.now() };
    responses.media_now = () => ({ ...m });
    void emit("media:changed", { ...m });
    return null;
  },
  media_control: (a: any) => {
    const m = responses.media_now!(null) as any;
    const now = Date.now();
    if (m.playing && m.at_ms != null) m.position_s = Math.min(m.duration_s, m.position_s + (now - m.at_ms) / 1000);
    m.at_ms = now;
    if (a.action === "toggle") m.playing = !m.playing;
    responses.media_now = () => ({ ...m });
    void emit("media:changed", { ...m });
    return null;
  },
  update_check: () => responses.update_status!(null),
});
// Window and OS plumbing with nothing to show in a browser: deliberately null.
for (const c of ["notch_set_hit", "notch_hover_ack", "notch_drawn", "notch_panel", "notch_drag_start", "notch_arranging", "notch_typing", "open_main", "app_quit", "lock_pc", "file_open", "file_drag_out", "show_in_folder", "startup_apps_settings", "color_pick", "update_install"])
  responses[c] = () => null;

const MINE: any[] = [];
function myEvents() {
  return MINE.map((e) => ({ account: "local", calendar: "My events", color: e.color || "#f2a93b", id: `local:${e.id}@${e.start}`, title: e.title, location: e.location, description: e.notes, start: e.start, end: e.end, all_day: e.all_day, link: e.link, meet: /meet\.google\.com|zoom\.us|teams\.microsoft/.test(e.link) ? e.link : "" }));
}

// ?nocal: mail accounts whose calendars aren't linked yet.
if (new URLSearchParams(location.search).has("nocal")) for (const a of ACCOUNTS) a.has_calendar = false;

// ?signedout: Google signed the second account out (its 7-day Testing limit).
if (new URLSearchParams(location.search).has("signedout")) {
  const B2 = ACCOUNTS[1];
  B2.kind = "google";
  B2.needs_auth = true;
  const ml = responses.mail_list!, ce = responses.calendar_events!, mu = responses.mail_unread!, cs = responses.calendar_status!;
  responses.mail_list = (a) => ({ ...(ml(a) as object), errors: { [B2.email]: "SIGN_IN_AGAIN" } });
  responses.calendar_events = (a) => ({ ...(ce(a) as object), errors: { [B2.email]: "SIGN_IN_AGAIN" } });
  responses.mail_unread = (a) => (mu(a) as any[]).map((u) => (u.account === B2.email ? { ...u, error: "SIGN_IN_AGAIN" } : u));
  responses.calendar_status = () => ({ checked: 2, hidden: 0, attention: [{ account: B2.email, reason: "sign_in", detail: "", last_known: false }], refreshed_at: Math.floor(NOW / 1000) });
  responses.account_add = () => {
    B2.needs_auth = false;
    responses.mail_list = ml;
    responses.calendar_events = ce;
    responses.mail_unread = mu;
    responses.calendar_status = cs;
    return B2.email;
  };
}

// ?fixture=<name>: a seeded scenario for scripts/demo-check.mjs. Each one
// starts healthy and changes state when window.__aruStep() is called, so a
// check can capture before and after without sleeping.
const steps: (() => void)[] = [];
(window as any).__aruStep = () => steps.shift()?.();
const fixture = new URLSearchParams(location.search).get("fixture");
// A timer running out, as the Rust timer loop does it: the pill alert, then
// "timer:done" for the sound and the flash. Pomodoro flips phase.
const finishTimer = (t: any) => {
  const work = Number(SETTINGS["pomodoro.focus"]) || 25;
  const rest = Number(SETTINGS["pomodoro.break"]) || 5;
  const [title, body] = t.kind === "focus" ? ["Focus done", `Take a ${rest} minute break`] : t.kind === "break" ? ["Break over", "Back to focus"] : ["Timer done", t.label];
  void emit("notch:alert", { kind: "timer", title, body, art: null });
  void emit("timer:done", { ...t });
  if (t.kind === "timer") TIMERS.splice(TIMERS.indexOf(t), 1);
  else {
    const focus = t.kind === "break";
    Object.assign(t, { kind: focus ? "focus" : "break", duration_ms: (focus ? work : rest) * 60000, ends_at: Date.now() + (focus ? work : rest) * 60000, cycles: t.cycles + (focus ? 0 : 1) });
  }
  timersChanged();
};
(window as any).__aruFinishTimer = (id: number) => {
  const t = TIMERS.find((x) => x.id === id);
  if (t) finishTimer(t);
};
// Trying the demo by hand, timers really run out. The scripted checks
// (?strict) finish them on cue instead, so a long check isn't interrupted.
if (!new URLSearchParams(location.search).has("strict")) {
  window.setInterval(() => {
    for (const t of TIMERS.filter((x) => x.ends_at != null && x.ends_at <= Date.now())) finishTimer(t);
  }, 500);
}
if (fixture === "update-status") {
  const read = responses.update_status;
  responses.update_status = () => { throw "Status unavailable."; };
  steps.push(() => { responses.update_status = read; });
}
if (fixture === "update-retry") {
  const current = { current: version, ready: null, manual: null };
  const downloaded = { ...current, ready: "99.0.0" };
  let status: typeof current | typeof downloaded = current;
  let offline = true;
  responses.update_status = () => status;
  responses.update_check = () => {
    if (offline) {
      offline = false;
      throw "Couldn't reach GitHub.";
    }
    status = downloaded;
    return status;
  };
  responses.update_install = () => {
    status = current;
    throw "Installation canceled.";
  };
}
if (fixture === "vault-elsewhere") {
  // A note on a disk that another app can write to: __aruDisk.
  const w = window as unknown as { __aruDisk: string };
  w.__aruDisk = "# Plan\n\nfirst line";
  responses.vault_read = () => w.__aruDisk;
  responses.vault_write = (a: any) => {
    if (a.was != null && a.was !== w.__aruDisk && a.body !== w.__aruDisk) throw "CHANGED_ELSEWHERE";
    w.__aruDisk = a.body;
    return null;
  };
}
if (fixture === "note-retry") {
  const save = responses.note_save;
  responses.note_save = () => {
    responses.note_save = save;
    throw "Database busy";
  };
}
if (fixture === "mail-offline") {
  // Two healthy accounts, then both fail to sync.
  steps.push(() => {
    responses.mail_unread = () => ACCOUNTS.map((a) => ({ account: a.email, primary: 0, inbox: 0, error: "NETWORK" }));
    void emit("mail:unread", responses.mail_unread(null));
  });
}
if (fixture === "undelivered") {
  // P02: Allow is clicked but Claude never takes the answer (it stopped
  // waiting). The notch must not say it was sent. "aru" asks from the Claude
  // desktop app, where the hook runs alongside the app's prompt: it gets
  // Allow like a terminal request.
  responses.agents_decide = (a: any) => {
    const ag = AGENTS.find((x) => x.ask?.id === a.id);
    if (ag) ag.ask = { ...ag.ask, can_answer: false, why: "Claude didn't get this answer. Answer it where Claude is asking." };
    agentsChanged();
    return false;
  };
  const b = AGENTS.find((x) => x.id === "a2");
  Object.assign(b, { state: "waiting", note: "Allow Read?", ask: { id: 2, tool: "Read", detail: "C:/code/aru/notes.md", full: "C:/code/aru/notes.md", at: S, until: S + 600, can_answer: true, kind: "tool", questions: [] } });
}
if (fixture === "questions") {
  // P03: Claude asks two questions, has a plan ready in another session, and
  // Codex wants to run a command.
  const base = { at: S, until: S + 600, can_answer: true, questions: [] };
  Object.assign(AGENTS.find((x) => x.id === "a1"), { note: "Where should sessions be stored?", ask: { ...base, id: 11, tool: "AskUserQuestion", detail: "Where should sessions be stored?", full: "", kind: "question", questions: [
    { question: "Where should sessions be stored?", header: "Storage", multi: false, options: [{ label: "SQLite", description: "One file, nothing to run." }, { label: "Postgres", description: "Better for many users at once." }, { label: "In memory", description: "Gone after a restart." }] },
    { question: "What should sign-in support?", header: "Sign-in", multi: true, options: [{ label: "Email link", description: "No passwords to keep." }, { label: "Passkeys", description: "Face or fingerprint." }] },
  ] } });
  Object.assign(AGENTS.find((x) => x.id === "a2"), { state: "waiting", note: "Read its plan", ask: { ...base, id: 12, tool: "ExitPlanMode", detail: "Test the money parser", kind: "plan", full: "# Test the money parser\n\n1. Collect one sample receipt per shop.\n2. Write a test for each amount, date and currency.\n3. Fix what the tests turn up, one shop at a time.\n4. Run the whole suite before finishing." } });
  Object.assign(AGENTS.find((x) => x.id === "a3"), { state: "waiting", note: "Allow Bash?", ask: { ...base, id: 13, tool: "Bash", detail: "npm publish --dry-run", full: "npm publish --dry-run", kind: "tool" } });
}
if (fixture === "more-agents") {
  // P05: Copilot wants to change a file, Kilo to run a command, OpenCode asks something it can only
  // be told in its own window.
  AGENTS.splice(0, AGENTS.length,
    { id: "c1", tool: "copilot", project: "shop", cwd: "C:/code/shop", state: "waiting", prompt: "Fix the login page", note: "Allow Edit?", started: S - 90, since: S - 6, updated: S - 6, place: "window",
      ask: { id: 21, tool: "Edit", detail: "C:/code/shop/login.ts", full: "C:/code/shop/login.ts\n\n@@ -12,3 +12,3 @@\n   const user = await find(email)\n-  if (user) return\n+  if (!user) return null\n   return session(user)", at: S - 6, until: S + 600, can_answer: true, kind: "tool", questions: [] } },
    { id: "ses_1", tool: "opencode", project: "site", cwd: "C:/code/site", state: "waiting", prompt: "Add a footer", note: "Which links should it have?", started: S - 200, since: S - 20, updated: S - 20, ask: null, place: "window" },
    { id: "ses_2", tool: "opencode", project: "api", cwd: "C:/code/api", state: "working", prompt: "Speed up the tests", note: null, started: S - 40, since: S - 40, updated: S - 2, ask: null },
    { id: "ses_3", tool: "kilo", project: "blog", cwd: "C:/code/blog", state: "waiting", prompt: "Clean up the drafts", note: "Allow Bash?", started: S - 70, since: S - 4, updated: S - 4, place: "window",
      ask: { id: 22, tool: "Bash", detail: "rm -r drafts", full: "rm -r drafts", at: S - 4, until: S + 700, can_answer: true, kind: "tool", questions: [] } },
    { id: "c2", tool: "copilot", project: "docs", cwd: "C:/code/docs", state: "done", prompt: "Check the links", note: null, started: S - 700, since: S - 300, updated: S - 300, ask: null, place: "window" },
    { id: "agy:1", tool: "antigravity", project: "garden", cwd: "C:/code/garden", state: "waiting", prompt: "Plan the beds", note: "Allow Write?", started: S - 60, since: S - 3, updated: S - 3, place: "window",
      ask: { id: 23, tool: "Write", detail: "C:/code/garden/beds.md", full: "C:/code/garden/beds.md\n\nTomatoes by the wall", at: S - 3, until: S + 800, can_answer: true, kind: "tool", questions: [] } },
  );
}
if (fixture === "claude-files") {
  // P06: Claude Code isn't connected. Its sessions come from its own files.
  AGENTS.splice(0, AGENTS.length,
    { id: "s1", tool: "claude", project: "website", cwd: "C:/code/website", title: "Project thread", state: "working", prompt: "Write the release notes", note: null, started: S - 80, since: S - 80, updated: S - 80, ask: null, place: "app" },
    { id: "s2", tool: "claude", project: "Chat", cwd: "C:/data/scratch-workspaces/1/2/scratch-2026-12-09-e4", title: "Plan the garden", state: "done", prompt: "Which plants like shade?", note: null, started: S - 700, since: S - 300, updated: S - 300, ask: null },
    { id: "s3", tool: "claude", project: "shop", cwd: "C:/code/shop", title: null, state: "ready", prompt: null, note: null, started: S - 60, since: S - 60, updated: S - 60, ask: null, place: "terminal" },
  );
  const usage = responses.usage_snapshot(null);
  responses.usage_snapshot = () => ({ ...usage, claude: null, claude_connected: false });
}
if (fixture === "claude-connected") {
  // P06: connected by an older Aru, which left answering off without a word.
  delete SETTINGS["agents.approve"];
}
if (fixture === "claude-limit-old") {
  // P08: the last reading is from before the 5 hours started again. Nobody
  // waits, or that would have the limits' place on Home.
  for (const a of AGENTS) if (a.state === "waiting") a.state = "working";
  const usage = responses.usage_snapshot(null);
  responses.usage_snapshot = () => ({ ...usage, claude: { ...usage.claude, five_hour: { used_percent: 0, resets_at: null, window_minutes: 300, reset_passed: true }, read_at: S - 10 * 86400 } });
}
if (fixture === "collision") {
  // The review's case: agent A asks, a new song starts, agent B asks, then
  // A's wait runs out (A stays waiting, but only the terminal can answer it).
  const alertAsk = (project: string, detail: string) =>
    void emit("notch:alert", { kind: "agent-ask", title: `Claude asks · ${project}`, body: `Bash: ${detail}`, art: null });
  steps.push(() => {
    const a = AGENTS.find((x) => x.id === "a1");
    alertAsk(a.project, a.ask.detail);
  });
  steps.push(() => {
    responses.media_now = () => ({ title: "Second Song", artist: "Lumen Tide", album: "Coastline", app: "Spotify", playing: true, art: mediaArt, position_s: 0, duration_s: 200 });
    void emit("media:changed", responses.media_now(null));
    void emit("notch:alert", { kind: "media", title: "Second Song", body: "Lumen Tide", art: mediaArt });
  });
  steps.push(() => {
    const b = AGENTS.find((x) => x.id === "a2");
    const now = Math.floor(Date.now() / 1000);
    Object.assign(b, { state: "waiting", note: "Allow Bash?", since: now, ask: { id: 2, tool: "Bash", detail: "npm test", full: "npm test", at: now, until: now + 600, can_answer: true, kind: "tool", questions: [] } });
    agentsChanged();
    alertAsk(b.project, "npm test");
  });
  steps.push(() => {
    const a = AGENTS.find((x) => x.id === "a1");
    a.ask = { ...a.ask, can_answer: false };
    agentsChanged();
  });
}

if (FRESH) {
  NEWS.on = false;
  NEWS.sources = [];
  NEWS.stories = [];
  NEWS.checked_at = null;
  for (const k of Object.keys(SETTINGS)) delete SETTINGS[k];
  AGENTS.length = 0;
  ACCOUNTS.length = 0;
  TIMERS.length = 0;
}
const FRESH_EMPTY: Record<string, unknown> = {
  mail_list: { messages: [], pages: {}, errors: {} },
  mail_unread: [],
  money_summary: { totals: [], categories: [] },
  money_list: [],
  money_recent: [],
  subs_list: [],
  usage_snapshot: { claude: null, codex: null, claude_connected: false, claude_plan: null, antigravity: null },
  claude_stats: { today: { messages: 0, input: 0, output: 0, cache_read: 0, tool_calls: 0 }, sessions_today: 0, days: [], streak: 0, active_days: 0, busiest: null, projects_week: [], projects_today: [] },
  clip_history: [],
  notes_list: [],
  water_get: { today: 0, goal: 8 },
  vault_list: [],
  vault_tree: [],
  screentime_day: [],
  screentime_week: [],
  downloads_list: [],
  media_now: null,
  weather_get: null,
  update_status: { current: version, ready: null, manual: null },
};

// Commands that really do nothing in a browser (window plumbing the demo
// can't perform). Anything else without a fake answer is a missing fixture.
const NOOP_PREFIXES = ["plugin:window|", "plugin:webview|", "plugin:opener|", "plugin:dialog|"];
// ?strict: an unknown command throws (its name and the fixture, never its
// arguments), so the scenario checks fail instead of rendering a quietly
// empty panel. Without it, each unknown name is warned about once.
const STRICT = new URLSearchParams(location.search).has("strict");
const FIXTURE = FRESH ? "fresh" : new URLSearchParams(location.search).get("fixture") ?? "default";
const unknown = new Set<string>();
(window as any).__aruUnknown = unknown;
/** How often each command was asked, for checks that something stops. */
const calls: Record<string, number> = ((window as any).__aruCalls = {});

mockIPC(
  (cmd, args) => {
    calls[cmd] = (calls[cmd] ?? 0) + 1;
    if (FRESH && cmd in FRESH_EMPTY) return FRESH_EMPTY[cmd];
    const f = responses[cmd];
    if (f) return f(args);
    if (NOOP_PREFIXES.some((p) => cmd.startsWith(p))) return null;
    const first = !unknown.has(cmd);
    unknown.add(cmd);
    if (STRICT) throw new Error(`demo mock: no fake answer for "${cmd}" (fixture: ${FIXTURE})`);
    if (first) console.warn(`[demo] no fake answer for "${cmd}" (fixture: ${FIXTURE}); returning null`);
    return null;
  },
  { shouldMockEvents: true },
);
const w = window as any;
const which = new URLSearchParams(location.search).get("w");
const label = which === "notch" ? "notch" : which === "overlay" ? "tool-ovl-0" : "main";
w.__TAURI_INTERNALS__.metadata = { currentWindow: { label }, currentWebview: { windowLabel: label, label } };
// What the page listens to by now, for scripts/demo-check.mjs: an event sent before that is lost.
const hears: Set<string> = (w.__aruHears = new Set());
const invoke = w.__TAURI_INTERNALS__.invoke;
w.__TAURI_INTERNALS__.invoke = (cmd: string, args: any, options: unknown) => {
  if (cmd === "plugin:event|listen") hears.add(args.event);
  return invoke(cmd, args, options);
};
w.__aruEmit = (event: string, payload: unknown) => emit(event, payload);
w.__aruAgents = AGENTS;
w.__aruAgentsChanged = agentsChanged;
