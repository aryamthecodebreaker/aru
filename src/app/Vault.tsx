import { NoteRead } from "../ui/NoteRead";
import { Retry } from "../ui/Retry";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import { findNote, isPathLink, linkedNote, toggleTask } from "../lib/note";
import { ChevronRight, Eye, FileText, Folder, FolderMinus, FolderOpen, FolderPlus, PenLine, Plus, Search } from "../ui/icons";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { api, errText, type VaultNode } from "../lib/api";
import { textMeta } from "../lib/format";
import { useAsync, useCached, useDebounced, useSettings } from "../lib/hooks";
import { IS_MAC } from "../lib/platform";
import { Notice, Spinner } from "../ui/controls";

export function VaultView() {
  const vaults = useCached("vaults", () => api.vaultList());
  const { s, set } = useSettings();
  const list = vaults.data ?? [];
  // The vault you last had open, else the first one.
  const root = list.find((v) => v.path === s["vault.current"])?.path ?? list[0]?.path ?? null;

  const add = async () => {
    const dir = await openDialog({ directory: true, title: "Add an Obsidian vault folder" });
    if (typeof dir !== "string") return;
    await api.vaultAdd(dir);
    await vaults.reload();
    await set("vault.current", dir);
  };
  const [err, setErr] = useState<string | null>(null);
  const tryTo = (what: () => Promise<void>) => {
    setErr(null);
    void what().catch((e) => setErr(errText(e)));
  };

  if (vaults.loading && !vaults.data) return <div className="empty"><Spinner /></div>;
  if (!root && vaults.error) return <div className="empty"><Retry label="vault folders" sources={[vaults]} /></div>;
  if (!root)
    return (
      <div className="empty">
        <h3>Open your Obsidian vaults</h3>
        <p>Add as many vault folders as you like. Aru edits the Markdown files in place, so Obsidian sees every change and nothing is copied.</p>
        <button className="btn primary" onClick={() => tryTo(add)}>
          <FolderPlus /> Add vault folder
        </button>
        {err && <Notice>{err}</Notice>}
      </div>
    );

  return (
    <div className="vault">
      <VaultPane
        key={root}
        root={root}
        onRemove={() =>
          tryTo(async () => {
            await api.vaultRemove(root);
            await vaults.reload();
          })
        }
      >
        <nav className="vault-list" aria-label="Vaults">
          {list.map((v) => (
            <button key={v.path} className={`vault-row ${v.path === root ? "on" : ""}`} title={v.path} aria-current={v.path === root} onClick={() => void set("vault.current", v.path)}>
              <FolderOpen aria-hidden />
              <span className="truncate grow">{v.name}</span>
              {!v.exists && <span className="faint">missing</span>}
            </button>
          ))}
          <button className="vault-row add" onClick={() => tryTo(add)}>
            <FolderPlus aria-hidden /> Add vault
          </button>
          {err && <Notice>{err}</Notice>}
        </nav>
      </VaultPane>
    </div>
  );
}

const SWITCH_HINT = `Switch between reading and editing (${IS_MAC ? "⌘E" : "Ctrl+E"})`;

const lastNoteKey = (root: string) => `aru.vaultNote:${root}`;

const hasNote = (nodes: VaultNode[], rel: string): boolean => nodes.some((n) => (n.dir ? hasNote(n.children, rel) : n.rel === rel));

/** Tree, search and editor for one vault. Keyed by the vault, so switching starts fresh. */
function VaultPane({ root, onRemove, children }: { root: string; onRemove: () => void; children: ReactNode }) {
  const tree = useCached(`vault:${root}`, () => api.vaultTree(root));
  const [picked, setPicked] = useState<string | null>(null);
  // A note just made here opens ready to type in; any other opens to read.
  const [made, setMade] = useState<string | null>(null);
  const pick = (rel: string) => {
    setPicked(rel);
    localStorage.setItem(lastNoteKey(root), rel);
  };
  // Back to the note that was open last time, if it's still there.
  const resumed = useRef(false);
  useEffect(() => {
    if (!tree.data || resumed.current) return;
    resumed.current = true;
    const last = localStorage.getItem(lastNoteKey(root));
    if (last && hasNote(tree.data, last)) setPicked((now) => now ?? last);
  }, [tree.data, root]);
  const [q, setQ] = useState("");
  const dq = useDebounced(q.trim(), 300);
  const hits = useAsync(() => (dq ? api.vaultSearch(root, dq) : Promise.resolve([])), [dq, root]);
  const [creating, setCreating] = useState(false);
  const [sure, setSure] = useState(false);
  // A note that couldn't be saved as you left it.
  const [lost, setLost] = useState<{ rel: string; e: string } | null>(null);

  return (
    <>
      <aside className="vault-side">
      {children}
      {lost && lost.rel !== picked && (
        <Notice>
          {lost.rel.replace(/\.md$/i, "")} isn't saved yet: {lost.e}{" "}
          <button className="link-btn" onClick={() => (pick(lost.rel), setLost(null))}>
            Open it to try again
          </button>
        </Notice>
      )}
      <div className="search">
        <Search width={15} />
        <input className="field" placeholder="Search this vault" value={q} onChange={(e) => setQ(e.target.value)} aria-label="Search notes" />
      </div>
      <div className="row vault-tools">
        <button className="btn ghost sm" onClick={() => setCreating(true)} disabled={!!tree.error}>
          <Plus /> New note
        </button>
        <span className="grow" />
        {sure ? (
          <>
            <button className="btn danger sm" onClick={onRemove} title="Aru forgets this vault. Its files stay where they are.">
              Remove from Aru
            </button>
            <button className="btn ghost sm" onClick={() => setSure(false)}>
              Keep
            </button>
          </>
        ) : (
          <button className="icon-btn" aria-label="Remove this vault from Aru" title="Remove this vault from Aru (files stay)" onClick={() => setSure(true)}>
            <FolderMinus />
          </button>
        )}
      </div>
      {creating && (
        <NewNote
          root={root}
          onDone={async (rel) => {
            setCreating(false);
            if (!rel) return;
            await tree.reload();
            setMade(rel);
            pick(rel);
          }}
        />
      )}
      <div className="vault-tree">
        {tree.error ? (
          <Retry label="vault contents" sources={[tree]} />
        ) : dq ? (
          <ul className="list">
            {hits.error && <li><Retry label="search results" sources={[hits]} /></li>}
            {(hits.loading || q.trim() !== dq) && <li><Spinner /></li>}
            {!hits.loading && !hits.error && q.trim() === dq && hits.data?.length === 0 && <li className="muted pad">No notes mention “{dq}”.</li>}
            {!hits.loading && !hits.error && q.trim() === dq && hits.data?.map((h, i) => (
              <li key={h.rel + i}>
                <button className={`hit ${picked === h.rel ? "on" : ""}`} onClick={() => pick(h.rel)}>
                  <span className="truncate">{h.rel.replace(/\.md$/i, "")}</span>
                  <span className="faint hit-line"><Marked text={h.line} find={dq} /></span>
                </button>
              </li>
            ))}
          </ul>
        ) : tree.data ? (
          <Tree nodes={tree.data} picked={picked} onPick={pick} depth={0} />
        ) : (
          <Spinner />
        )}
      </div>
      </aside>
      {picked ? (
        <Editor key={picked} root={root} rel={picked} start={picked === made ? "edit" : "read"} files={tree.data ?? []} onPick={pick} onUnsaved={(rel, e) => setLost({ rel, e })} />
      ) : (
        <div className="empty faint">
          <FileText width={28} height={28} />
          <p>Pick a note on the left.</p>
        </div>
      )}
    </>
  );
}

/** `text` with each `find` marked, whatever its case. */
function Marked({ text, find }: { text: string; find: string }) {
  const safe = find.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  if (!safe) return <>{text}</>;
  // Splitting on a group keeps the matches: they are the odd parts.
  return (
    <>
      {text.split(new RegExp(`(${safe})`, "gi")).map((part, i) => (i % 2 ? <mark key={i}>{part}</mark> : part))}
    </>
  );
}

function Tree({ nodes, picked, onPick, depth }: { nodes: VaultNode[]; picked: string | null; onPick: (r: string) => void; depth: number }) {
  const [open, setOpen] = useState<Record<string, boolean>>({});
  // A folder holding the open note starts open, until it's closed by hand.
  const isOpen = (rel: string) => open[rel] ?? !!picked?.startsWith(`${rel}/`);
  return (
    <ul className="list tree" role={depth === 0 ? "tree" : "group"}>
      {nodes.map((n) =>
        n.dir ? (
          <li key={n.rel} role="treeitem" aria-expanded={isOpen(n.rel)}>
            <button className="tree-row" style={{ paddingLeft: 6 + depth * 14 }} onClick={() => setOpen((o) => ({ ...o, [n.rel]: !isOpen(n.rel) }))}>
              <ChevronRight className={`chev ${isOpen(n.rel) ? "open" : ""}`} aria-hidden />
              <Folder aria-hidden className="faint" />
              <span className="truncate">{n.name}</span>
            </button>
            {isOpen(n.rel) && <Tree nodes={n.children} picked={picked} onPick={onPick} depth={depth + 1} />}
          </li>
        ) : (
          <li key={n.rel} role="treeitem">
            <button className={`tree-row ${picked === n.rel ? "on" : ""}`} style={{ paddingLeft: 26 + depth * 14 }} aria-current={picked === n.rel} onClick={() => onPick(n.rel)}>
              <span className="truncate">{n.name}</span>
            </button>
          </li>
        ),
      )}
    </ul>
  );
}

function NewNote({ root, onDone }: { root: string; onDone: (rel: string | null) => void }) {
  const [name, setName] = useState("");
  const [err, setErr] = useState<string | null>(null);
  const busy = useRef(false);
  return (
    <form
      className="new-note"
      onSubmit={async (e) => {
        e.preventDefault();
        const clean = name.trim().replace(/\.md$/i, "");
        if (!clean || busy.current) return;
        busy.current = true;
        const rel = `${clean}.md`;
        try {
          await api.vaultCreate(root, rel, `# ${clean.split("/").pop()}\n\n`);
          onDone(rel);
        } catch (x) {
          setErr(errText(x));
        } finally {
          busy.current = false;
        }
      }}
    >
      <input className="field" autoFocus placeholder="Folder/Note name" value={name} onChange={(e) => setName(e.target.value)} onKeyDown={(e) => e.key === "Escape" && onDone(null)} aria-label="New note name" />
      {err && <Notice>{err}</Notice>}
    </form>
  );
}

const allNotes = (nodes: VaultNode[]): string[] => nodes.flatMap((n) => (n.dir ? allNotes(n.children) : [n.rel]));

/** Text that couldn't be saved when its note was closed, kept until it is:
 *  opening the note again brings it back and tries once more. `was` is what
 *  the file held when that text was typed. */
const unsaved = new Map<string, { text: string; was: string | null }>();

/** What vault.rs answers when another app wrote to the note meanwhile. */
const CHANGED = "CHANGED_ELSEWHERE";

function Editor({
  root,
  rel,
  start,
  files,
  onPick,
  onUnsaved,
}: {
  root: string;
  rel: string;
  start: "edit" | "read";
  files: VaultNode[];
  onPick: (rel: string) => void;
  onUnsaved: (rel: string, error: string) => void;
}) {
  const key = `${root}|${rel}`;
  const file = useAsync(() => api.vaultRead(root, rel), []);
  const [body, setBody] = useState<string | null>(() => unsaved.get(key)?.text ?? null);
  const [mode, setMode] = useState(start);
  const [state, setState] = useState<"saved" | "saving" | "error">("saved");
  const [err, setErr] = useState<string | null>(null);
  const text = body ?? file.data ?? "";
  const settled = useDebounced(body, 700);
  // The file as Aru last read or saved it.
  const last = useRef<string | null>(unsaved.get(key)?.was ?? null);
  const [clash, setClash] = useState(false);
  // Latest text, so unmount (switching notes or vaults, leaving the tab) can
  // write whatever the debounce hasn't saved yet.
  const latest = useRef<string | null>(null);
  latest.current = body;
  // Writes run one at a time, in order, so an older save can't land last.
  const queue = useRef<Promise<void>>(Promise.resolve());
  const alive = useRef(true);

  const save = (b: string) => {
    queue.current = queue.current.then(async () => {
      if (b === last.current) return;
      if (alive.current) setState("saving");
      try {
        await api.vaultWrite(root, rel, b, last.current);
        last.current = b;
        unsaved.delete(key);
        if (alive.current) {
          setErr(null);
          setClash(false);
          setState("saved");
        }
      } catch (e) {
        const changed = errText(e) === CHANGED;
        if (alive.current) {
          setErr(changed ? null : errText(e));
          setClash(changed);
          setState("error");
        } else {
          unsaved.set(key, { text: b, was: last.current });
          onUnsaved(rel, changed ? "another app changed it too." : errText(e));
        }
      }
    });
    return queue.current;
  };
  useEffect(() => {
    if (file.data != null && last.current == null) last.current = file.data;
  }, [file.data]);
  useEffect(() => {
    if (settled != null) void save(settled);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [settled]);
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
      if (latest.current != null) void save(latest.current);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Back from Obsidian: show what it did, unless there's typing here to save.
  useEffect(() => {
    const look = async () => {
      const mine = latest.current;
      if (last.current == null || (mine != null && mine !== last.current)) return;
      const now = await api.vaultRead(root, rel).catch(() => null);
      if (now == null || now === last.current || !alive.current || latest.current !== mine) return;
      last.current = now;
      setBody(now);
    };
    const onFocus = () => void look();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [root, rel]);

  const settle = async (keep: "mine" | "theirs") => {
    try {
      const now = await api.vaultRead(root, rel);
      last.current = now;
      setClash(false);
      setState("saved");
      if (keep === "mine") return void save(latest.current ?? now);
      unsaved.delete(key);
      setBody(now);
    } catch (e) {
      setErr(errText(e));
    }
  };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key.toLowerCase() !== "e" || !(e.ctrlKey || e.metaKey) || e.altKey || e.shiftKey) return;
      e.preventDefault();
      setMode((m) => (m === "edit" ? "read" : "edit"));
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const words = useMemo(() => textMeta(text).words, [text]);
  // Kept here, so editing the note and going back doesn't hide them again.
  const images = useState(false);

  return (
    <section className="editor" aria-label={rel}>
      <header className="editor-head">
        <span className="crumbs truncate">
          {rel
            .replace(/\.md$/i, "")
            .split("/")
            .map((p, i, a) => (
              <span key={i} className={i === a.length - 1 ? "" : "faint"}>
                {p}
                {i < a.length - 1 ? " / " : ""}
              </span>
            ))}
        </span>
        <span className="faint num">
          {words} {words === 1 ? "word" : "words"} · {state === "saving" ? "saving" : state === "error" ? <span className="err">not saved</span> : "saved"}
        </span>
        <div className="seg" role="group" aria-label="Mode">
          <button aria-pressed={mode === "read"} title={SWITCH_HINT} onClick={() => setMode("read")}>
            <Eye width={14} /> Read
          </button>
          <button aria-pressed={mode === "edit"} title={SWITCH_HINT} onClick={() => setMode("edit")}>
            <PenLine width={14} /> Edit
          </button>
        </div>
      </header>
      {err && <Notice>{err}</Notice>}
      {clash && (
        <Notice>
          <span>
            Another app changed this note while you were typing here, so it isn't saved yet.{" "}
            <button className="link-btn" onClick={() => void settle("mine")}>Keep what's here</button> or{" "}
            <button className="link-btn" onClick={() => void settle("theirs")}>use the other version</button>
          </span>
        </Notice>
      )}
      {file.loading && file.data == null ? (
        <div className="empty">
          <Spinner />
        </div>
      ) : file.error && file.data == null ? (
        // Never show an empty editor for a note that failed to load: typing
        // into it would save over the real file.
        <Notice>{file.error}</Notice>
      ) : mode === "edit" ? (
        <textarea
          className="md-edit"
          value={text}
          autoFocus
          spellCheck
          onChange={(e) => setBody(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "s" && (e.ctrlKey || e.metaKey)) {
              e.preventDefault();
              void save(text);
            }
          }}
          aria-label="Note text"
        />
      ) : (
        <NoteRead className="md-read" text={text} tasks images={images} onDoubleClick={(e) => !(e.target as HTMLElement).closest("a, input") && setMode("edit")}
          onClick={(e) => {
            const el = e.target as HTMLElement;
            if (el instanceof HTMLInputElement && el.type === "checkbox") {
              e.preventDefault();
              const boxes = [...e.currentTarget.querySelectorAll('input[type="checkbox"]')];
              // Only when every box on the page has its line in the note, so
              // a tick can't land on the wrong one.
              if (toggleTask(text, boxes.length - 1) !== text && toggleTask(text, boxes.length) === text) setBody(toggleTask(text, boxes.indexOf(el)));
              return;
            }
            const a = el.closest("a");
            if (!a) return;
            e.preventDefault();
            const href = a.getAttribute("href") ?? "";
            const name = linkedNote(href);
            if (name) {
              const to = findNote(allNotes(files), name, isPathLink(href) ? rel : undefined);
              if (to) onPick(to);
              else setErr(`There's no note called "${name}" in this vault yet.`);
              return;
            }
            if (/^(https?:|mailto:)/i.test(href)) void openUrl(href);
          }}
        />
      )}
    </section>
  );
}
