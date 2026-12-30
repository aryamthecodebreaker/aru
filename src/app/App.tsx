import { getCurrentWindow } from "@tauri-apps/api/window";
import { openUrl } from "@tauri-apps/plugin-opener";
import { CalendarDays, Copy, Gauge, IndianRupee, Inbox as InboxIcon, Minus, NotebookPen, Settings as SettingsIcon, Square, Star, X, type IconType } from "../ui/icons";
import { Fragment, useCallback, useEffect, useState } from "react";
import { api, type Unread } from "../lib/api";
import { useAsync, useEvent, usePoll, useSettings } from "../lib/hooks";
import { unreadTotal } from "../lib/unread";
import { Led } from "../ui/Led";
import { Spread } from "../ui/Spread";
import { later } from "../ui/later";
import { InboxView } from "./Inbox";
import { TOUR_DONE, tourOpen } from "./tourstate";
import { EmailSetup, setupOpen } from "./EmailSetup";
import { DOCK_KEY, STARTER } from "../notch/dock";
import { IS_MAC } from "../lib/platform";
import { REPO_URL, STAR_DONE, STAR_SINCE, starStep } from "../lib/star";

// The window opens on the inbox; the other sections are read when they're
// first shown, or when the pointer reaches their button.
const CalendarView = later(() => import("./Calendar").then((m) => m.CalendarView));
const MoneyView = later(() => import("./Money").then((m) => m.MoneyView));
const UsageView = later(() => import("./Usage").then((m) => m.UsageView));
const VaultView = later(() => import("./Vault").then((m) => m.VaultView));
const SettingsView = later(() => import("./Settings").then((m) => m.SettingsView));
const SECTIONS: Record<string, { load: () => Promise<void> }> = { calendar: CalendarView, money: MoneyView, usage: UsageView, vault: VaultView, settings: SettingsView };
// Shown once, and it knows every notch panel.
const Tour = later(() => import("./Tour").then((m) => m.Tour));

const NAV: { id: string; label: string; icon: IconType }[] = [
  { id: "inbox", label: "Inbox", icon: InboxIcon },
  { id: "calendar", label: "Calendar", icon: CalendarDays },
  { id: "money", label: "Money", icon: IndianRupee },
  { id: "usage", label: "AI usage", icon: Gauge },
  { id: "vault", label: "Vault", icon: NotebookPen },
  { id: "settings", label: "Settings", icon: SettingsIcon },
];

/** Routes are plain strings so the notch can deep-link: "inbox:all",
 *  "inbox:you@gmail.com", "inbox:you@gmail.com#<message id>", "calendar",
 *  "calendar:new" (a new event), "calendar:connect", "money", "settings". */
/** "setup" isn't a page: it opens the email setup over the current one.
 * "setup:google" is "Sign in with Google", pressed on the notch. */
function openSetup(view: string | null): boolean {
  if (view !== "setup" && view !== "setup:google") return false;
  setupOpen.set(view === "setup" || "google");
  return true;
}

export function App() {
  // The window is made on demand, so the notch's deep link arrives as
  // `?view=` when it opens and as a "navigate" event once it exists.
  const [route, setRoute] = useState(() => routeFor(new URLSearchParams(location.search).get("view")));
  useEvent<string>("navigate", (v) => {
    // They pressed something on the notch: they've found their way around,
    // and the tour would sit on top of what they asked for.
    if (tourOpen.get()) closeTour();
    if (openSetup(v)) return;
    setRoute(routeFor(v));
  });
  useEffect(() => {
    openSetup(new URLSearchParams(location.search).get("view"));
  }, []);
  const [section, arg = ""] = splitRoute(route);
  const [account, message = null] = arg.split("#");
  const unread = usePoll(() => api.mailUnread(), 120_000);
  useEvent<Unread[]>("mail:unread", (u) => unread.set(u));
  const total = unreadTotal(unread.data ?? []);
  const count = (acct: string, by: number) => unread.set((unread.data ?? []).map((u) => (u.account === acct ? { ...u, primary: Math.max(0, u.primary + by) } : u)));

  // First run: the tour opens once, until it's finished or skipped. Read
  // straight from Rust so it never flashes open before settings load.
  const { set } = useSettings();
  const tour = tourOpen.use();
  const [askStar, setAskStar] = useState(false);
  useEffect(() => {
    api
      .settingsAll()
      .then((all) => {
        if (all[TOUR_DONE] === "1") {
          const step = starStep(all, Date.now());
          if (step === "start") void set(STAR_SINCE, String(Date.now()));
          setAskStar(step === "ask");
          return;
        }
        tourOpen.set(true);
        if (!all[DOCK_KEY]) void set(DOCK_KEY, JSON.stringify({ v: 1, ids: STARTER }));
      })
      .catch(() => {});
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  const setup = setupOpen.use();

  // Ctrl+1 to Ctrl+6 (Command on a Mac) switch sections, in the rail's order.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const n = NAV[Number(e.key) - 1];
      if (!n || !(IS_MAC ? e.metaKey : e.ctrlKey) || e.altKey || e.shiftKey || document.querySelector("[role=dialog]")) return;
      e.preventDefault();
      setRoute(routeFor(n.id));
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
  // After the tour, the email setup guide only if the user chose "Connect
  // email" (and has no account yet). Skip, Esc and Done just close it.
  const closeTour = (wantSetup?: boolean | "google") => {
    tourOpen.set(false);
    void set(TOUR_DONE, "1");
    if (!wantSetup) return;
    void api
      .accounts()
      .then((accts) => !accts.length && setupOpen.set(wantSetup))
      .catch(() => setupOpen.set(wantSetup));
  };

  const answerStar = (open: boolean) => {
    setAskStar(false);
    void set(STAR_DONE, "1");
    if (open) void openUrl(REPO_URL);
  };

  return (
    <div className="app">
      <TitleBar busy={tour || !!setup} onStar={() => answerStar(false)} />
      <nav className="rail" aria-label="Sections" inert={tour || !!setup}>
        {NAV.map((n, i) => (
          <Fragment key={n.id}>
            {n.id === "settings" && askStar && <StarLine onAnswer={answerStar} />}
            <button
              className={`rail-btn ${section === n.id ? "on" : ""}`}
              aria-current={section === n.id ? "page" : undefined}
              aria-label={n.id === "inbox" && total > 0 ? `${n.label}, ${total} unread` : n.label}
              title={`${n.label} (${IS_MAC ? "⌘" : "Ctrl+"}${i + 1})`}
              data-tip-side="right"
              onPointerEnter={() => void SECTIONS[n.id]?.load().catch(() => {})}
              onClick={() => setRoute(routeFor(n.id))}
            >
              <n.icon aria-hidden />
              <span className="grow">{n.label}</span>
              {n.id === "inbox" && total > 0 && <span className="rail-count num">{total > 999 ? "999+" : total}</span>}
            </button>
          </Fragment>
        ))}
      </nav>
      <main className="view" inert={tour || !!setup} aria-label={NAV.find((item) => item.id === section)?.label}>
        {section === "inbox" && <InboxView account={account || "all"} message={message} unread={unread.data ?? []} onCount={count} onAccount={(a) => setRoute(`inbox:${a}`)} goSettings={() => setRoute("settings")} />}
        {section === "calendar" && <CalendarView open={arg} onOpened={() => setRoute("calendar")} goSettings={() => setRoute("settings")} />}
        {section === "money" && <MoneyView />}
        {section === "usage" && <UsageView />}
        {section === "vault" && <VaultView />}
        {section === "settings" && <SettingsView />}
      </main>
      {tour && <Tour onClose={closeTour} />}
      {setup && !tour && <EmailSetup key={String(setup)} google={setup === "google"} onClose={() => setupOpen.set(false)} goInbox={() => setRoute("inbox:all")} />}
    </div>
  );
}

/** Shown once, a few days in. Both buttons end it for good. */
function StarLine({ onAnswer }: { onAnswer: (open: boolean) => void }) {
  return (
    <div className="rail-star">
      <button className="rail-star-go" onClick={() => onAnswer(true)}>
        <Star aria-hidden />
        <span className="grow">Like Aru? Star it on GitHub</span>
      </button>
      <button className="rail-star-x" aria-label="Don't show this again" title="Don't show this again" onClick={() => onAnswer(false)}>
        <X aria-hidden />
      </button>
    </div>
  );
}

function splitRoute(r: string): [string, string?] {
  const i = r.indexOf(":");
  return i < 0 ? [r] : [r.slice(0, i), r.slice(i + 1)];
}

function routeFor(v: string | null): string {
  if (!v || v === "inbox" || !NAV.some((item) => item.id === splitRoute(v)[0])) return "inbox:all";
  return v;
}

function TitleBar({ busy, onStar }: { busy: boolean; onStar: () => void }) {
  // getCurrentWindow() builds a new object each call; keep one for this bar so
  // the mount effect below runs once, not after every render.
  const [w] = useState(getCurrentWindow);
  const [max, setMax] = useState(false);
  // The window can already be maximised when it opens, so read the state once
  // as well as on every resize. A failed read keeps the last known state.
  const syncMax = useCallback(() => {
    w.isMaximized().then(setMax).catch(() => {});
  }, [w]);
  useEffect(syncMax, [syncMax]);
  useEvent("tauri://resize", syncMax);
  return (
    <header className={IS_MAC ? "titlebar mac" : "titlebar"} data-tauri-drag-region onDoubleClick={() => void w.toggleMaximize()}>
      <span className="wordmark" data-tauri-drag-region>
        <Led text="ARU" dot={2} label="Aru" color="var(--ink-3)" />
      </span>
      <span className="grow" data-tauri-drag-region />
      <span className="tb-spread" inert={busy} onDoubleClick={(e) => e.stopPropagation()}>
        <WaitingAlerts />
        <Spread words onStar={onStar} />
      </span>
      {/* On a Mac the window has its own traffic lights (tauri.macos.conf.json). */}
      {!IS_MAC && <WinButtons max={max} />}
    </header>
  );
}

function WaitingAlerts() {
  const alerts = useAsync(() => api.waitingAlerts(), []);
  const [open, setOpen] = useState(false);
  useEvent("alerts:waiting", alerts.reload);
  if (!alerts.data?.length) return null;
  return (
    <span className="spread" onBlur={(e) => {
      if (!e.currentTarget.contains(e.relatedTarget)) setOpen(false);
    }} onKeyDown={(e) => {
      if (e.key === "Escape") {
        e.currentTarget.querySelector("button")?.focus();
        setOpen(false);
      }
    }}>
      <button className="btn ghost sm" aria-expanded={open} onClick={() => setOpen(!open)}>Alerts ({alerts.data.length})</button>
      {open && (
        <span className="spread-pop waiting-alerts" role="group" aria-label="While the notch was hidden" tabIndex={0}>
          <button onClick={() => void api.waitingAlerts(true).then(() => { setOpen(false); void alerts.reload(); })}>Clear alerts</button>
          {alerts.data.map((alert, i) => (
            <span key={i}><b>{alert.title}</b><br />{alert.body}</span>
          ))}
        </span>
      )}
    </span>
  );
}

function WinButtons({ max }: { max: boolean }) {
  const w = getCurrentWindow();
  return (
    <>
      <button className="tb-btn" aria-label="Minimise" onClick={() => void w.minimize()}>
        <Minus />
      </button>
      <button className="tb-btn" aria-label={max ? "Restore" : "Maximise"} onClick={() => void w.toggleMaximize()}>
        {max ? <Copy /> : <Square />}
      </button>
      <button className="tb-btn close" aria-label="Close to tray" title="Close (Aru keeps running in the tray)" onClick={() => void w.close()}>
        <X />
      </button>
    </>
  );
}
