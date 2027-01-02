// Typed wrappers over the Rust commands in src-tauri/src/commands.rs.
// Units: `secs` fields are unix seconds, `ms` fields are unix milliseconds.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

/** kind "imap": email + app password; "google": signed in through your own Google Cloud app. */
export type Account = { email: string; color: string; needs_auth: boolean; calendar_default: boolean; kind: "imap" | "google"; has_calendar: boolean };
export type MailGuess = {
  host: string;
  port: number;
  app_password_url: string | null;
  gmail: boolean;
  /** "Google", "iCloud", "Zoho"… when Aru knows who runs the server. */
  provider: string | null;
  /** Why this address can't work (Outlook/Microsoft), before any typing of passwords. */
  unsupported: string | null;
};

export type MessageSummary = {
  account: string;
  id: string;
  thread_id: string;
  from: string;
  from_name: string;
  subject: string;
  snippet: string;
  date: number; // ms
  unread: boolean;
  starred: boolean;
  has_attachment: boolean;
};
export type MailPage = { messages: MessageSummary[]; pages: Record<string, string>; errors: Record<string, string> };
export type FullMessage = {
  summary: MessageSummary;
  to: string;
  cc: string;
  html: string;
  text: string;
  attachments: string[];
  web_url: string;
  /** From mailOpen: still unread at the server, for the Inbox to mark. */
  mark_read?: boolean;
};
export type Unread = { account: string; primary: number; inbox: number; error: string | null };

export type CalEvent = {
  account: string;
  calendar: string;
  color: string;
  id: string;
  title: string;
  location: string;
  description: string;
  start: number; // secs
  end: number; // secs
  all_day: boolean;
  link: string;
  meet: string;
  /** From a calendar someone else shares with the account. */
  shared?: boolean;
};
/** One of the user's own events (kept on this computer). Times in secs. */
export type MyEvent = {
  id: number;
  title: string;
  start: number;
  end: number;
  all_day: boolean;
  link: string;
  location: string;
  notes: string;
  color: string;
  repeat: "" | "daily" | "weekdays" | "weekly" | "monthly" | "yearly";
};
/** The calendar name for the user's own events, in `calendar.hidden` and `CalEvent.account`. */
export const MY_EVENTS = "local";
/** Which calendars made it into the notch's last refresh. */
export type CalProblem = { account: string; reason: "sign_in" | "error"; detail: string; last_known: boolean };
export type CalStatus = { checked: number; hidden: number; attention: CalProblem[]; refreshed_at: number };
/** `shared`: names of the calendars other people share with these accounts. */
export type EventsPage = { events: CalEvent[]; errors: Record<string, string>; shared?: string[] };

export type Txn = {
  id: number;
  account: string;
  msg_id: string;
  date: number; // secs
  amount_minor: number;
  currency: string;
  direction: "in" | "out";
  counterparty: string;
  category: string;
  source: string;
  subject: string;
  period: string | null;
  hidden: boolean;
};
export type Totals = { currency: string; income_minor: number; spent_minor: number };
export type CategoryTotal = { category: string; direction: "in" | "out"; currency: string; amount_minor: number; count: number };
export type MoneySummary = { totals: Totals[]; categories: CategoryTotal[] };
export type Subscription = {
  name: string;
  amount_minor: number;
  currency: string;
  period: string;
  last_charged: number; // secs
  next_renewal: number; // secs
  charges: number;
  ai: boolean;
  /** stated: a receipt says it recurs. repeated: 2+ month-apart charges.
   *  possible: one month-apart pair, which may be two separate purchases. */
  basis: "stated" | "repeated" | "possible";
  /** Charge dates behind it (secs), oldest first. */
  dates: number[];
};
export type SyncResult = { account: string; scanned: number; added: number; complete: boolean };

export type UsageWindow = {
  used_percent: number;
  resets_at: number | null;
  window_minutes: number | null;
  /** The reset passed after the last reading: the 0% is inferred, not read. */
  reset_passed?: boolean;
};
export type Limits = { five_hour: UsageWindow | null; weekly: UsageWindow | null; read_at: number };
/** Google Antigravity activity from its own conversation files (it keeps no quota on disk). */
export type AgyTotals = { calls: number; input: number; output: number; conversations: number };
export type AntigravityUsage = { today: AgyTotals; week: AgyTotals; last_used: number | null };
export type UsageSnapshot = {
  claude: Limits | null;
  codex: Limits | null;
  claude_connected: boolean;
  claude_plan: string | null;
  antigravity?: AntigravityUsage | null;
  /** The other agents T3 Code runs, as it last read their plan limits. */
  t3code?: T3Plan[];
};
export type T3Plan = { id: string; name: string; plan: string | null; windows: (UsageWindow & { label: string })[]; read_at: number };

export type Counts = { messages: number; input: number; output: number; cache_read: number; tool_calls: number };
export type DayCount = { day: string; messages: number };
export type ProjectShare = { project: string; messages: number };
export type ClaudeStats = {
  today: Counts;
  sessions_today: number;
  days: DayCount[];
  streak: number;
  active_days: number;
  busiest: DayCount | null;
  projects_today: ProjectShare[];
  projects_week: ProjectShare[];
};

export type Clip = { id: number; text: string; at: number /* secs */; pinned: boolean };
export type NowPlaying = {
  can_seek?: boolean;
  title: string;
  artist: string;
  album: string;
  app: string;
  playing: boolean;
  art: string | null;
  position_s: number | null;
  duration_s: number | null;
  /** Playback speed, when it isn't normal. */
  rate?: number | null;
  /** When position_s was true (ms); see livePosition in lib/lyrics.ts. */
  at_ms?: number | null;
};
export type AppTime = { app: string; name: string; seconds: number };
export type DayTotal = { day: string; seconds: number };

export type Place = { name: string; lat: number; lon: number };
export type Weather = {
  place: string;
  temp_c: number;
  feels_c: number;
  code: number;
  label: string;
  is_day: boolean;
  humidity: number;
  wind_kmh: number;
  rain_pct: number;
  hours: { time: string; temp_c: number; code: number; rain_pct: number }[];
  days: { date: string; max_c: number; min_c: number; code: number }[];
  fetched_at: number;
};

export type Note = { id: number; body: string; pinned: boolean; updated: number /* secs */ };
export type Timer = {
  id: number;
  label: string;
  kind: "timer" | "focus" | "break";
  duration_ms: number;
  ends_at: number | null; // ms
  paused_left: number | null; // ms
  cycles: number;
};
export type Water = { today: number; goal: number };
export type VaultNode = { name: string; rel: string; dir: boolean; children: VaultNode[] };
export type VaultHit = { rel: string; line: string };
export type VaultInfo = { path: string; name: string; exists: boolean };

export type Stats = {
  cpu: number;
  mem_used: number;
  mem_total: number;
  disk_used: number;
  disk_total: number;
  battery: number | null;
  charging: boolean;
  /** Windows' battery saver (energy saver) is on. */
  saver: boolean;
  net_down: number;
  net_up: number;
  uptime_secs: number;
};
export type ProcGroup = {
  key: string;
  name: string;
  exe: string | null;
  pids: number[];
  cpu: number;
  mem: number;
  disk: number;
  app: boolean;
  critical: boolean;
  /** Can be closed and started again. */
  restart: boolean;
};
/** `sure` and `asking` wait for an answer (notch/restart.tsx). */
export type Restart = { id: number; key: string; name: string; stage: "sure" | "closing" | "asking" | "waiting" | "starting" | "done" | "failed"; why: string };
export type ProcSnapshot = { groups: ProcGroup[]; processes: number; cpu_name: string; cores: { usage: number; mhz: number }[]; physical_cores: number };
export type StartupItem = { id: string; name: string; command: string; exe: string | null; scope: string; enabled: boolean; can_change: boolean };
export type AppVolume = { pid: number; name: string; volume: number; muted: boolean; active: boolean };
/** A connected Bluetooth device; `battery` is 0 to 100. */
export type BluetoothDevice = { id: string; name: string; battery: number; parts: string | null };
/** A volume or brightness that just changed (event `notch:level`), in percent. */
export type Level = { kind: "volume" | "brightness"; value: number; muted: boolean };
export type Mixer = { volume: number; muted: boolean; mic_muted: boolean | null; apps: AppVolume[] };
export type Download = { name: string; path: string; size: number; modified: number /* ms */; is_dir: boolean };
export type Converted = { src: string; out: string | null; error: string | null };
export type Picked = { hex: string; r: number; g: number; b: number; x: number; y: number };
/** A font read from the app under the pointer (system/font.rs). */
export type FontInfo = { family: string; px: number | null; weight: number | null; italic: boolean; sample: string };
export type JudgeMode = "manual" | "assisted" | "auto";
export type JudgeDecision = { verdict: "Allow" | "Ask" | "Block"; rule_id: string; reason: string };
export type JudgeStatus = {
  mode: JudgeMode;
  /** Suggestions are on, also for when Auto ends. */
  assist: boolean;
  session: string | null;
  cwd: string | null;
  history: { at: number; decision: JudgeDecision; outcome: string }[];
};
export type AgentAsk = {
  judge?: JudgeDecision | null;
  id: number;
  tool: string;
  /** One line, for alerts and the board. */
  detail: string;
  /** The whole request as it will run (command, or file and change). */
  full: string;
  at: number;
  /** When the notch stops waiting and the terminal asks instead. */
  until: number;
  can_answer: boolean;
  /** Why the notch can't answer it (answer where Claude is asking). */
  why?: string | null;
  /** Allow or Deny a tool, answer Claude's questions, or start its plan. */
  kind: "tool" | "question" | "plan";
  questions: AgentQuestion[];
  /** What "Always allow" would cover; none when it isn't offered. */
  always?: AgentAlways | null;
};
export type AgentAlways = {
  /** Each rule in words: "Any command that starts with" + "npm run". */
  rules: { what: string; value: string }[];
  /** This session, this project (only you, or everyone in it), or everywhere. */
  scope: "session" | "project" | "team" | "everywhere";
};
export type AgentQuestion = {
  question: string;
  /** A word or two, such as "Database". */
  header: string;
  /** More than one choice can be picked. */
  multi: boolean;
  options: { label: string; description: string; preview?: string | null }[];
};
export type PlanChoice = "ask" | "edits" | "keep";
/** Dot as Claude Code's terminal draws it (terminal_cat.rs). */
export type DotDrawing = { name: string; color: string; poses: Record<"stand" | "step" | "blink" | "crouch" | "nap", string[]> };
export type AgentTool = "claude" | "codex" | "copilot" | "opencode" | "kilo" | "antigravity" | "t3code" | "zcode";
/** Each coding agent app's name as the notch shows it. */
export const AGENT_APP: Record<AgentTool, string> = { claude: "Claude", codex: "Codex", copilot: "Copilot", opencode: "OpenCode", kilo: "Kilo", antigravity: "Antigravity", t3code: "T3 Code", zcode: "ZCode" };
export type Agent = {
  id: string;
  tool: AgentTool;
  project: string;
  cwd: string;
  /** What the session is called, when it has a name of its own. */
  title?: string | null;
  state: "ready" | "working" | "waiting" | "done" | "failed";
  prompt: string | null;
  note: string | null;
  started: number;
  since: number;
  updated: number;
  ask: AgentAsk | null;
  /** What Aru can bring forward for this session; none when it can't. */
  place?: "terminal" | "app" | "window" | null;
  /** The agent app that runs it, when that is another one. */
  inside?: AgentTool | null;
};
/** What to call a session everywhere: its own name, else its folder. The
 *  alerts, which Rust writes, use the same. */
export const agentLabel = (a: Pick<Agent, "title" | "project">): string => a.title || a.project;
export type Alert = { kind: string; title: string; body: string; art: string | null; /** The app a Windows notification came from. */ from?: string | null; /** What it is about: a newer one about the same thing takes its place. */ about?: string | null };
export type HitRect = { x: number; y: number; w: number; h: number };
/** An app from the Start menu, for the command bar. */
/** `also`: other names it's found by, such as its name in English. */
export type LauncherApp = { name: string; id: string; also?: string[] };
/** A Google Chrome profile, read from Chrome's own files on this computer. */
export type ChromeProfile = { dir: string; name: string; email: string | null; color: string | null; picture: string | null };
/** The command bar shortcut setting ("auto", "off" or a chord) and the chord registered now. */
export type CommandStatus = {
  hotkey: string;
  active: string | null;
  /** On desktops where only the user can set a shortcut: what the key has to run. */
  bind?: string | null;
};

/** Tauri rejects with a plain string from Rust; normalise to a message. */
export function errText(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return "Something went wrong.";
}

/** The running version, and a newer one that's downloaded and ready. */
export type UpdateStatus = {
  current: string;
  ready: string | null;
  /** A newer release that has to be downloaded by hand. */
  manual: { version: string; url: string } | null;
};

const call = <T>(cmd: string, args?: Record<string, unknown>) => invoke<T>(cmd, args);

export type ScreensInfo = {
  /** Left to right. */
  screens: { id: string; name: string; main: boolean }[];
  /** The screen the notch is on. */
  current: string | null;
  follow_mouse: boolean;
  can_hide: boolean;
  /** "Stay on top of full screen" does something here. */
  can_stay_over: boolean;
  can_hide_key: boolean;
  hide_key_active: boolean;
};

export const api = {
  settingsAll: () => call<Record<string, string>>("settings_all"),
  settingsSet: (key: string, value: string) => call<void>("settings_set", { key, value }),
  waitingAlerts: (clear = false) => call<Alert[]>("waiting_alerts", { clear }),
  notchShortcut: (value: string) => call<void>("notch_shortcut", { value }),
  screensInfo: () => call<ScreensInfo>("screens_info"),
  /** Whether snippets may hear and press keys (a Mac asks). `ask` brings up its question. */
  snippetsAccess: (ask: boolean) => call<boolean>("snippets_access", { ask }),
  autostartGet: () => call<boolean>("autostart_get"),
  autostartSet: (on: boolean) => call<void>("autostart_set", { on }),
  updateStatus: () => call<UpdateStatus>("update_status"),
  /** Check GitHub now. Rejects when this copy can't update or GitHub can't be reached. */
  updateCheck: () => call<UpdateStatus>("update_check"),
  updateInstall: () => call<void>("update_install"),

  /** Can this account (none: a new one) go straight to Google's sign-in page? */
  googleClientReady: (email?: string) => call<boolean>("google_client_ready", { email: email ?? null }),
  googleClientSave: (idOrJson: string, secret: string, shared: boolean) => call<void>("google_client_save", { idOrJson, secret, shared }),
  /** A key in Downloads or on the clipboard that Aru doesn't have; it may be someone else's. `not`: ids to leave out. */
  googleClientFind: (not: string[]) => call<{ id: string; file: string | null } | null>("google_client_find", { not }),
  googleClientUse: (id: string, not: string[], shared: boolean) => call<void>("google_client_use", { id, not, shared }),
  /** Google's page to turn on Gmail and Calendar, if they're off for this account. */
  googleApisOff: (email: string) => call<string | null>("google_apis_off", { email }),
  accounts: () => call<Account[]>("accounts_list"),
  /** `fresh`: sign in with the key that was just made. */
  accountAddCancel: () => call<void>("account_add_cancel"),
  accountAdd: (hint?: string, fresh = false) => call<string>("account_add", { hint: hint ?? null, fresh }),
  accountRemove: (email: string) => call<void>("account_remove", { email }),
  mailGuess: (email: string) => call<MailGuess>("mail_guess", { email }),
  imapAccountAdd: (email: string, password: string, host: string | null, port: number | null, calendar: string | null) =>
    call<string>("imap_account_add", { email, password, host, port, calendar }),
  accountSetCalendar: (email: string, url: string) => call<void>("account_set_calendar", { email, url }),
  clipboardAppPassword: () => call<string | null>("clipboard_app_password"),
  clipboardCalendarLink: () => call<string | null>("clipboard_calendar_link"),

  /** `limit`: messages per account when a full page (25) isn't needed. */
  mailList: (accounts: string[], q: string, pages: Record<string, string>, limit?: number) => call<MailPage>("mail_list", { accounts, q, pages, limit: limit ?? null }),
  mailLast: (accounts: string[], q: string) => call<MailPage | null>("mail_last", { accounts, q }),
  mailGet: (account: string, id: string) => call<FullMessage>("mail_get", { account, id }),
  mailModify: (account: string, id: string, add: string[], remove: string[]) => call<void>("mail_modify", { account, id, add, remove }),
  mailUnread: () => call<Unread[]>("mail_unread"),
  mailOpen: (account: string, id: string) => call<FullMessage>("mail_open", { account, id }),
  mailAhead: (account: string, id: string) => call<FullMessage | null>("mail_ahead", { account, id }),

  calendarEvents: (accounts: string[], from: number, to: number) => call<EventsPage>("calendar_events", { accounts, from, to }),
  calendarUpcoming: () => call<CalEvent[]>("calendar_upcoming"),
  calendarStatus: () => call<CalStatus>("calendar_status"),
  myEventGet: (id: number) => call<MyEvent | null>("my_event_get", { id }),
  myEventSave: (event: MyEvent) => call<number>("my_event_save", { event }),
  /** Every one of My events as an iCalendar file in Downloads; returns where. */
  myEventsExport: () => call<string>("my_events_export"),
  myEventDelete: (id: number) => call<void>("my_event_delete", { id }),
  /** Save a new event to a Google account's main calendar. */
  gcalEventCreate: (account: string, event: Pick<MyEvent, "title" | "start" | "end" | "all_day" | "link" | "location" | "notes" | "repeat">) =>
    call<void>("gcal_event_create", { account, event }),

  moneySync: () => call<SyncResult[]>("money_sync"),
  moneySummary: (from: number, to: number) => call<MoneySummary>("money_summary", { from, to }),
  moneyList: (from: number, to: number) => call<Txn[]>("money_list", { from, to }),
  moneyRecent: (limit: number) => call<Txn[]>("money_recent", { limit }),
  moneyOverride: (id: number, category: string, direction: string, hidden: boolean) =>
    call<void>("money_override", { id, category, direction, hidden }),
  subs: () => call<Subscription[]>("subs_list"),

  usage: () => call<UsageSnapshot>("usage_snapshot"),
  claudeConnect: () => call<void>("claude_connect"),
  claudeDisconnect: () => call<void>("claude_disconnect"),
  claudeStats: () => call<ClaudeStats>("claude_stats"),
  judgeStatus: () => call<JudgeStatus>("judge_status"),
  judgeConfigure: (mode: JudgeMode, agent?: Agent) =>
    call<void>("judge_configure", { mode, session: agent?.id ?? null, cwd: agent?.cwd ?? null }),
  judgeClear: () => call<void>("judge_clear"),
  agents: () => call<Agent[]>("agents_list"),
  agentsDecide: (id: number, allow: boolean) => call<boolean>("agents_decide", { id, allow }),
  agentsAlways: (id: number) => call<boolean>("agents_always", { id }),
  agentsHandOff: (id: number) => call<void>("agents_hand_off", { id }),
  agentsAnswer: (id: number, answers: Record<string, string[]>) => call<boolean>("agents_answer", { id, answers }),
  agentsAnswerPlan: (id: number, choice: PlanChoice, note: string) => call<boolean>("agents_answer_plan", { id, choice, note }),
  agentsShow: (id: string) => call<void>("agents_show", { id }),
  /** Agents run on this computer that can be answered from the notch. */
  agentsHere: () => call<AgentTool[]>("agents_here"),
  codexConnect: () => call<void>("codex_connect"),
  codexDisconnect: () => call<void>("codex_disconnect"),
  terminalCat: () => call<boolean>("terminal_cat"),
  /** Dot as drawn, or null to take it out of the terminal. */
  terminalCatSet: (drawing: DotDrawing | null) => call<void>("terminal_cat_set", { drawing }),
  agentConnect: (tool: "copilot" | "antigravity" | "opencode" | "kilo") => call<void>("agent_connect", { tool }),
  agentDisconnect: (tool: "copilot" | "antigravity" | "opencode" | "kilo") => call<void>("agent_disconnect", { tool }),
  agentsSetApprove: (on: boolean, hold?: number) => call<void>("agents_set_approve", { on, hold: hold ?? null }),

  clipHistory: () => call<Clip[]>("clip_history"),
  clipCopy: (text: string) => call<void>("clip_copy", { text }),
  clipClean: (text: string) => call<string | null>("clip_clean", { text }),
  clipDelete: (id: number) => call<void>("clip_delete", { id }),
  clipPin: (id: number, pinned: boolean) => call<void>("clip_pin", { id, pinned }),
  clipClear: () => call<void>("clip_clear"),

  mediaNow: () => call<NowPlaying | null>("media_now"),
  /** Lyrics for what's playing; fails while they're off (`lyrics.on`). */
  lyrics: () => call<import("./lyrics").Lyrics | null>("lyrics_now"),
  mediaSeek: (track: string, seconds: number) => call<void>("media_seek", { track, seconds }),
  mediaControl: (action: "toggle" | "next" | "prev") => call<void>("media_control", { action }),

  screentimeDay: (day: string) => call<AppTime[]>("screentime_day", { day }),
  screentimeWeek: (day: string) => call<DayTotal[]>("screentime_week", { day }),
  screentimeClear: () => call<void>("screentime_clear"),

  fxRates: () => call<import("./convert").Rates | null>("fx_rates"),
  weather: (force = false) => call<Weather | null>("weather_get", { force }),
  weatherSearch: (q: string) => call<Place[]>("weather_search", { q }),
  weatherSetPlace: (place: Place) => call<void>("weather_set_place", { place }),

  news: () => call<import("./news").NewsState>("news_state"),
  newsSetOn: (on: boolean) => call<import("./news").NewsState>("news_set_on", { on }),
  newsAddSource: (url: string, local: boolean) => call<import("./news").NewsState>("news_add_source", { url, local }),
  newsRemoveSource: (url: string) => call<import("./news").NewsState>("news_remove_source", { url }),
  newsSetLocal: (url: string, local: boolean) => call<import("./news").NewsState>("news_set_local", { url, local }),
  newsRefresh: () => call<import("./news").NewsState>("news_refresh"),

  notifs: () => call<import("./notifs").NotifState>("notifs_state"),
  notifsSetOn: (on: boolean) => call<import("./notifs").NotifState>("notifs_set_on", { on }),
  notifsSetApp: (id: string, shown: boolean) => call<import("./notifs").NotifState>("notifs_set_app", { id, shown }),
  notifsDismiss: (ids: number[]) => call<import("./notifs").NotifState>("notifs_dismiss", { ids }),

  notes: () => call<Note[]>("notes_list"),
  noteSave: (id: number | null, body: string, pinned: boolean) => call<number>("note_save", { id, body, pinned }),
  noteDelete: (id: number) => call<void>("note_delete", { id }),

  timers: () => call<Timer[]>("timers_list"),
  timerStart: (label: string, kind: Timer["kind"], secs: number) => call<Timer[]>("timer_start", { label, kind, secs }),
  timerAction: (id: number, action: "pause" | "resume" | "cancel") => call<Timer[]>("timer_action", { id, action }),
  water: () => call<Water>("water_get"),
  waterAdd: (delta: number) => call<Water>("water_add", { delta }),

  notchSetHit: (rect: HitRect) => call<void>("notch_set_hit", { rect }),
  notchDrawn: () => call<void>("notch_drawn"),
  notchHoverAck: () => call<void>("notch_hover_ack"),
  /** Which panel the board shows, so the log can say what was open if the page gets stuck. */
  notchPanel: (id: string) => call<void>("notch_panel", { id }),
  openMain: (view?: string) => call<void>("open_main", { view: view ?? null }),
  notchTestAlert: () => call<void>("notch_test_alert"),
  /** An icon is being carried: keep the board open until the button is let go. */
  notchArranging: (on: boolean) => call<void>("notch_arranging", { on }),
  /** `x`: where in the window the pointer went down, CSS px. */
  notchDragStart: (x: number) => call<void>("notch_drag_start", { x }),
  notchOpen: () => call<void>("notch_open"),
  /** A text box in the board was clicked: it needs the keyboard. */
  notchTyping: () => call<void>("notch_typing"),
  commandOpen: () => call<void>("command_open"),
  /** One action of a Tools panel tool (src-tauri/src/tools/<tool>.rs). */
  tool: <T = unknown>(tool: string, action: string, args?: unknown) => call<T>("tool_call", { tool, action, args: args ?? null }),
  commandClose: (refocus: boolean) => call<void>("command_close", { refocus }),
  commandStatus: () => call<CommandStatus>("command_status"),
  launcherApps: () => call<LauncherApp[]>("launcher_apps"),
  launcherIcon: (id: string) => call<string | null>("launcher_icon", { id }),
  launcherOpen: (id: string) => call<void>("launcher_open", { id }),
  /** null when Chrome isn't installed. */
  chromeProfiles: () => call<ChromeProfile[] | null>("chrome_profiles"),
  /** profile null = the one Chrome used last; url null = a new window. */
  chromeOpen: (profile: string | null, incognito: boolean, url: string | null) => call<void>("chrome_open", { profile, incognito, url }),

  vaultList: () => call<VaultInfo[]>("vault_list"),
  /** Asks for a folder and adds it. Null when nothing was picked. */
  vaultAdd: () => call<string | null>("vault_add"),
  vaultRemove: (path: string) => call<void>("vault_remove", { path }),
  vaultTree: (root: string) => call<VaultNode[]>("vault_tree", { root }),
  vaultRead: (root: string, rel: string) => call<string>("vault_read", { root, rel }),
  /** `was`: the text as Aru last knew it; refused with CHANGED_ELSEWHERE if the file differs. */
  vaultWrite: (root: string, rel: string, body: string, was: string | null) => call<void>("vault_write", { root, rel, body, was }),
  vaultCreate: (root: string, rel: string, body: string) => call<void>("vault_create", { root, rel, body }),
  vaultSearch: (root: string, q: string) => call<VaultHit[]>("vault_search", { root, q }),

  stats: () => call<Stats>("stats_now"),
  procs: () => call<ProcSnapshot>("procs_snapshot"),
  /** `file`: end only those still running it. Windows gives numbers out again. */
  procsEnd: (pids: number[], file?: string) => call<number>("procs_end", { pids, file }),
  /** Goes on by itself; each step is told by event `procs:restart`. */
  procsRestart: (key: string) => call<void>("procs_restart", { key }),
  procsRestartAnswer: (id: number, answer: "yes" | "wait" | "stop") => call<void>("procs_restart_answer", { id, answer }),
  procsRestartNow: () => call<Restart | null>("procs_restart_now"),
  startupApps: () => call<StartupItem[]>("startup_apps_list"),
  startupAppSet: (id: string, enabled: boolean) => call<void>("startup_app_set", { id, enabled }),
  startupAppsSettings: () => call<void>("startup_apps_settings"),
  runningLook: () => call<import("./running").Look>("running_look"),
  /** `fresh`: read the list again, not only who made what's on it. */
  runningStarters: (fresh: boolean) => call<import("./running").Starter[]>("running_starters", { fresh }),
  runningSecurity: () => call<void>("running_security"),
  bluetoothDevices: () => call<BluetoothDevice[]>("bluetooth_devices"),
  mixer: () => call<Mixer>("audio_mixer"),
  setMaster: (volume: number) => call<void>("audio_set_master", { volume }),
  setMasterMute: (on: boolean) => call<void>("audio_set_master_mute", { on }),
  setMicMute: (on: boolean) => call<void>("audio_set_mic_mute", { on }),
  setAppVolume: (pid: number, volume: number) => call<void>("audio_set_app", { pid, volume }),
  setAppMute: (pid: number, on: boolean) => call<void>("audio_set_app_mute", { pid, on }),

  awakeSet: (minutes: number) => call<number>("awake_set", { minutes }),
  awakeGet: () => call<number>("awake_get"),
  darkModeGet: () => call<boolean>("dark_mode_get"),
  darkModeSet: (dark: boolean) => call<void>("dark_mode_set", { dark }),
  lockPc: () => call<void>("lock_pc"),

  downloads: (days: number) => call<Download[]>("downloads_list", { days }),
  ticketSave: (png: string, day: string) => call<string>("ticket_save", { png, day }),
  showInFolder: (path: string) => call<void>("show_in_folder", { path }),
  /** The system's file window. Aru only opens and reads what was picked or dropped, so never ask for a path another way. */
  pickFiles: (options: { title?: string; multiple?: boolean; directory?: boolean; filters?: { name: string; extensions: string[] }[] } = {}) => call<string[]>("pick_files", { options }),
  fileOpen: (path: string) => call<void>("file_open", { path }),
  /** Drag a file out from under the pointer into another app. Answers when it's let go. */
  fileDragOut: (path: string) => call<void>("file_drag_out", { path }),
  imageConvert: (paths: string[], format: string, quality: number, maxSide: number) =>
    call<Converted[]>("image_convert", { paths, format, quality, maxSide }),
  colorPick: () => call<void>("color_pick"),
  fontPick: () => call<void>("font_pick"),

  quit: () => call<void>("app_quit"),
};

/** Subscribe to a Rust event; returns an unsubscribe that is safe to call early. */
export function on<T>(event: string, cb: (payload: T) => void): () => void {
  let un: UnlistenFn | null = null;
  let dead = false;
  listen<T>(event, (e) => cb(e.payload)).then((u) => {
    if (dead) u();
    else un = u;
  }).catch(() => {
    // A failed subscription simply delivers no events; the unsubscribe stays a no-op.
    dead = true;
  });
  return () => {
    dead = true;
    un?.();
  };
}
