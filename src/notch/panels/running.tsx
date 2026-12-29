import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { api, errText } from "../../lib/api";
import { duration, plural, relative } from "../../lib/format";
import { useSettings } from "../../lib/hooks";
import {
  byMicrosoft,
  does,
  KNOWN,
  knownKey,
  madeBy,
  meet,
  newSince,
  oddestFirst,
  readKnown,
  reasons,
  startsWhen,
  windowsOwn,
  type Flag,
  type Look,
  type Maker,
  type MicUse,
  type Program,
  type Seen,
  type Starter,
} from "../../lib/running";
import { Notice, Seg, Spinner } from "../../ui/controls";
import { Camera, ChevronDown, ChevronRight, FolderOpen, Globe, Mic, Search, X } from "../../ui/icons";
import type { PanelProps } from "./index";

type Tab = "now" | "starts" | "uses";
const SEEN = "aru.running.seen";
/** While makers are being checked, and after. */
const SOON = 1200;
const LATER = 5000;

function readSeen(): Seen | null {
  try {
    const v = JSON.parse(localStorage.getItem(SEEN) ?? "null") as Seen | null;
    return v && typeof v.from === "number" && v.ids ? v : null;
  } catch {
    return null;
  }
}

/** Looks while the panel is on show, and never otherwise. */
function useLook() {
  const [look, setLook] = useState<Look | null>(null);
  const [starters, setStarters] = useState<Starter[] | null>(null);
  const [seen, setSeen] = useState<Seen | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [startersErr, setStartersErr] = useState<string | null>(null);
  const again = useRef<() => void>(() => {});
  useEffect(() => {
    let gone = false;
    let timer = 0;
    let turn = 0;
    // Whose makers are still being checked, so the list needs asking for again.
    // Not before the first list is here, or it would be made twice.
    let unsure = false;
    const go = async () => {
      window.clearTimeout(timer);
      const mine = ++turn;
      let wait = LATER;
      if (!document.hidden) {
        try {
          const l = await api.runningLook();
          if (gone || mine !== turn) return;
          setLook(l);
          setErr(null);
          if (l.checking) wait = SOON;
        } catch (e) {
          if (gone || mine !== turn) return;
          setErr(errText(e));
        }
        if (unsure && !gone) {
          await api.runningStarters(false).then(
            (s) => {
              if (gone) return;
              setStarters(s);
              setStartersErr(null);
              unsure = s.some((x) => x.maker.trust === "checking");
              if (unsure) wait = SOON;
            },
            () => {},
          );
        }
      }
      if (!gone && mine === turn) timer = window.setTimeout(go, wait);
    };
    again.current = () => void go();
    void go();
    api.runningStarters(true).then(
      (s) => {
        if (gone) return;
        setStarters(s);
        unsure = true;
        const met = meet(readSeen(), s.map((x) => x.id), Date.now() / 1000);
        localStorage.setItem(SEEN, JSON.stringify(met));
        setSeen(met);
      },
      (e) => {
        if (gone) return;
        unsure = true;
        setStartersErr(errText(e));
      },
    );
    return () => {
      gone = true;
      window.clearTimeout(timer);
    };
  }, []);
  return { look, starters, seen, err, startersErr, refresh: useCallback(() => again.current(), []) };
}

export function RunningPanel({ go }: PanelProps) {
  const { look, starters, seen, err, startersErr, refresh } = useLook();
  const { s: settings, set: setSetting } = useSettings();
  const known = useMemo(() => new Set(readKnown(settings[KNOWN])), [settings[KNOWN]]);
  const [tab, setTab] = useState<Tab>("now");
  const [q, setQ] = useState("");
  const [failed, setFailed] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);

  // Said once, then out of the way.
  useEffect(() => {
    if (!note) return;
    const id = window.setTimeout(() => setNote(null), 5000);
    return () => window.clearTimeout(id);
  }, [note]);

  if (!look)
    return err ? (
      <Notice>
        {err}{" "}
        <button className="btn sm" onClick={refresh}>
          Retry
        </button>
      </Notice>
    ) : (
      <div className="empty">
        <Spinner />
        <p>Looking at what's running…</p>
      </div>
    );

  const odd: Odd[] = [
    ...look.programs.filter((p) => p.flags.length).map((p) => ({ id: p.key, name: p.name, flags: p.flags, maker: p.maker, exe: p.exe, command: p.commands[0] ?? null, where: "Running now", program: p })),
    ...(starters ?? []).filter((s) => s.flags.length).map((s) => ({ id: s.id, name: s.name, flags: s.flags, maker: s.maker, exe: s.exe, command: s.command, where: `Starts by itself: ${startsWhen(s).toLowerCase().replace("windows", "Windows")}`, program: null })),
  ];
  const isKnown = (o: Odd) => known.has(knownKey(o.id, o.flags));
  const look1 = oddestFirst(odd.filter((o) => !isKnown(o)));
  const fine = oddestFirst(odd.filter(isKnown));
  const say = (id: string, flags: Flag[], yes: boolean) => {
    const key = knownKey(id, flags);
    const next = yes ? [...known, key] : [...known].filter((k) => k !== key);
    setSetting(KNOWN, JSON.stringify(next)).catch((e) => setFailed(errText(e)));
  };
  const show = (exe: string) => api.showInFolder(exe).catch((e) => setFailed(errText(e)));
  const end = (p: Program) => {
    setFailed(null);
    api
      .procsEnd(p.pids, p.file)
      .then(() => {
        setNote(`Ended ${p.name}.`);
        window.setTimeout(refresh, 500);
      })
      .catch((e) => setFailed(errText(e)));
  };

  return (
    <div className="run">
      <div className="row">
        <Seg
          label="View"
          value={tab}
          onChange={setTab}
          options={[
            { value: "now", label: "Running now" },
            { value: "starts", label: "Starts by itself" },
            { value: "uses", label: "Mic, camera, internet" },
          ]}
        />
        {tab !== "uses" && (
          <label className="search grow">
            <Search width={14} />
            <input className="field" placeholder="Search by name, maker or file" value={q} onChange={(e) => setQ(e.target.value)} aria-label="Search programs" />
          </label>
        )}
      </div>
      {failed && <Notice>{failed}</Notice>}
      {note && !failed && (
        <p className="faint" role="status">
          {note}
        </p>
      )}
      {tab === "now" && <NowView look={look} odd={look1} fine={fine} q={q} say={say} show={show} end={end} waiting={look.checking > 0 || (starters ? starters.some((x) => x.maker.trust === "checking") : !startersErr)} half={!!startersErr} />}
      {tab === "starts" && <StartsView starters={starters} seen={seen} err={startersErr} q={q} show={show} go={go} />}
      {tab === "uses" && <UsesView look={look} />}
      <p className="faint run-foot">
        Aru isn't an antivirus: something can still hide from this list. Nothing on it leaves your computer.{" "}
        <button className="run-link" onClick={() => api.runningSecurity().catch((e) => setFailed(errText(e)))}>
          Open Windows Security
        </button>
      </p>
    </div>
  );
}

const matches = (q: string, ...of: (string | null)[]) => {
  const n = q.trim().toLowerCase();
  return !n || of.some((x) => x?.toLowerCase().includes(n));
};

// ---------------------------------------------------------------- worth a look

type Odd = { id: string; name: string; flags: Flag[]; maker: Maker; exe: string | null; command: string | null; where: string; program: Program | null };
type OddActions = { say: (id: string, flags: Flag[], yes: boolean) => void; show: (exe: string) => void; end: (p: Program) => void };

function OddCard({ o, say, show, end }: { o: Odd } & OddActions) {
  return (
    <li className="run-odd">
      <div className="row">
        <b className="truncate">{o.name}</b>
        <span className="faint grow truncate">{o.where}</span>
        {o.exe && (
          <button className="btn sm ghost" onClick={() => show(o.exe!)}>
            <FolderOpen /> File location
          </button>
        )}
        {o.program && <EndButton p={o.program} end={end} />}
        <button className="btn sm" onClick={() => say(o.id, o.flags, true)} title="Stop pointing this one out, unless something else about it turns odd">
          I know this one
        </button>
      </div>
      <ul className="run-why">
        {reasons(o.flags, o.maker).map((r) => (
          <li key={r}>{r}</li>
        ))}
      </ul>
      <code className="truncate" title={o.command ?? o.exe ?? undefined}>
        {(o.flags.includes("hidden") || o.flags.includes("script") ? o.command : null) ?? o.exe}
      </code>
    </li>
  );
}

function EndButton({ p, end }: { p: Program; end: (p: Program) => void }) {
  // The one that was clicked, by when it started. If it closed and was opened
  // again meanwhile, that is another one, and needs asking about again.
  const [asked, setAsked] = useState<number | null>(null);
  const sure = asked === p.since;
  useEffect(() => {
    if (asked === null) return;
    const id = window.setTimeout(() => setAsked(null), 4000);
    return () => window.clearTimeout(id);
  }, [asked]);
  return (
    <button className={`btn sm ${sure ? "danger" : "ghost"}`} onClick={() => (sure ? (setAsked(null), end(p)) : setAsked(p.since))}>
      <X /> {sure ? "Sure? End it" : "End task"}
    </button>
  );
}

// ----------------------------------------------------------------- running now

/** `half`: what starts by itself couldn't be read, so only what runs was looked at. */
function NowView({ look, odd, fine, q, waiting, half, ...act }: { look: Look; odd: Odd[]; fine: Odd[]; q: string; waiting: boolean; half: boolean } & OddActions) {
  const [showFine, setShowFine] = useState(false);
  const shown = look.programs.filter((p) => matches(q, p.name, p.file, p.exe, madeBy(p.maker, p.me), does(p)));
  const own = shown.filter(windowsOwn);
  const rest = shown.filter((p) => !windowsOwn(p));
  const apps = rest.filter((p) => p.app);
  const back = rest.filter((p) => !p.app);
  const list = (of: Program[]) => (
    <ul className="list">
      {of.map((p) => (
        <ProgramRow key={p.key} p={p} show={act.show} end={act.end} />
      ))}
    </ul>
  );
  return (
    <>
      {!q.trim() && (
        <section aria-label="Worth a look">
          <h2 className="bay-h">{odd.length ? `Worth a look (${odd.length})` : "Worth a look"}</h2>
          {odd.length > 0 ? (
            <ul className="run-odds">
              {odd.map((o) => (
                <OddCard key={o.id} o={o} {...act} />
              ))}
            </ul>
          ) : (
            <p className="muted">{waiting ? "Checking who made each program…" : half ? "Nothing that's running stands out." : "Nothing stands out. That isn't a promise that all is well."}</p>
          )}
          {half && <p className="muted">Aru couldn't read what starts by itself, so nothing there was checked.</p>}
          {odd.length > 0 && waiting && <p className="faint">Still checking who made some of them…</p>}
          {fine.length > 0 && (
            <button className="btn sm ghost" aria-expanded={showFine} onClick={() => setShowFine(!showFine)}>
              {showFine ? <ChevronDown /> : <ChevronRight />} {fine.length} you know
            </button>
          )}
          {showFine && (
            <ul className="list">
              {fine.map((o) => (
                <li key={o.id} className="row run-fine">
                  <span className="truncate">{o.name}</span>
                  <span className="faint grow truncate">{reasons(o.flags, o.maker)[0]}</span>
                  <button className="btn sm ghost" onClick={() => act.say(o.id, o.flags, false)}>
                    Point it out again
                  </button>
                </li>
              ))}
            </ul>
          )}
        </section>
      )}
      {!shown.length && <p className="muted">Nothing running matches “{q}”.</p>}
      {apps.length > 0 && (
        <section aria-label="Apps">
          <h2 className="bay-h">Apps ({apps.length})</h2>
          {list(apps)}
        </section>
      )}
      {back.length > 0 && (
        <section aria-label="In the background">
          <h2 className="bay-h">In the background ({back.length})</h2>
          {list(back)}
        </section>
      )}
      {own.length > 0 && (
        <Folded title={`Part of Windows (${own.length})`} open={!!q.trim()}>
          {list(own)}
        </Folded>
      )}
    </>
  );
}

function Folded({ title, open, children }: { title: string; open: boolean; children: ReactNode }) {
  const [own, setOwn] = useState<boolean | null>(null);
  // A search opens it, and its end folds it, but a click in between counts.
  useEffect(() => setOwn(null), [open]);
  const on = own ?? open;
  return (
    <section aria-label={title}>
      <button className="run-fold" aria-expanded={on} onClick={() => setOwn(!on)}>
        {on ? <ChevronDown /> : <ChevronRight />} {title}
      </button>
      {on && children}
    </section>
  );
}

function Row({ name, count, sub, right, children }: { name: string; count?: number; sub: string; right?: ReactNode; children: ReactNode }) {
  const [open, setOpen] = useState(false);
  return (
    <li className={`run-row ${open ? "on" : ""}`}>
      <button aria-expanded={open} onClick={() => setOpen(!open)}>
        <span className="run-name">
          <span className="truncate" title={name}>
            {name}
          </span>
          {!!count && count > 1 && <span className="tm-count">{count}</span>}
        </span>
        <span className="run-tags">{right}</span>
        <span className="faint truncate" title={sub}>
          {sub}
        </span>
      </button>
      {open && <div className="run-more">{children}</div>}
    </li>
  );
}

const Fact = ({ k, children }: { k: string; children: ReactNode }) => (
  <>
    <dt>{k}</dt>
    <dd>{children}</dd>
  </>
);

/** A made-up date far back (or ahead) says nothing. */
const when = (secs: number | null) => (secs && secs > 946_684_800 ? relative(secs * 1000) : null);

function ProgramRow({ p, show, end }: { p: Program; show: (exe: string) => void; end: (p: Program) => void }) {
  const what = does(p);
  return (
    <Row
      name={p.name}
      count={p.pids.length}
      sub={madeBy(p.maker, p.me)}
      right={
        <>
          {p.mic && <Mic className="amber" aria-label="Using the microphone" />}
          {p.camera && <Camera className="amber" aria-label="Using the camera" />}
          {p.servers.length > 0 && <Globe aria-label="Connected to the internet" />}
        </>
      }
    >
      <dl>
        {what && <Fact k="What it does">{what}</Fact>}
        {p.me && p.maker.trust === "unsigned" && <Fact k="Maker">Aru isn't signed, because a certificate costs money. It would be on the “worth a look” list too.</Fact>}
        <Fact k="File">{p.exe ?? (p.maker.trust === "windows" ? "None: it's inside Windows" : "Windows didn't say")}</Fact>
        {when(p.since) && <Fact k="Running since">{when(p.since)}</Fact>}
        {when(p.added) && <Fact k="On this PC since">{when(p.added)}</Fact>}
        {p.commands.length > 0 && (
          <Fact k={p.commands.length > 1 ? "Commands" : "Command"}>
            {p.commands.map((c) => (
              <code key={c}>{c}</code>
            ))}
          </Fact>
        )}
        {p.servers.length > 0 && <Fact k="Connected to">{p.servers.slice(0, 8).join(", ") + (p.servers.length > 8 ? ` and ${p.servers.length - 8} more` : "")}</Fact>}
      </dl>
      <div className="row">
        {p.exe && (
          <button className="btn sm ghost" onClick={() => show(p.exe!)}>
            <FolderOpen /> File location
          </button>
        )}
        {!p.me && !windowsOwn(p) && <EndButton p={p} end={end} />}
      </div>
    </Row>
  );
}

// ------------------------------------------------------------ starts by itself

function StartsView({ starters, seen, err, q, show, go }: { starters: Starter[] | null; seen: Seen | null; err: string | null; q: string; show: (exe: string) => void; go: (id: string) => void }) {
  if (!starters) return err ? <Notice>{err}</Notice> : <Spinner />;
  const now = Date.now() / 1000;
  const shown = starters.filter((s) => matches(q, s.name, s.command, s.exe, madeBy(s.maker, s.me)));
  const quiet = (s: Starter) => byMicrosoft(s.maker) && !s.flags.length;
  const fresh = seen ? shown.filter((s) => !quiet(s) && newSince(seen, s.id, now)) : [];
  const rest = shown.filter((s) => !quiet(s) && !fresh.includes(s));
  const ms = shown.filter(quiet);
  const row = (s: Starter) => {
    const since = seen && newSince(seen, s.id, now);
    return (
      <Row key={s.id} name={s.name} sub={madeBy(s.maker, s.me)} right={since ? <span className="run-new">New</span> : null}>
        <dl>
          <Fact k="Starts">{startsWhen(s)}</Fact>
          {since && <Fact k="First seen">{when(since)}</Fact>}
          {s.flags.length > 0 && <Fact k="Worth a look">{reasons(s.flags, s.maker).join(" ")}</Fact>}
          <Fact k="File">{s.exe ?? "Aru couldn't find it"}</Fact>
          {when(s.added) && <Fact k="On this PC since">{when(s.added)}</Fact>}
          <Fact k="Command">
            <code>{s.command}</code>
          </Fact>
        </dl>
        <div className="row">
          {s.exe && (
            <button className="btn sm ghost" onClick={() => show(s.exe!)}>
              <FolderOpen /> File location
            </button>
          )}
          {s.how === "signin" && s.me && (
            <button className="btn sm ghost" onClick={() => void api.openMain("settings")}>
              Turn it off in Settings
            </button>
          )}
          {s.how === "signin" && !s.me && (
            <button
              className="btn sm ghost"
              onClick={() => {
                localStorage.setItem("aru.stats.view", "startup");
                go("stats");
              }}
            >
              Turn it off in Startup apps
            </button>
          )}
        </div>
      </Row>
    );
  };
  const part = (title: string, of: Starter[]) =>
    of.length > 0 && (
      <section aria-label={title}>
        <h2 className="bay-h">
          {title} ({of.length})
        </h2>
        <ul className="list">{of.map(row)}</ul>
      </section>
    );
  return (
    <>
      {seen && !fresh.length && !q.trim() && <p className="muted">{seen.from > now - 60 ? "This is Aru's first look. From now on, anything that joins this list is marked as new." : "Nothing new in the last week."}</p>}
      {!shown.length && <p className="muted">Nothing that starts by itself matches “{q}”.</p>}
      {part("New this week", fresh)}
      {part("When you sign in", rest.filter((s) => s.how === "signin"))}
      {part("With Windows", rest.filter((s) => s.how === "service"))}
      {part("Scheduled", rest.filter((s) => s.how === "task"))}
      {ms.length > 0 && (
        <Folded title={`From Microsoft (${ms.length})`} open={!!q.trim()}>
          <ul className="list">{ms.map(row)}</ul>
        </Folded>
      )}
    </>
  );
}

// ------------------------------------------------------- mic, camera, internet

function UsesView({ look }: { look: Look }) {
  const live = look.uses.filter((u) => !u.to);
  const past = look.uses.filter((u) => u.to);
  const online = look.programs.filter((p) => p.servers.length).sort((a, b) => b.servers.length - a.servers.length || a.name.localeCompare(b.name));
  const use = (u: MicUse) => (
    <li key={`${u.what}${u.exe ?? u.name}${u.from}`} className="row run-use">
      {u.what === "mic" ? <Mic className={u.to ? "" : "amber"} /> : <Camera className={u.to ? "" : "amber"} />}
      <span className="truncate" title={u.exe ?? undefined}>
        {u.name}
      </span>
      <span className="faint grow">{u.what === "mic" ? "Microphone" : "Camera"}</span>
      <span className="faint">{u.to ? relative(u.to * 1000) : `for ${duration(Math.max(60, Date.now() / 1000 - u.from))}`}</span>
    </li>
  );
  return (
    <>
      <section aria-label="Microphone and camera now">
        <h2 className="bay-h">Microphone and camera, now</h2>
        {live.length ? <ul className="list">{live.map(use)}</ul> : <p className="muted">Windows says nothing is using them.</p>}
      </section>
      {past.length > 0 && (
        <section aria-label="Microphone and camera earlier">
          <h2 className="bay-h">Earlier this week</h2>
          <ul className="list">{past.map(use)}</ul>
        </section>
      )}
      <section aria-label="Connected to the internet">
        <h2 className="bay-h">Connected to the internet, now ({online.length})</h2>
        {online.length ? (
          <ul className="list">
            {online.map((p) => (
              <Row key={p.key} name={p.name} sub={madeBy(p.maker, p.me)} right={<span className="faint">{plural(p.servers.length, "connection")}</span>}>
                <dl>
                  <Fact k="Connected to">{p.servers.join(", ")}</Fact>
                  <Fact k="File">{p.exe ?? "Windows didn't say"}</Fact>
                </dl>
              </Row>
            ))}
          </ul>
        ) : (
          <p className="muted">Nothing is connected.</p>
        )}
        <p className="faint run-note">Browsers and calls also use a faster kind of connection that Windows doesn't list.</p>
      </section>
    </>
  );
}
