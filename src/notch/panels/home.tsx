import { openUrl } from "@tauri-apps/plugin-opener";
import { Music, Video } from "lucide-react";
import { meetingUrl } from "../../lib/links";
import { api } from "../../lib/api";
import { duration, money, relative, time } from "../../lib/format";
import { useAsync, useEvent, useNow } from "../../lib/hooks";
import { Led } from "../../ui/Led";
import { useNotch } from "../data";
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
  const unread = d.unread.reduce((n, u) => n + (u.error ? 0 : u.primary), 0);
  const recent = useAsync(() => api.moneyRecent(20), []);
  useEvent("money:changed", () => void recent.reload());
  const startToday = new Date(now).setHours(0, 0, 0, 0) / 1000;
  const today = (recent.data ?? []).filter((t) => t.date >= startToday && !t.hidden);
  // Rupees unless today only has another currency.
  const cur = today.some((t) => t.currency === "INR") || !today.length ? "INR" : today[0].currency;
  const inToday = today.filter((t) => t.direction === "in" && t.currency === cur).reduce((n, t) => n + t.amount_minor, 0);
  const outToday = today.filter((t) => t.direction === "out" && t.currency === cur).reduce((n, t) => n + t.amount_minor, 0);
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
        {d.accounts.length ? (
          <>
            {/* The number alone fits the tile; "211 UNREAD" crawled cut off. */}
            <Led text={unread ? String(unread) : "ALL READ"} dot={3} label={unread ? `${unread} unread` : "All read"} />
            <p className="muted">
              {unread ? "unread " : ""}across {d.accounts.length === 1 ? "1 account" : `${d.accounts.length} accounts`}
            </p>
          </>
        ) : (
          <p className="muted">No email added yet.</p>
        )}
      </button>

      <button className="bay" onClick={() => go("money")}>
        <h2 className="bay-h">Today's money</h2>
        {d.accounts.length ? (
          <>
            <Led text={`${money(inToday, cur, { sign: inToday > 0 })} IN`} dot={2.6} />
            <p className="muted">{money(outToday, cur)} spent</p>
          </>
        ) : (
          <p className="muted">Add your email in Settings to read receipts.</p>
        )}
      </button>

      {waiting.length ? (
        // Something is waiting on you: that beats any reading in this spot.
        <button className="bay home-ask" onClick={() => go("agents")}>
          <h2 className="bay-h">Needs you</h2>
          <Led text={waiting.length === 1 ? waiting[0].project.toUpperCase() : `${waiting.length} AGENTS`} dot={2.6} />
          <p className="muted truncate">
            {waiting.length === 1 ? `${waiting[0].tool === "claude" ? "Claude" : "Codex"} · waiting ${duration(now / 1000 - waiting[0].since)}` : waiting.map((a) => a.project).join(", ")}
          </p>
        </button>
      ) : (
        <button className="bay" onClick={() => go("ai")}>
          <h2 className="bay-h">AI limits, 5 hours</h2>
          <div className="home-limits">
            <span>Claude</span>
            <Led text={c5 == null ? "--" : `${Math.round(c5)}%`} dot={2.6} color={c5 == null ? "var(--ink-3)" : undefined} />
            <span>Codex</span>
            <Led text={x5 == null ? "--" : `${Math.round(x5)}%`} dot={2.6} color={x5 == null ? "var(--ink-3)" : undefined} />
          </div>
        </button>
      )}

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
