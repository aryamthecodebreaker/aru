import { openUrl } from "@tauri-apps/plugin-opener";
import { Music, Video } from "lucide-react";
import { meetingUrl } from "../../lib/links";
import { api } from "../../lib/api";
import { money, relative, time } from "../../lib/format";
import { dayBounds, todayMoney } from "../../lib/moneytoday";
import { homeCurrency } from "../../lib/convert";
import { useEffect } from "react";
import { useAsync, useEvent, useNow, useSettings } from "../../lib/hooks";
import { Led } from "../../ui/Led";
import { useNotch } from "../data";
import { mailCopy } from "../../lib/mailsummary";
import type { PanelProps } from "./index";
import { IS_MAC } from "../../lib/platform";

/** Glance at everything live, then jump in. */
export function HomePanel({ go }: PanelProps) {
  const d = useNotch();
  const now = useNow(30_000);
  // Timed events first: an all-day event would otherwise sit at the top all day.
  const live = d.events.filter((e) => e.end * 1000 > now).sort((a, b) => a.start - b.start);
  const next = live.find((e) => !e.all_day) ?? live[0];
  const ongoing = next && !next.all_day && next.start * 1000 <= now;
  // One tap into the call once it's close: on now, or within 15 minutes.
  const join = next && !next.all_day && next.start * 1000 - now <= 15 * 60_000 ? meetingUrl(next) : "";
  const mail = mailCopy(d.mail, time);
  // The whole local day from the database, refreshed when money changes,
  // when the date rolls over and when the notch comes back into focus.
  const { s: settings } = useSettings();
  const [from, to] = dayBounds(now);
  const daySum = useAsync(() => api.moneySummary(from, to), [from]);
  useEvent("money:changed", () => void daySum.reload());
  useEffect(() => {
    const again = () => void daySum.reload();
    window.addEventListener("focus", again);
    return () => window.removeEventListener("focus", again);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  const today = daySum.data ? todayMoney(daySum.data.totals, settings["convert.currency"] || homeCurrency()) : null;
  const c5 = d.usage?.claude?.five_hour?.used_percent;
  const x5 = d.usage?.codex?.five_hour?.used_percent;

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
                {next.all_day ? "All day" : ongoing ? `Until ${time(next.end * 1000)}` : `${time(next.start * 1000)} · ${relative(next.start * 1000, now)}`}
              </p>
            </>
          ) : (
            <p className="muted">{d.accounts.length ? "Nothing in the next 7 days." : "Nothing coming up. Add events in Calendar, or connect your email."}</p>
          )}
        </button>
        {join && (
          <button className="btn sm primary home-join" title={join} onClick={() => void openUrl(join)}>
            <Video /> Join
          </button>
        )}
      </div>

      <button className="bay" onClick={() => go("mail")}>
        <h2 className="bay-h">Mail</h2>
        {/* A zero only says "read" once the checks behind it succeeded. */}
        {mail.led != null && <Led text={mail.led} dot={3} label={mail.label} />}
        <p className="muted">{mail.line}</p>
      </button>

      <button className="bay" onClick={() => go("money")}>
        <h2 className="bay-h">Today's money</h2>
        {!d.accounts.length ? (
          <p className="muted">Add your email in Settings to read receipts.</p>
        ) : daySum.error ? (
          <p className="muted">Today's total is unavailable.</p>
        ) : today ? (
          <>
            <Led text={`${money(today.income, today.currency, { sign: today.income > 0 })} IN`} dot={2.6} />
            <p className="muted">
              {money(today.spent, today.currency)} spent
              {today.others ? ` · +${today.others} other ${today.others === 1 ? "currency" : "currencies"}` : ""}
            </p>
          </>
        ) : (
          <p className="muted">Adding up today…</p>
        )}
      </button>

      <button className="bay" onClick={() => go("ai")}>
        <h2 className="bay-h">AI limits, 5 hours</h2>
        <div className="home-limits">
          <span>Claude</span>
          <Led text={c5 == null ? "--" : `${Math.round(c5)}%`} dot={2.6} color={c5 == null ? "var(--ink-3)" : undefined} />
          <span>Codex</span>
          <Led text={x5 == null ? "--" : `${Math.round(x5)}%`} dot={2.6} color={x5 == null ? "var(--ink-3)" : undefined} />
        </div>
      </button>

      <button className="bay" onClick={() => go("stats")}>
        <h2 className="bay-h">{IS_MAC ? "This Mac" : "This PC"}</h2>
        <div className="home-limits">
          <span>CPU</span>
          <Led text={d.stats ? `${Math.round(d.stats.cpu)}%` : "--"} dot={2.6} color={d.stats ? undefined : "var(--ink-3)"} />
          <span>Memory</span>
          <Led text={d.stats ? `${Math.round((d.stats.mem_used / d.stats.mem_total) * 100)}%` : "--"} dot={2.6} color={d.stats ? undefined : "var(--ink-3)"} />
        </div>
      </button>
    </div>
  );
}
