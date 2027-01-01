import { openUrl } from "@tauri-apps/plugin-opener";
import { Music, Video } from "../../ui/icons";
import { useEffect, useState } from "react";
import { joinableCalls, nowOrNext, revalidate, type Call } from "../../lib/calls";
import { TOOLS } from "../tools";
import { runsHere } from "../tools/types";
import { agentLabel, AGENT_APP, api } from "../../lib/api";
import { duration, money, relative, time } from "../../lib/format";
import { dayBounds, todayMoney } from "../../lib/moneytoday";
import { homeCurrency } from "../../lib/convert";
import { useAsync, useEvent, useNow, useSettings } from "../../lib/hooks";
import { GoogleG } from "../../ui/GoogleG";
import { Led } from "../../ui/Led";
import { meetingLeft } from "../ticker";
import { useNotch } from "../data";
import { mailCopy } from "../../lib/mailsummary";
import { needsAttention } from "./google";
import type { PanelProps } from "./index";
import { IS_LINUX, IS_MAC } from "../../lib/platform";
import { Switch } from "../../ui/controls";
import { CLICK_OPEN_KEY, OVER_FULLSCREEN_KEY, WAVE_KEY } from "../look";
import { useFeatures } from "../../lib/features";
import { SHARE_HIDE_KEY } from "../../lib/share";

/** Glance at everything live, then jump in. */
export function HomePanel({ go }: PanelProps) {
  const d = useNotch();
  const now = useNow(30_000);
  // What's on (context) and what you can join are separate answers: a focus
  // block can be on while a call starts in four minutes.
  const next = nowOrNext(d.events, now);
  const ongoing = next && !next.all_day && next.start * 1000 <= now;
  const calls = joinableCalls(d.events, now);
  const mail = mailCopy(d.mail, time);
  const newest = d.latestMail.messages?.[0];
  // The whole local day from the database, refreshed when money changes,
  // when the date rolls over and when the notch comes back into focus.
  const { s: settings, set: setSetting } = useSettings();
  const features = useFeatures();
  const can = useAsync(() => api.screensInfo(), []).data;
  const [from, to] = dayBounds(now);
  const daySum = useAsync(() => api.moneySummary(from, to), [from]);
  // A day without money still shows in the currency your money is in.
  const lastTxn = useAsync(() => api.moneyRecent(1), []);
  useEvent("money:changed", () => {
    void daySum.reload();
    void lastTxn.reload();
  });
  useEffect(() => {
    const again = () => void daySum.reload();
    window.addEventListener("focus", again);
    return () => window.removeEventListener("focus", again);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  const today = daySum.data ? todayMoney(daySum.data.totals, settings["convert.currency"] || lastTxn.data?.[0]?.currency || homeCurrency()) : null;
  // A window that reset since the last reading has no real number yet.
  const pct = (w: { used_percent: number; reset_passed?: boolean } | null | undefined) => (w && !w.reset_passed ? w.used_percent : undefined);
  const c5 = pct(d.usage?.claude?.five_hour);
  const x5 = pct(d.usage?.codex?.five_hour);
  const waiting = d.agents.filter((a) => a.state === "waiting").sort((a, b) => a.since - b.since);

  return (
    <div className="home">
      <button className="bay home-media" onClick={() => go("media")}>
        {d.media?.art ? <img src={d.media.art} alt="" /> : <span className="art-blank"><Music /></span>}
        <div className="grow">
          <h2 className="bay-h">{d.media?.playing ? "Playing" : d.media?.title ? "Paused" : "Nothing playing"}</h2>
          {d.media?.title ? (
            <>
              <Led text={d.media.title} dot={2.6} color={d.media.playing ? undefined : "var(--ink-3)"} frozen={!d.media.playing} />
              <p className="muted truncate">
                {d.media.artist || d.media.app}
              </p>
            </>
          ) : (
            <p className="muted">{IS_MAC ? "Play something in Spotify or Apple Music and it shows up here." : "Play something in Spotify, YouTube or any app and it shows up here."}</p>
          )}
        </div>
      </button>

      <div className="home-cal">
        <button className="bay" onClick={() => go("calendar")}>
          <h2 className="bay-h">{ongoing ? "Now" : "Up next"}</h2>
          {next ? (
            <>
              <p className="home-big truncate">{next.title}</p>
              <p className="muted">
                {next.all_day ? "All day" : ongoing ? `Until ${time(next.end * 1000)} · ${meetingLeft(next.end, now).toLowerCase()} left` : `${time(next.start * 1000)} · ${relative(next.start * 1000, now)}`}
              </p>
            </>
          ) : (
            <p className="muted">{d.accounts.length ? (!d.calStatus ? "Loading your calendar…" : d.calStatus.attention.length ? "Nothing on the calendars that loaded." : "No meetings in the next 7 days.") : "Nothing planned. Add an event or connect your calendar."}</p>
          )}
          {!!d.calStatus?.attention.length && <p className="faint">{needsAttention(d.calStatus.attention.length)}: open to fix</p>}
        </button>
        <JoinCalls calls={calls} />
      </div>

      <button
        className="bay"
        onClick={() => go("mail")}
        // One coherent name ("Mail: 4 unread across 2 accounts"), not the
        // LED's label followed by a line that repeats "unread".
        aria-label={`Mail: ${mail.label}${mail.line.startsWith("unread across") ? mail.line.slice("unread".length) : ""}${newest ? `. Newest from ${newest.from_name || newest.from}: ${newest.subject || "no subject"}` : ""}`}
      >
        <h2 className="bay-h">Mail</h2>
        {/* A zero only says "read" once the checks behind it succeeded. */}
        {mail.led != null && <Led text={mail.led} dot={3} label={mail.label} fit />}
        {d.mail.state === "none" ? (
          <>
            <p className="gline">
              <GoogleG /> Sign in with Google
            </p>
            <p className="faint">or add any other email</p>
          </>
        ) : (
          <p className="muted">{mail.line}</p>
        )}
        {newest && (
          <p className="home-newest faint">
            <b>{newest.from_name || newest.from}</b> {newest.subject || "(no subject)"}
          </p>
        )}
      </button>

      <button className="bay" onClick={() => go("money")}>
        <h2 className="bay-h">Today's money</h2>
        {!d.accounts.length ? (
          <p className="muted">Shows what you spent today once your email is connected.</p>
        ) : daySum.error ? (
          <p className="muted">Today's total is unavailable.</p>
        ) : today ? (
          <>
            {/* What happened today leads: money in, or what went out when nothing came in. */}
            <Led text={today.income || !today.spent ? money(today.income, today.currency, { sign: today.income > 0 }) : money(-today.spent, today.currency, { sign: true })} dot={2.6} />
            <p className="muted">
              {today.income ? `in · ${money(today.spent, today.currency)} spent` : today.spent ? "spent · nothing came in" : "nothing in or out"}
              {today.others ? ` · +${today.others} other ${today.others === 1 ? "currency" : "currencies"}` : ""}
            </p>
          </>
        ) : (
          <p className="muted">Adding up today…</p>
        )}
      </button>

      {waiting.length ? (
        // Something is waiting on you: that beats any reading in this spot.
        <button className="bay home-ask" onClick={() => go("agents")}>
          <h2 className="bay-h">Needs you</h2>
          <Led text={waiting.length === 1 ? agentLabel(waiting[0]).toUpperCase() : `${waiting.length} AGENTS`} dot={2.6} />
          <p className="muted truncate">
            {waiting.length === 1 ? `${AGENT_APP[waiting[0].tool] ?? "Agent"} · waiting ${duration(now / 1000 - waiting[0].since)}` : waiting.map(agentLabel).join(", ")}
          </p>
        </button>
      ) : (
        <button className="bay" onClick={() => go("ai")}>
          <h2 className="bay-h">AI limits, 5 hours</h2>
          <div className="home-limits">
            <span>Claude</span>
            <Led text={c5 == null ? "--" : `${Math.round(c5)}%`} dot={2.6} color={c5 == null ? "var(--ink-3)" : undefined} fit />
            <span>Codex</span>
            <Led text={x5 == null ? "--" : `${Math.round(x5)}%`} dot={2.6} color={x5 == null ? "var(--ink-3)" : undefined} fit />
          </div>
          {c5 == null && d.usage?.claude_connected && <p className="muted home-limits-why">Updates when you use Claude Code.</p>}
          {c5 == null && d.usage && !d.usage.claude_connected && d.usage.claude_plan && <p className="muted home-limits-why">Connect Claude Code to see its limit.</p>}
        </button>
      )}

      <button className="bay" onClick={() => go("stats")}>
        <h2 className="bay-h">{IS_MAC ? "This Mac" : IS_LINUX ? "This computer" : "This PC"}</h2>
        <div className="home-limits">
          <span>CPU</span>
          <Led text={d.stats ? `${Math.round(d.stats.cpu)}%` : "--"} dot={2.6} color={d.stats ? undefined : "var(--ink-3)"} fit />
          <span>Memory</span>
          <Led text={d.stats && d.stats.mem_total > 0 ? `${Math.round((d.stats.mem_used / d.stats.mem_total) * 100)}%` : "--"} dot={2.6} color={d.stats ? undefined : "var(--ink-3)"} fit />
        </div>
      </button>
      <button className="bay home-tools" onClick={() => go("tools")}>
        <h2 className="bay-h">Tools</h2>
        <div className="home-tools-icons" aria-hidden>
          {TOOLS.filter((t) => t.status === "ready" && runsHere(t) && features.toolOn(t.id) && (!t.panel || features.panelOn(t.panel)))
            .slice(0, 6)
            .map((t) => (
              <t.icon key={t.id} />
            ))}
        </div>
        <p className="muted">
          {TOOLS.filter((t) => t.status === "ready" && runsHere(t) && features.toolOn(t.id) && (!t.panel || features.panelOn(t.panel))).length} small tools for your desktop
        </p>
      </button>
      <div className="home-look" role="group" aria-label="Notch style">
        <label title="Click the notch to open it. Hovering just makes it wiggle.">
          <Switch on={settings[CLICK_OPEN_KEY] === "1"} onChange={(v) => void setSetting(CLICK_OPEN_KEY, v ? "1" : "0")} label="Open on click" />
          <span>Open on click</span>
        </label>
        <label title="Colour flows round the notch's rim while it's open">
          <Switch on={settings[WAVE_KEY] === "1"} onChange={(v) => void setSetting(WAVE_KEY, v ? "1" : "0")} label="Colour wave" />
          <span>Colour wave</span>
        </label>
        {can?.can_stay_over && (
          <label title="Keeps the small notch in sight over videos, games and presentations">
            <Switch on={settings[OVER_FULLSCREEN_KEY] === "1"} onChange={(v) => void setSetting(OVER_FULLSCREEN_KEY, v ? "1" : "0")} label="Stay on top of full screen" />
            <span>Stay on top of full screen</span>
          </label>
        )}
        {can?.can_hide && (
          <label title="People you share your screen with can't see Aru. It's missing from your own screenshots too.">
            <Switch on={settings[SHARE_HIDE_KEY] === "1"} onChange={(v) => void setSetting(SHARE_HIDE_KEY, v ? "1" : "0")} label="Hide in screen sharing" />
            <span>Hide in screen sharing</span>
          </label>
        )}
      </div>
    </div>
  );
}

/** One tap into a call that's on now or starts within 15 minutes. The
 *  button names the call, so it never reads as belonging to the event shown
 *  above it. Two or more calls open a chooser instead of a guess. */
function JoinCalls({ calls }: { calls: Call[] }) {
  const [open, setOpen] = useState(false);
  const [note, setNote] = useState("");
  useEffect(() => {
    if (!note) return;
    const id = window.setTimeout(() => setNote(""), 6000);
    return () => window.clearTimeout(id);
  }, [note]);
  useEffect(() => {
    if (calls.length < 2) setOpen(false);
  }, [calls.length]);

  // The event may have moved, ended or lost its link since it was shown.
  const launch = async (c: Call) => {
    setOpen(false);
    const fresh = await api.calendarUpcoming().catch(() => null);
    const r = fresh ? revalidate(c, fresh, Date.now()) : { call: c };
    if ("gone" in r) setNote(`${r.gone} The Join button went away.`);
    else await openUrl(r.call.url).catch(() => setNote("Couldn’t open the meeting. Try again or copy the link from Calendar."));
  };

  if (note) return <p className="home-join home-join-note" role="status">{note}</p>;
  if (!calls.length) return null;
  if (calls.length === 1) {
    const c = calls[0];
    return (
      <button className="btn sm primary home-join" title={c.url} aria-label={`Join ${c.title}`} onClick={() => void launch(c)}>
        <Video /> <span className="truncate">Join {c.title}</span>
      </button>
    );
  }
  return (
    <>
      <button className="btn sm primary home-join" aria-expanded={open} onClick={() => setOpen((o) => !o)}>
        <Video /> Join a call ({calls.length})
      </button>
      {open && (
        <ul className="home-join-pick" role="menu" aria-label="Pick a call to join">
          {calls.map((c) => (
            <li key={c.key}>
              <button role="menuitem" title={c.url} onClick={() => void launch(c)}>
                <span className="truncate">{c.title}</span>
                <span className="faint truncate">
                  {time(c.start)} · {c.source}
                </span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </>
  );
}
