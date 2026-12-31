import { FolderOpen, Plus, RotateCcw, Save, Search, Server, ShieldBan, Trash2 } from "../../ui/icons";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api } from "../../lib/api";
import { OS } from "../../lib/platform";
import { createSession } from "../../lib/store";
import { Notice, Spinner, Switch } from "../../ui/controls";
import { changeCount } from "./files/names";
import { errText, ft } from "./files/shared";
import type { ToolCtx, ToolDef } from "./types";

// Owner: thread "Build file tools". Native side: src-tauri/src/tools/hosts_file.rs.

type Line = { kind: "entry"; enabled: boolean; address: string; names: string[]; comment: string } | { kind: "raw"; text: string };
type HostsFile = { path: string; lines: Line[]; stamp: string };
type Entry = Extract<Line, { kind: "entry" }>;

const IPV4 = /^(25[0-5]|2[0-4]\d|1?\d?\d)(\.(25[0-5]|2[0-4]\d|1?\d?\d)){3}$/;
const looksIp = (s: string) => IPV4.test(s) || (s.includes(":") && /^[0-9a-fA-F:.]+$/.test(s));
const HOST = /^[A-Za-z0-9_-]+(\.[A-Za-z0-9_-]+)*$/;

/** A whole line of a hosts file ("127.0.0.1 my.test # note") put in one box. */
function wholeLine(text: string): Partial<Entry> | null {
  const [, address, names, , comment] = /^\s*(\S+)\s+([^\s#][^#]*)(#(.*))?$/.exec(text) ?? [];
  if (!address || !looksIp(address)) return null;
  return { address, names: names.trim().split(/\s+/), ...(comment?.trim() ? { comment: comment.trim() } : {}) };
}

/** What stops an entry from being saved, in words. */
function wrong(e: Entry): string | null {
  const address = e.address.trim();
  if (!looksIp(address)) return `${e.names.length ? `“${e.names.join(" ")}”` : "An entry"} needs an IP address in its first box, like 127.0.0.1${address ? `. “${address}” isn't one` : ""}.`;
  if (!e.names.length) return `Type a host name beside ${address}, like my-site.test.`;
  const name = e.names.find((n) => !HOST.test(n));
  return name ? `“${name}” isn't a host name. Use letters, numbers, dots and dashes, like my-site.test.` : null;
}

/** Rows drawn at a time. A block list can hold tens of thousands. */
const PAGE = 200;

// Unsaved edits stay when the board closes, with the file they started from.
const useFile = createSession<HostsFile | null>(null);
const useDraft = createSession<Line[]>([]);

function HostsEditor({ flash }: ToolCtx) {
  const [file, setFile] = useFile();
  const [draft, setLines] = useDraft();
  // Keep unfinished separators in the input, but never validate or save empty aliases.
  const lines = useMemo(() => draft.map((line) =>
    line.kind === "entry" ? { ...line, names: line.names.filter(Boolean) } : line
  ), [draft]);
  const [q, setQ] = useState("");
  const [most, setMost] = useState(PAGE);
  // Entries added since the file was read: the last ones, always drawn.
  const [tail, setTail] = useState(0);
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [block, setBlock] = useState("");

  const load = useCallback(async () => {
    setErr(null);
    try {
      const f = await ft<HostsFile>("hosts-file", "read");
      setFile(f);
      setLines(f.lines);
      setTail(0);
    } catch (e) {
      setErr(errText(e));
    }
  }, [setFile, setLines]);

  const changes = useMemo(() => {
    const text = (ls: Line[]) => ls.map((l) => JSON.stringify(l));
    return file ? changeCount(text(file.lines), text(lines)) : 0;
  }, [file, lines]);
  const dirty = changes > 0;
  // Read the file fresh, unless there are edits to keep.
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useEffect(() => void (dirty || load()), []);
  const entries = lines.map((l, i) => [l, i] as const).filter((x): x is readonly [Entry, number] => x[0].kind === "entry");
  const text = q.trim().toLowerCase();
  const shown = entries.filter(([e]) => !text || e.address.includes(text) || e.names.some((n) => n.toLowerCase().includes(text)) || e.comment.toLowerCase().includes(text));
  const top = shown.slice(0, most);
  const end = shown.slice(most).filter(([, i]) => i >= lines.length - tail);
  const hidden = shown.length - top.length - end.length;
  let bad: string | null = null;
  for (const [e] of entries) if ((bad = wrong(e))) break;

  const edit = (i: number, patch: Partial<Entry>) => setLines((ls) => ls.map((l, j) => (j === i && l.kind === "entry" ? { ...l, ...patch } : l)));
  // A new entry goes to the end: show it, and put the cursor in its names.
  const rows = useRef<HTMLUListElement>(null);
  const [added, setAdded] = useState(0);
  const filter = (text: string) => {
    setQ(text);
    setMost(PAGE);
  };
  const add = (e: Partial<Entry> = {}) => {
    if (q) filter("");
    setTail((n) => n + 1);
    setLines((ls) => [...ls, { kind: "entry", enabled: true, address: "127.0.0.1", names: [], comment: "", ...e }]);
    setAdded((n) => n + 1);
  };
  useEffect(() => {
    const row = added ? rows.current?.lastElementChild : null;
    row?.scrollIntoView({ block: "nearest" });
    row?.querySelector<HTMLInputElement>('input[aria-label="Host names"]')?.focus();
  }, [added]);

  const remove = (i: number) => {
    if (i >= lines.length - tail) setTail((n) => n - 1);
    setLines((ls) => ls.filter((_, j) => j !== i));
  };

  const save = async () => {
    if (!file) return;
    setBusy(true);
    setErr(null);
    try {
      const stamp = await ft<string>("hosts-file", "save", { lines, stamp: file.stamp });
      setFile({ ...file, lines, stamp });
      flash("Hosts file saved", "Browsers may need a restart to notice.");
    } catch (e) {
      setErr(errText(e));
    } finally {
      setBusy(false);
    }
  };

  if (!file && !err) return <Spinner />;
  const row = ([e, i]: readonly [Entry, number]) => (
    <li key={i} className={`hosts-row ${e.enabled ? "" : "off"}`}>
      <Switch on={e.enabled} onChange={(v) => edit(i, { enabled: v })} label={e.enabled ? "On" : "Off"} />
      <input
        className={`field hosts-ip ${looksIp(e.address.trim()) ? "" : "bad"}`}
        value={e.address}
        onChange={(ev) => edit(i, wholeLine(ev.target.value) ?? { address: ev.target.value.trim() })}
        onKeyDown={(ev) => {
          // As in the file itself, a space ends the address.
          if (ev.key !== " " || !looksIp(e.address.trim())) return;
          ev.preventDefault();
          ev.currentTarget.parentElement?.querySelector<HTMLInputElement>('input[aria-label="Host names"]')?.focus();
        }}
        aria-label="Address"
        spellCheck={false}
      />
      <input
        className="field grow"
        value={draft[i].kind === "entry" ? draft[i].names.join(" ") : ""}
        placeholder="host names, space between"
        onChange={(ev) => edit(i, wholeLine(ev.target.value) ?? { names: ev.target.value.split(/\s/) })}
        aria-label="Host names"
        spellCheck={false}
      />
      <input className="field hosts-note" value={e.comment} placeholder="note" onChange={(ev) => edit(i, { comment: ev.target.value })} aria-label="Note" />
      <button className="icon-btn" aria-label="Delete entry" title="Delete" onClick={() => remove(i)}>
        <Trash2 />
      </button>
    </li>
  );
  return (
    <div className="ft hosts">
      <div className="row">
        <div className="search grow">
          <Search width={15} />
          <input className="field" placeholder="Filter by address, name or comment" value={q} onChange={(e) => filter(e.target.value)} aria-label="Filter" />
        </div>
        <button className="btn sm" onClick={() => add()}>
          <Plus /> Add
        </button>
      </div>
      <form
        className="row"
        onSubmit={(e) => {
          e.preventDefault();
          const site = block.trim().replace(/^https?:\/\//, "").replace(/\/.*$/, "").toLowerCase();
          if (!HOST.test(site)) return setErr("Type a site like example.com");
          const names = site.startsWith("www.") ? [site, site.slice(4)] : [site, `www.${site}`];
          add({ address: "0.0.0.0", names, comment: "blocked with Aru" });
          setBlock("");
        }}
      >
        <ShieldBan width={15} className="faint" />
        <input className="field grow" placeholder="Block a site on this computer: example.com" value={block} onChange={(e) => setBlock(e.target.value)} aria-label="Site to block" />
        <button className="btn sm" type="submit" disabled={!block.trim()}>
          Block
        </button>
      </form>
      {err && <Notice>{err}</Notice>}
      {bad && <Notice>{bad}</Notice>}
      <ul className="list ft-scroll hosts-list" ref={rows}>
        {top.map(row)}
        {hidden > 0 && (
          <li>
            <button className="btn sm fp-more" onClick={() => setMost((n) => n + PAGE)}>
              Show {Math.min(PAGE, hidden)} more of {hidden}
            </button>
          </li>
        )}
        {end.map(row)}
        {shown.length === 0 && (
          <li className="faint">
            <Server width={14} /> {entries.length ? "No entry matches." : "No entries yet. Comments in the file are kept as they are."}
          </li>
        )}
      </ul>
      <div className="row">
        <span className="faint grow truncate" title={file?.path}>
          {dirty ? <b className="hosts-dirty">{changes} unsaved {changes === 1 ? "change" : "changes"}</b> : `${entries.length} ${entries.length === 1 ? "entry" : "entries"}`} · {OS === "windows" ? "saving asks Windows for permission" : "saving asks for your password"} · a backup is kept
        </span>
        <button className="icon-btn" title="Backups" aria-label="Open backups folder" onClick={() => ft<string>("hosts-file", "backups").then((d) => api.fileOpen(d)).catch((e) => setErr(errText(e)))}>
          <FolderOpen />
        </button>
        <button className="btn sm ghost" onClick={() => void load()} disabled={busy}>
          <RotateCcw /> {dirty ? "Discard" : "Reload"}
        </button>
        <button className="btn sm primary" onClick={() => void save()} disabled={!dirty || busy || !!bad}>
          {busy ? <Spinner size={14} /> : <Save />} Save
        </button>
      </div>
    </div>
  );
}

export const tool: ToolDef = {
  id: "hosts-file",
  name: "Hosts file",
  blurb: "Edit the hosts file safely.",
  icon: Server,
  group: "Developer",
  platforms: ["windows", "mac", "linux"],
  status: "ready",
  words: ["edit local hosts", "hosts editor", "dns", "block site", "etc hosts", "local domain"],
  Comp: HostsEditor,
};
