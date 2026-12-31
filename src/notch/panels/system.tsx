import {
  Cloud,
  CloudDrizzle,
  CloudFog,
  CloudLightning,
  CloudRain,
  CloudSun,
  FolderOpen,
  Lock,
  Moon,
  RefreshCw,
  RotateCcw,
  Search,
  Snowflake,
  Sun,
  X,
  type IconType,
} from "../../ui/icons";
import { useEffect, useRef, useState, type ReactNode } from "react";
import {
  api,
  errText,
  type BluetoothDevice,
  type Place,
  type ProcGroup,
  type ProcSnapshot,
} from "../../lib/api";
import { bytes, dayLong, duration, hourLabel, isoDay, pct, plural, relative, tempC, weekdayNarrow, weekdayShort, windSpeed } from "../../lib/format";
import { useAsync, useDebounced, useNow, useSettings } from "../../lib/hooks";
import { Meter, Notice, Seg, Spinner, Switch } from "../../ui/controls";
import { CollectControl } from "../../ui/collect";
import { Led } from "../../ui/Led";
import { useNotch } from "../data";
import { fileIcon } from "../fileicon";
import { restartAsks, useRestart } from "../restart";
import { FILE_MANAGER, IS_LINUX, IS_MAC, OS_NAME } from "../../lib/platform";

// -------------------------------------------------------------------- stats

function NetGraph({ samples }: { samples: [number, number][] }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const c = ref.current;
    const ctx = c?.getContext("2d");
    if (!c || !ctx) return;
    const dpr = window.devicePixelRatio || 1;
    const w = c.clientWidth;
    const h = c.clientHeight;
    c.width = w * dpr;
    c.height = h * dpr;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    const max = Math.max(64 * 1024, ...samples.flat());
    const n = 60;
    const bw = w / n;
    samples.forEach(([down, up], i) => {
      const x = (n - samples.length + i) * bw;
      const dh = (down / max) * (h / 2 - 2);
      const uh = (up / max) * (h / 2 - 2);
      ctx.fillStyle = "#ffb23f";
      ctx.fillRect(x + 1, h / 2 - dh, bw - 2, dh);
      ctx.fillStyle = "#a8a8b0";
      ctx.fillRect(x + 1, h / 2 + 1, bw - 2, uh);
    });
    ctx.fillStyle = "#26262b";
    ctx.fillRect(0, h / 2, w, 1);
  }, [samples]);
  return (
    <canvas
      ref={ref}
      className="netgraph"
      role="img"
      aria-label="Network traffic, last two minutes: downloads above the line, uploads below"
    />
  );
}

type StatsView = "procs" | "perf" | "startup";
const VIEW_KEY = "aru.stats.view";

export function StatsPanel() {
  const [view, setViewState] = useState<StatsView>(
    () => (localStorage.getItem(VIEW_KEY) as StatsView) || "procs",
  );
  const setView = (v: StatsView) => {
    localStorage.setItem(VIEW_KEY, v);
    setViewState(v);
  };
  const tabs = (
    <Seg
      label="View"
      value={view}
      onChange={setView}
      options={[
        { value: "procs", label: "Processes" },
        { value: "perf", label: "Performance" },
        { value: "startup", label: IS_MAC ? "Login items" : "Startup apps" },
      ]}
    />
  );
  // Processes puts the tabs in line with its search box, so the list gets
  // the height a second row would take.
  if (view === "procs") return <ProcessesView tabs={tabs} />;
  return (
    <div className="tm">
      {tabs}
      {view === "perf" ? (
        <PerformanceView />
      ) : (
        <StartupView />
      )}
    </div>
  );
}

/** Poll only while the window is visible: nothing runs in the background. */
function useProcs(ms: number) {
  const [snap, setSnap] = useState<ProcSnapshot | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const tick = useRef<() => void>(() => {});
  tick.current = () => {
    if (document.hidden) return;
    api
      .procs()
      .then((s) => {
        setSnap(s);
        setErr(null);
      })
      .catch((e) => setErr(errText(e)));
  };
  useEffect(() => {
    tick.current();
    const id = window.setInterval(() => tick.current(), ms);
    return () => window.clearInterval(id);
  }, [ms]);
  return { snap, err, refresh: () => tick.current() };
}

type SortKey = "name" | "cpu" | "mem" | "disk";

/** Task Manager tints busy cells; 0 = calm, 3 = very busy. */
export function heat(kind: "cpu" | "mem" | "disk", v: number): number {
  const steps =
    kind === "cpu"
      ? [5, 25, 60]
      : kind === "mem"
        ? [500e6, 1.5e9, 4e9]
        : [1e6, 20e6, 100e6];
  return steps.filter((t) => v >= t).length;
}

export function sortGroups(
  list: ProcGroup[],
  key: SortKey,
  desc: boolean,
): ProcGroup[] {
  const out = [...list].sort((a, b) => {
    const d =
      key === "name"
        ? a.name.localeCompare(b.name, undefined, { sensitivity: "base" })
        : a[key] - b[key];
    return d !== 0 ? d : a.name.localeCompare(b.name);
  });
  return desc ? out.reverse() : out;
}

function ProcessesView({ tabs }: { tabs: ReactNode }) {
  const { stats } = useNotch();
  const { snap, err: loadErr, refresh } = useProcs(2000);
  const [q, setQ] = useState("");
  const [sort, setSort] = useState<{ key: SortKey; desc: boolean }>({
    key: "cpu",
    desc: true,
  });
  const [sel, setSel] = useState<string | null>(null);
  const [sure, setSure] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const re = useRestart();
  const over = !re || re.stage === "done" || re.stage === "failed";
  // How it went is said for a while, unless something else happened since.
  const [seen, setSeen] = useState<number | null>(null);
  useEffect(() => {
    if (!re || !over) return;
    refresh();
    const id = window.setTimeout(() => setSeen(re.id), 10_000);
    return () => window.clearTimeout(id);
  }, [re?.id, over]);

  useEffect(() => {
    if (!sure) return;
    const id = window.setTimeout(() => setSure(null), 4000);
    return () => window.clearTimeout(id);
  }, [sure]);

  if (!snap)
    return (
      <div className="tm">
        {tabs}
        {loadErr ? (
          <Notice>{loadErr}</Notice>
        ) : (
          <div className="empty">
            <Spinner />
          </div>
        )}
      </div>
    );

  const needle = q.trim().toLowerCase();
  const shown = needle
    ? snap.groups.filter(
        (g) =>
          g.name.toLowerCase().includes(needle) ||
          (g.exe ?? "").toLowerCase().includes(needle) ||
          g.pids.some((p) => String(p) === needle),
      )
    : snap.groups;
  const sorted = sortGroups(shown, sort.key, sort.desc);
  const apps = sorted.filter((g) => g.app);
  const bg = sorted.filter((g) => !g.app);
  const picked = shown.find((g) => g.key === sel) ?? null;
  const totCpu = stats?.cpu ?? snap.groups.reduce((n, g) => n + g.cpu, 0);
  const totMem = stats && stats.mem_total > 0 ? (stats.mem_used / stats.mem_total) * 100 : null;
  const totDisk = snap.groups.reduce((n, g) => n + g.disk, 0);

  const restart = (g: ProcGroup) => {
    if (!g.restart || !over) return;
    setSure(null);
    setErr(null);
    setNote(null);
    if (re) setSeen(re.id);
    api.procsRestart(g.key).catch((e) => setErr(errText(e)));
  };
  const doing = re && re.id !== seen && !restartAsks(re) ? (re.stage === "closing" ? `Closing ${re.name}…` : re.stage === "starting" ? `Starting ${re.name} again…` : re.why) : null;

  const endTask = (g: ProcGroup) => {
    if (g.critical) return;
    if (re && over) setSeen(re.id);
    // Background programs have no window to lose; ask once before ending.
    if (!g.app && sure !== g.key) {
      setSure(g.key);
      return;
    }
    setSure(null);
    setBusy(true);
    setErr(null);
    api
      .procsEnd(g.pids)
      .then(() => {
        setNote(`Ended ${g.name}.`);
        setSel(null);
        window.setTimeout(refresh, 400);
      })
      .catch((e) => setErr(errText(e)))
      .finally(() => setBusy(false));
  };

  const head = (key: SortKey, label: string, extra: string) => {
    const on = sort.key === key;
    return (
      <button
        className={`tm-th ${key === "name" ? "tm-name" : "num"} ${on ? "on" : ""}`}
        onClick={() => setSort({ key, desc: on ? !sort.desc : key !== "name" })}
        aria-pressed={on}
        title={on ? (sort.desc ? "Highest first. Click to turn it round" : "Lowest first. Click to turn it round") : "Sort by this"}
      >
        {key !== "name" && <span className="tm-total">{extra}</span>}
        <span>
          {label}
          {on && (sort.desc ? " ▾" : " ▴")}
        </span>
      </button>
    );
  };

  const row = (g: ProcGroup) => (
    <li key={g.key} className="tm-li">
      <button
        className={`tm-row ${sel === g.key ? "on" : ""}`}
        onClick={() => setSel(sel === g.key ? null : g.key)}
        aria-pressed={sel === g.key}
        onKeyDown={(e) => {
          if (e.key !== "Delete" || e.repeat || e.nativeEvent.isComposing || e.defaultPrevented) return;
          if (sel === g.key && !busy) endTask(g);
        }}
        onDoubleClick={() => { if (!busy) endTask(g); }}
        title={g.exe ?? g.name}
      >
        <span className="tm-name truncate">
          {g.name}
          {g.pids.length > 1 && (
            <span className="tm-count">{g.pids.length}</span>
          )}
        </span>
        <span className={`num tm-c h${heat("cpu", g.cpu)}`}>
          {g.cpu.toFixed(1)}%
        </span>
        <span className={`num tm-c h${heat("mem", g.mem)}`}>
          {bytes(g.mem)}
        </span>
        <span className={`num tm-c h${heat("disk", g.disk)}`}>
          {g.disk < 1024 ? "0" : `${bytes(g.disk)}/s`}
        </span>
      </button>
      {g.restart && (
        <button className="icon-btn tm-again" aria-label={`Restart ${g.name}`} data-tip="Restart" disabled={busy || !over} onClick={() => restart(g)}>
          <RotateCcw />
        </button>
      )}
    </li>
  );

  return (
    <div className="tm-procs">
      <div className="tm-top">
        <div className="row">
          {tabs}
          <label className="search grow">
            <Search width={14} />
            <input
              className="field"
              placeholder="Search by name, file or PID"
              value={q}
              onChange={(e) => { setQ(e.target.value); setSure(null); }}
              aria-label="Search processes"
            />
          </label>
          {picked && (
            <>
              {picked.exe && (
                <button
                  className="btn ghost sm"
                  onClick={() =>
                    api
                      .showInFolder(picked.exe!)
                      .catch((e) => setErr(errText(e)))
                  }
                  title={`Show in ${FILE_MANAGER}`}
                >
                  <FolderOpen /> File location
                </button>
              )}
              {picked.restart && (
                <button className="btn sm" disabled={busy || !over} title="Close it, end everything it left running and open it again" onClick={() => restart(picked)}>
                  <RotateCcw /> Restart
                </button>
              )}
              <button
                className={`btn sm ${sure === picked.key ? "danger" : ""}`}
                disabled={picked.critical || busy}
                title={
                  picked.critical
                    ? `${picked.name} is part of ${OS_NAME} or Aru, so it can't be ended here.`
                    : "End task (Delete)"
                }
                onClick={() => endTask(picked)}
              >
                <X /> {sure === picked.key ? "Sure? End it" : "End task"}
              </button>
            </>
          )}
        </div>
        {(err || doing || note) && (
          <p className={err || (doing && re?.stage === "failed") ? "tm-msg bad" : "tm-msg"} role="status">
            {err ?? doing ?? note}
            {doing && re?.stage === "waiting" && (
              <button className="btn ghost sm" onClick={() => void api.procsRestartAnswer(re.id, "stop").catch((e) => setErr(errText(e)))}>
                Don't restart
              </button>
            )}
          </p>
        )}
        <div className="tm-head">
          {head("name", `Name · ${snap.processes} processes`, "")}
          {head("cpu", "CPU", `${Math.round(totCpu)}%`)}
          {head(
            "mem",
            "Memory",
            totMem == null ? "" : `${Math.round(totMem)}%`,
          )}
          {head("disk", "Disk", totDisk < 1024 ? "0" : `${bytes(totDisk)}/s`)}
        </div>
      </div>
      <div className="tm-table" role="group" aria-label="Running programs">
        {sorted.length === 0 && (
          <p className="muted">Nothing running matches “{q}”.</p>
        )}
        {apps.length > 0 && <h3 className="tm-sec">Apps ({apps.length})</h3>}
        <ul className="list">{apps.map(row)}</ul>
        {bg.length > 0 && <h3 className="tm-sec">Background ({bg.length})</h3>}
        <ul className="list">{bg.map(row)}</ul>
      </div>
    </div>
  );
}

function CoreBars({ snap }: { snap: ProcSnapshot }) {
  const threads = snap.cores.length;
  const mhz = Math.max(0, ...snap.cores.map((c) => c.mhz));
  return (
    <div className="stat wide">
      <div className="row">
        <h2 className="bay-h grow truncate">{snap.cpu_name || "Processor"}</h2>
        <span className="faint num">
          {snap.physical_cores ? `${snap.physical_cores} cores · ` : ""}
          {threads} threads{mhz ? ` · ${(mhz / 1000).toFixed(2)} GHz` : ""} ·{" "}
          {snap.processes} processes
        </span>
      </div>
      <div
        className="tm-cores"
        role="group"
        aria-label="Load on each processor thread"
      >
        {snap.cores.map((c, i) => (
          <span
            key={i}
            className="tm-core"
            title={`Thread ${i + 1}: ${Math.round(c.usage)}%`}
          >
            <i
              style={{ height: `${Math.max(2, Math.min(100, c.usage))}%` }}
              className={c.usage >= 90 ? "hot" : ""}
            />
          </span>
        ))}
      </div>
    </div>
  );
}

/** Connected Bluetooth devices that say how full they are; nothing without any. */
function BluetoothBatteries() {
  const [devices, setDevices] = useState<BluetoothDevice[]>([]);
  useEffect(() => {
    const load = () => void api.bluetoothDevices().then(setDevices).catch(() => {});
    load();
    const id = window.setInterval(load, 60_000);
    return () => window.clearInterval(id);
  }, []);
  if (!devices.length) return null;
  return (
    <div className="stat wide">
      <h2 className="bay-h">Bluetooth</h2>
      <ul className="bt-list">
        {devices.map((d) => (
          <li key={d.id} title={d.parts ?? undefined}>
            <span className="truncate">{d.name}</span>
            <Meter value={d.battery} label={`${d.name} battery`} hot={101} />
            {/* With one part of a set known, that isn't the level of the whole. */}
            <span className="num faint">{d.parts && !d.parts.includes(",") ? d.parts : `${d.battery}%`}</span>
          </li>
        ))}
      </ul>
    </div>
  );
}

function PerformanceView() {
  const { stats: s, net } = useNotch();
  const { snap } = useProcs(2000);
  if (!s)
    return (
      <div className="empty">
        <Spinner />
      </div>
    );
  const mem = s.mem_total > 0 ? (s.mem_used / s.mem_total) * 100 : null;
  const disk = s.disk_total > 0 ? (s.disk_used / s.disk_total) * 100 : null;
  return (
    <div className="statsp">
      <div className="stat">
        <h2 className="bay-h">CPU</h2>
        <Led text={`${Math.round(s.cpu)}%`} dot={5} />
        <Meter value={s.cpu} label="CPU load" />
      </div>
      <div className="stat">
        <h2 className="bay-h">Memory</h2>
        <Led text={mem == null ? "--" : pct(mem)} dot={5} />
        <Meter value={mem ?? 0} label="Memory used" />
        <p className="faint">
          {bytes(s.mem_used)} of {bytes(s.mem_total)}
        </p>
      </div>
      <div className="stat">
        <h2 className="bay-h">{IS_MAC || IS_LINUX ? "Disk" : "Disk C:"}</h2>
        <Led text={disk == null ? "--" : pct(disk)} dot={5} />
        <Meter value={disk ?? 0} label="Disk used" hot={92} />
        <p className="faint">{bytes(s.disk_total - s.disk_used)} free</p>
      </div>
      <div className="stat">
        <h2 className="bay-h">Battery</h2>
        {s.battery != null ? (
          <>
            <Led text={`${s.battery}%`} dot={5} />
            <Meter value={s.battery} label="Battery charge" hot={101} />
            <p className="faint">{s.charging ? "Plugged in" : "On battery"}</p>
          </>
        ) : (
          <p className="muted">No battery. Running on mains.</p>
        )}
      </div>
      <BluetoothBatteries />
      {snap && <CoreBars snap={snap} />}
      <div className="stat wide">
        <div className="row">
          <h2 className="bay-h grow">Network</h2>
          <span className="num">
            <span className="amber">↓ {bytes(s.net_down)}/s</span> ·{" "}
            <span>↑ {bytes(s.net_up)}/s</span>
          </span>
        </div>
        <NetGraph samples={net} />
        <p className="faint">Up for {duration(s.uptime_secs)}</p>
      </div>
    </div>
  );
}

function StartupView() {
  const list = useAsync(() => api.startupApps(), []);
  const [err, setErr] = useState<string | null>(null);
  const settingsBtn = (
    <button
      className="btn ghost sm"
      onClick={() => api.startupAppsSettings().catch((e) => setErr(errText(e)))}
    >
      {IS_MAC ? "Open Login Items" : IS_LINUX ? "Open autostart settings" : "Open in Settings"}
    </button>
  );
  if (IS_MAC)
    return (
      <div className="tm-startup">
        <p className="muted">
          Apps that open when you log in are listed in System Settings, under
          General › Login Items.
        </p>
        <div className="row">{settingsBtn}</div>
        {err && <Notice>{err}</Notice>}
      </div>
    );
  const items = list.data ?? [];
  const on = items.filter((i) => i.enabled).length;
  return (
    <div className="tm-startup">
      <div className="row">
        <p className="faint grow">
          {list.data
            ? `${on} of ${items.length} open when you sign in.${IS_LINUX ? " Changes take effect next sign-in." : " Changes match Task Manager and take effect next sign-in."}`
            : "Reading start-up apps…"}
        </p>
        {settingsBtn}
      </div>
      {(err || list.error) && <Notice>{err ?? list.error}</Notice>}
      {list.data && items.length === 0 && (
        <p className="muted">Nothing else starts {IS_LINUX ? "when you sign in" : "with Windows"}.</p>
      )}
      <ul className="list">
        {items.map((it) => (
          <li key={it.id} className="tm-su">
            <div className="grow tm-su-text">
              <span className="truncate">{it.name}</span>
              <span className="faint truncate" title={it.command}>
                {it.scope === "All users" ? "All users · " : ""}
                {it.command}
              </span>
            </div>
            {it.exe && (
              <button
                className="icon-btn"
                aria-label={`Show ${it.name} in ${FILE_MANAGER}`}
                title={`Show in ${FILE_MANAGER}`}
                onClick={() =>
                  api.showInFolder(it.exe!).catch((e) => setErr(errText(e)))
                }
              >
                <FolderOpen />
              </button>
            )}
            <span
              title={
                it.can_change
                  ? ""
                  : "Starts for every user: needs an administrator to change"
              }
              className={it.can_change ? "" : "tm-locked"}
            >
              <Switch
                on={it.enabled}
                label={`Open ${it.name} at sign-in`}
                onChange={(v) => {
                  if (!it.can_change) {
                    setErr(
                      `${it.name} starts for every user, so changing it needs an administrator. ${IS_LINUX ? "Use your system's startup settings." : "Use Task Manager › Startup apps."}`,
                    );
                    return;
                  }
                  setErr(null);
                  list.set(
                    items.map((x) =>
                      x.id === it.id ? { ...x, enabled: v } : x,
                    ),
                  );
                  api.startupAppSet(it.id, v).catch((e) => {
                    setErr(errText(e));
                    void list.reload();
                  });
                }}
              />
            </span>
          </li>
        ))}
      </ul>
    </div>
  );
}

// -------------------------------------------------------------- screen time

export function ScreenTimePanel() {
  const [today, setToday] = useState(isoDay);
  const [day, setDay] = useState(today);
  const [sureClear, setSureClear] = useState(false);
  const [clearError, setClearError] = useState<string | null>(null);
  const week = useAsync(() => api.screentimeWeek(today), [today]);
  const apps = useAsync(() => api.screentimeDay(day), [day]);
  useEffect(() => {
    const id = window.setInterval(() => {
      setToday(isoDay());
      void week.reload();
      void apps.reload();
    }, 30_000);
    return () => window.clearInterval(id);
  }, [day]);
  const w = week.data ?? [];
  const sel = w.find((d) => d.day === day)?.seconds ?? 0;
  const idx = w.findIndex((d) => d.day === day);
  const prev = idx > 0 ? w[idx - 1].seconds : 0;
  const delta = prev ? Math.round(((sel - prev) / prev) * 100) : null;
  const max = Math.max(1, ...w.map((d) => d.seconds));
  const list = apps.data ?? [];
  const top = list[0];

  return (
    <div className="stp">
      <div className="stp-head">
        <div>
          <h2 className="bay-h">
            {day === today
              ? "Today"
              : dayLong(new Date(day + "T00:00"), "short")}
          </h2>
          <Led text={sel < 60 ? "0M" : duration(sel).toUpperCase()} dot={5} fit />
          <p className="faint">
            {!list.length
              ? ""
              : delta == null
              ? "No data the day before"
              : `${delta >= 0 ? "▲" : "▼"} ${Math.abs(delta)}% vs the day before`}
            {top && ` · most: ${top.name} · ${plural(list.length, "app")}`}
          </p>
        </div>
        <div className="stp-week" role="group" aria-label="Last 7 days">
          {w.map((d) => (
            <button
              key={d.day}
              className={`stp-bar ${d.day === day ? "on" : ""}`}
              onClick={() => setDay(d.day)}
              title={`${dayLong(new Date(d.day + "T00:00"), "short")}: ${duration(d.seconds)}`}
              aria-pressed={d.day === day}
              aria-label={`${d.day}: ${duration(d.seconds)}`}
            >
              <i
                style={{ height: `${Math.max(3, (d.seconds / max) * 100)}%` }}
              />
              <span>
                {weekdayNarrow(new Date(d.day + "T00:00"))}
              </span>
            </button>
          ))}
        </div>
      </div>
      <div className="row">
        <CollectControl what="Record screen time" modeKey="screentime" pauseKey="screentime_pause_until" />
        <span className="grow" />
        <button
          className="btn ghost sm"
          disabled={!w.some((d) => d.seconds > 0)}
          onClick={() => {
            if (!sureClear) return setSureClear(true);
            setSureClear(false);
            setClearError(null);
            void api.screentimeClear().then(() => Promise.all([week.reload(), apps.reload()])).catch((e) => setClearError(errText(e)));
          }}
          onBlur={() => setSureClear(false)}
        >
          {sureClear ? "Sure? Delete all" : "Clear history"}
        </button>
      </div>
      {clearError && <Notice>{clearError}</Notice>}
      {week.error || apps.error ? <Notice>{week.error || apps.error}</Notice> : !apps.data ? <Spinner /> : list.length === 0 ? (
        <p className="muted">
          Nothing recorded {day === today ? "yet today" : "that day"}. Aru
          counts the app in front, and pauses after 2 minutes without input.
        </p>
      ) : (
        <ul className="list stp-apps">
          {list.slice(0, 20).map((a) => (
            <li key={a.app}>
              <span className="truncate stp-name">{a.name}</span>
              <span className="stp-track">
                <i
                  style={{ width: `${(a.seconds / Math.max(1, list[0].seconds)) * 100}%` }}
                />
              </span>
              <span className="num faint">{sel > 0 ? `${Math.round((a.seconds / sel) * 100)}%` : ""}</span>
              <span className="num">{duration(a.seconds)}</span>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

// ----------------------------------------------------------- quick controls

export function ControlsPanel() {
  const now = useNow(10_000);
  const awake = useAsync(() => api.awakeGet(), []);
  const dark = useAsync(() => api.darkModeGet(), []);
  const [err, setErr] = useState<string | null>(null);
  const [chosen, setChosen] = useState(15);
  const a = awake.data && awake.data > 0 && awake.data * 1000 <= now ? 0 : awake.data ?? 0;
  const mode = a === 0 ? 0 : a === -1 ? -1 : chosen;
  const setAwake = (m: number) => {
    setErr(null);
    return api
      .awakeSet(m)
      .then((until) => {
        if (m > 0) setChosen(m);
        awake.set(until);
      })
      .catch((e) => setErr(errText(e)));
  };

  return (
    <div className="ctl">
      <div className={`ctl-row ${a !== 0 ? "live" : ""}`}>
        <Sun />
        <div className="grow">
          <h2 className="bay-h">Keep awake</h2>
          <p className="faint">
            {a === 0
              ? `Screen and ${IS_MAC ? "Mac" : IS_LINUX ? "computer" : "PC"} sleep as usual.`
              : a === -1
                ? "Staying awake until you turn it off."
                : `Staying awake, ${relative(a * 1000, now).replace("in ", "")} left.`}
          </p>
        </div>
        <Seg
          label="Keep awake"
          value={mode}
          onChange={(v) => void setAwake(v)}
          options={[
            { value: 0, label: "Off" },
            { value: 15, label: "15 min" },
            { value: 60, label: "1 hour" },
            { value: -1, label: "Until off" },
          ]}
        />
      </div>
      <div className="ctl-row">
        <Moon />
        <div className="grow">
          <h2 className="bay-h">Dark mode</h2>
          <p className="faint">
            {IS_MAC ? "macOS appearance" : IS_LINUX ? "Desktop and app theme" : "Windows and app theme"}
          </p>
        </div>
        {dark.data != null && (
          <Switch
            on={dark.data}
            label="Dark mode"
            onChange={(v) => {
              setErr(null);
              dark.set(v);
              api.darkModeSet(v).catch((e) => {
                setErr(errText(e));
                void dark.reload();
              });
            }}
          />
        )}
      </div>
      <div className="ctl-row">
        <Lock />
        <div className="grow">
          <h2 className="bay-h">{IS_MAC ? "Lock Mac" : IS_LINUX ? "Lock screen" : "Lock PC"}</h2>
          <p className="faint">
            {IS_MAC ? "Same as Control-Command-Q" : IS_LINUX ? "Same as Super + L" : "Same as Windows + L"}
          </p>
        </div>
        <button
          className="btn"
          onClick={() => api.lockPc().catch((e) => setErr(errText(e)))}
        >
          Lock now
        </button>
      </div>
      {err && <Notice>{err}</Notice>}
    </div>
  );
}

// ---------------------------------------------------------------- downloads

export function DownloadsPanel() {
  const [days, setDays] = useState(3);
  const list = useAsync(() => api.downloads(days), [days]);
  const [err, setErr] = useState<string | null>(null);
  const now = useNow(60_000);
  return (
    <div className="dlp">
      <div className="row">
        <Seg
          label="How far back"
          value={days}
          onChange={setDays}
          options={[
            { value: 1, label: "Today" },
            { value: 3, label: "3 days" },
            { value: 7, label: "Week" },
          ]}
        />
        <span className="grow" />
        <button className="btn ghost sm" disabled={list.loading} onClick={() => { setErr(null); void list.reload(); }}>
          <RefreshCw className={list.loading ? "spin" : ""} /> Refresh
        </button>
      </div>
      {err && <Notice>{err}</Notice>}
      {list.error && <Notice>{list.error}</Notice>}
      {!list.loading && !list.error && list.data?.length === 0 && (
        <p className="muted">Nothing downloaded in this time.</p>
      )}
      <ul className="list">
        {(list.data ?? []).map((d) => {
          const Kind = fileIcon(d.name, d.is_dir);
          return (
            <li key={d.path} className="dl">
              <button
                className="dl-open grow"
                onClick={() =>
                  api.fileOpen(d.path).catch((e) => setErr(errText(e)))
                }
                title={d.path}
              >
                <Kind width={16} className="faint" />
                <span className="truncate grow">{d.name}</span>
                <span className="faint num">
                  {d.is_dir ? "Folder" : bytes(d.size)}
                </span>
                <span className="faint">{relative(d.modified, now)}</span>
              </button>
              <button
                className="icon-btn"
                aria-label={`Show ${d.name} in ${FILE_MANAGER}`}
                title={`Show in ${FILE_MANAGER}`}
                onClick={() =>
                  api.showInFolder(d.path).catch((e) => setErr(errText(e)))
                }
              >
                <FolderOpen />
              </button>
            </li>
          );
        })}
      </ul>
    </div>
  );
}

// ------------------------------------------------------------------ weather

export function weatherIcon(code: number, day = true): IconType {
  if (code === 0 || code === 1) return day ? Sun : Moon;
  if (code === 2) return CloudSun;
  if (code === 3) return Cloud;
  if (code === 45 || code === 48) return CloudFog;
  if (code >= 51 && code <= 57) return CloudDrizzle;
  if ((code >= 61 && code <= 67) || (code >= 80 && code <= 82))
    return CloudRain;
  if ((code >= 71 && code <= 77) || code === 85 || code === 86)
    return Snowflake;
  if (code >= 95) return CloudLightning;
  return Cloud;
}

export function WeatherPanel() {
  const { weather: w, refreshWeather } = useNotch();
  const { s, set } = useSettings();
  const unit = s["weather.unit"] === "F" ? "F" : "C";
  const [searching, setSearching] = useState(false);
  if (!w || searching)
    return (
      <CitySearch
        onDone={() => {
          setSearching(false);
          refreshWeather(true);
        }}
        onCancel={w ? () => setSearching(false) : undefined}
      />
    );
  const Icon = weatherIcon(w.code, w.is_day);
  const lo = Math.min(...w.days.map((d) => d.min_c));
  const hi = Math.max(...w.days.map((d) => d.max_c));
  return (
    <div className="wp">
      <div className="wp-now">
        <div className="row">
          <h2 className="bay-h grow truncate">{w.place}</h2>
          <Seg
            label="Units"
            value={unit}
            onChange={(v) => void set("weather.unit", v)}
            options={[
              { value: "C", label: "°C" },
              { value: "F", label: "°F" },
            ]}
          />
        </div>
        <div className="row wp-big">
          <Icon width={40} height={40} className="amber" />
          <Led text={tempC(w.temp_c, unit)} dot={7} className="wp-temp" fit />
        </div>
        <p>
          {w.label} · H {tempC(w.days[0]?.max_c ?? w.temp_c, unit)} L{" "}
          {tempC(w.days[0]?.min_c ?? w.temp_c, unit)}
        </p>
        <dl className="wp-facts">
          <div>
            <dt>Feels like</dt>
            <dd>{tempC(w.feels_c, unit)}</dd>
          </div>
          <div>
            <dt>Humidity</dt>
            <dd>{w.humidity}%</dd>
          </div>
          <div>
            <dt>Wind</dt>
            <dd>{windSpeed(w.wind_kmh, unit)}</dd>
          </div>
          <div>
            <dt>Rain</dt>
            <dd>{w.rain_pct}%</dd>
          </div>
        </dl>
        <button className="btn sm wp-city" onClick={() => setSearching(true)}>
          Change city
        </button>
      </div>
      <div className="wp-side">
        <ol className="wp-hours" aria-label="Next 12 hours" tabIndex={0}>
          {w.hours.map((h) => {
            const HI = weatherIcon(h.code);
            return (
              <li key={h.time}>
                <span className="faint">{hourLabel(h.time)}</span>
                <HI width={16} />
                <span className="num">{tempC(h.temp_c, unit)}</span>
                {h.rain_pct >= 20 && (
                  <span className="wp-rain num">{h.rain_pct}%</span>
                )}
              </li>
            );
          })}
        </ol>
        <ul className="list wp-days" aria-label="Next 7 days">
          {w.days.map((d, i) => {
            const DI = weatherIcon(d.code);
            const left = ((d.min_c - lo) / (hi - lo || 1)) * 100;
            const width = ((d.max_c - d.min_c) / (hi - lo || 1)) * 100;
            return (
              <li key={d.date}>
                <span className="wp-dow">
                  {i === 0
                    ? "Today"
                    : weekdayShort(new Date(d.date + "T00:00"))}
                </span>
                <DI width={16} />
                <span className="num faint">{tempC(d.min_c, unit)}</span>
                <span className="wp-range">
                  <i
                    style={{
                      left: `${left}%`,
                      width: `${Math.max(width, 4)}%`,
                    }}
                  />
                </span>
                <span className="num">{tempC(d.max_c, unit)}</span>
              </li>
            );
          })}
        </ul>
      </div>
    </div>
  );
}

/** Cities to offer before anything is typed, guessed from the clock's time
 *  zone alone: nothing is looked up until one is clicked. */
function nearCities(): string[] {
  const zone = Intl.DateTimeFormat().resolvedOptions().timeZone;
  // One zone, many big cities: naming only Kolkata would miss most of India.
  if (zone === "Asia/Kolkata" || zone === "Asia/Calcutta") return ["Delhi", "Mumbai", "Bengaluru", "Hyderabad", "Chennai", "Kolkata", "Pune"];
  const city = /^(?!Etc\/).+\/(.+)$/.exec(zone ?? "")?.[1];
  return city ? [city.replace(/_/g, " ")] : [];
}

export function CitySearch({
  onDone,
  onCancel,
}: {
  onDone: () => void;
  onCancel?: () => void;
}) {
  const [q, setQ] = useState("");
  const dq = useDebounced(q.trim(), 350);
  const current = dq === q.trim() && dq.length >= 2;
  const res = useAsync(
    () =>
      dq.length >= 2 ? api.weatherSearch(dq).then((places) => ({ query: dq, places })) : Promise.resolve({ query: dq, places: [] as Place[] }),
    [dq],
  );
  const [err, setErr] = useState<string | null>(null);
  return (
    <div className="city">
      <h2 className="bay-h">Which city?</h2>
      <div className="row">
        <Search width={16} className="faint" />
        <input
          className="field"
          autoFocus
          placeholder="Search a city, e.g. Bengaluru or London"
          value={q}
          onChange={(e) => setQ(e.target.value)}
          aria-label="City"
        />
        {onCancel && (
          <button className="btn ghost" onClick={onCancel}>
            Cancel
          </button>
        )}
      </div>
      {!q.trim() && (
        <div className="row city-near">
          {nearCities().map((c) => (
            <button key={c} className="btn sm" onClick={() => setQ(c)}>
              {c}
            </button>
          ))}
        </div>
      )}
      {q.trim().length >= 2 && (!current || res.loading) && <Spinner />}
      {(err || (current && res.error)) && <Notice>{err ?? res.error}</Notice>}
      {current && !res.loading && !res.error && res.data?.query === dq && res.data.places.length === 0 && (
        <p className="faint">No city called “{dq}”. Try just the city's name, like Bengaluru or London.</p>
      )}
      <ul className="list">
        {current && !res.loading && !res.error && res.data?.query === dq && res.data.places.map((p) => (
          <li key={`${p.lat},${p.lon}`}>
            <button
              className="city-opt"
              onClick={() =>
                api
                  .weatherSetPlace(p)
                  .then(onDone)
                  .catch((e) => setErr(errText(e)))
              }
            >
              {p.name}
            </button>
          </li>
        ))}
      </ul>
    </div>
  );
}
