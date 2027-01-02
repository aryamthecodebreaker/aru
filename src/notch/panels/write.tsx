import { Pencil, Pin, PinOff, Plus, Trash2 } from "../../ui/icons";
import { useEffect, useRef, useState } from "react";
import { flushSync } from "react-dom";
import { api, errText, type Note } from "../../lib/api";
import { plural, relative, textMeta } from "../../lib/format";
import { saveSetting, useAsync, useJsonSetting, useNow, useSettings } from "../../lib/hooks";
import { createSession } from "../../lib/store";
import { createTextSave } from "../../lib/textSave";
import { Notice, Range, Seg, Switch } from "../../ui/controls";
import { Led, type LedEffect } from "../../ui/Led";
import { IS_MAC } from "../../lib/platform";
import { CopyMark, UndoBar, useCopyFeedback, createUndo } from "../feedback";

const SAVE_KEYS = IS_MAC ? "⌘↩" : "Ctrl+Enter";

const message = createTextSave(400, (text) => saveSetting("message.text", text));
const scratchpad = createTextSave(500, (text) => saveSetting("scratchpad", text));
const useScratchUndo = createUndo<string>();
const useNoteUndo = createUndo<Note>();

function SaveFailed({ retry }: { retry: () => void }) {
  return (
    <span role="alert" className="grow">
      Couldn’t save. <button className="btn sm" onClick={retry}>Retry</button>
    </span>
  );
}

// ------------------------------------------------------------------ message

const EFFECTS: { value: LedEffect; label: string }[] = [
  { value: "scroll", label: "Scroll" },
  { value: "static", label: "Still" },
  { value: "bounce", label: "Bounce" },
  { value: "wave", label: "Wave" },
  { value: "pulse", label: "Pulse" },
  { value: "sparkle", label: "Sparkle" },
  { value: "rainbow", label: "Rainbow" },
];
const COLORS = [
  { value: "", name: "Amber" },
  { value: "#ff5b4a", name: "Red" },
  { value: "#7dff9a", name: "Green" },
  { value: "#6ad7ff", name: "Ice" },
  { value: "#ffffff", name: "White" },
];

/** A message that replaces the ticker on the pill, like a destination board. */
export function MessagePanel() {
  const { s, set } = useSettings();
  const draft = message.draft.use();
  useEffect(() => message.leave, []);
  const text = draft?.text ?? s["message.text"] ?? "";
  const on = s["message.on"] === "1";
  const effect = (s["message.effect"] as LedEffect) || "scroll";
  const color = s["message.color"] ?? "";
  const speed = Number(s["message.speed"]) || 22;

  return (
    <div className="msgp">
      <div className="msgp-preview" aria-label="Preview">
        <Led text={text || "YOUR MESSAGE"} dot={4} effect={effect} color={color || undefined} speed={speed} align="center" />
      </div>
      <div className="msgp-form">
        <input className="field" maxLength={80} placeholder="Back at 3 · Deep work · Do not disturb. Enter shows it." value={text} onChange={(e) => message.edit(e.target.value)} aria-label="Message" onKeyDown={(e) => { if (e.key === "Enter" && !e.nativeEvent.isComposing && text.trim()) void set("message.on", "1"); }} />
        {draft?.status === "failed" && <SaveFailed retry={message.flush} />}
        <label className="row">
          <Switch on={on} onChange={(v) => void set("message.on", v ? "1" : "0")} label="Show the message on the notch" />
          <span className="muted">Show on the notch instead of the ticker</span>
        </label>
        <h2 className="bay-h">Effect</h2>
        <Seg label="Effect" value={effect} onChange={(v) => void set("message.effect", v)} options={EFFECTS} />
        <div className="row msgp-row">
          <div>
            <h2 className="bay-h">Colour</h2>
            <div className="msgp-colors" role="group" aria-label="Colour">
              {COLORS.map((c) => (
                <button
                  key={c.name}
                  aria-label={c.name}
                  aria-pressed={c.value === color}
                  title={c.name}
                  style={{ background: c.value || "var(--amber)" }}
                  onClick={() => void set("message.color", c.value)}
                />
              ))}
            </div>
          </div>
          <div className="grow">
            <h2 className="bay-h">Speed</h2>
            <Range label="Scroll speed" min={8} max={60} value={speed} onChange={(v) => void set("message.speed", String(v))} />
          </div>
        </div>
      </div>
    </div>
  );
}

// --------------------------------------------------------------- scratchpad

export function ScratchpadPanel() {
  const { s } = useSettings();
  const draft = scratchpad.draft.use();
  useEffect(() => scratchpad.leave, []);
  const text = draft?.text ?? s.scratchpad ?? "";
  const m = textMeta(text);
  const { copied, copy, error } = useCopyFeedback();
  const { undo, offerUndo, clearUndo } = useScratchUndo((previous) => scratchpad.edit(previous));
  return (
    <div className="scratch">
      <textarea className="field" value={text} onChange={(e) => (clearUndo(), scratchpad.edit(e.target.value))} placeholder="Anything. It saves as you type." aria-label="Scratchpad" />
      <div className="row">
        {draft?.status === "oversize" ? (
          <span className="grow" role="alert">Unsaved. Shorten to 20,000 bytes or less.</span>
        ) : draft?.status === "failed" ? (
          <SaveFailed retry={scratchpad.flush} />
        ) : (
          <span className="faint grow num">
            {plural(m.words, "word")} · {plural(m.chars, "char")} · {plural(text ? text.split("\n").length : 0, "line")}{draft ? " · saving" : ""}
          </span>
        )}
        {error && <span className="err">{error}</span>}
        <button className="btn sm" disabled={!text} onClick={() => void copy(text)}>
          <CopyMark done={copied != null} /> {copied != null ? "Copied" : "Copy"}
        </button>
        <button
          className="btn ghost sm"
          disabled={!text}
          onClick={() => {
            scratchpad.edit("");
            offerUndo("Scratchpad cleared.", text);
          }}
        >
          Clear
        </button>
      </div>
      <UndoBar undo={undo} />
    </div>
  );
}

/** The drafts with one taken out. */
const without = <T,>(drafts: Record<string, T>, key: string) => Object.fromEntries(Object.entries(drafts).filter(([k]) => k !== key));

// -------------------------------------------------------------------- notes

// Typed but not saved yet: the board closes when the mouse leaves it.
// One for each note being changed, and one ("new") for the next: opening a note
// must not take the words of another.
const useNoteDrafts = createSession<Record<string, string>>({});
const useNoteEditing = createSession<Note | null>(null);

export function NotesPanel() {
  const notes = useAsync(() => api.notes(), []);
  const [drafts, setDrafts] = useNoteDrafts();
  const [editing, setEditing] = useNoteEditing();
  const at = String(editing?.id ?? "new");
  const draft = drafts[at] ?? editing?.body ?? "";
  /** Done with a note: back to the new one, as it was left. */
  const finish = (key: string) => {
    setDrafts((d) => without(d, key));
    setEditing((e) => (String(e?.id) === key ? null : e));
    setErr(null);
  };
  const [err, setErr] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const now = useNow(60_000);
  const run = (p: Promise<unknown>) => p.then(notes.reload).catch((e) => setErr(errText(e)));
  const { copied, copy, error: copyError } = useCopyFeedback();
  const { undo, offerUndo } = useNoteUndo((n) => void run(api.noteSave(null, n.body, n.pinned)));
  const pin = async (n: Note) => {
    setSaving(true);
    try {
      await api.noteSave(n.id, n.body, !n.pinned);
      if (editing?.id === n.id) setEditing({ ...n, pinned: !n.pinned });
      await notes.reload();
    } catch (e) {
      setErr(errText(e));
    } finally {
      setSaving(false);
    }
  };
  const box = useRef<HTMLTextAreaElement>(null);
  const edit = (n: Note) => {
    flushSync(() => (setEditing(n), setErr(null)));
    // Ready to type, after the last word.
    void api.notchTyping().catch(() => undefined);
    box.current?.focus();
    const end = box.current?.value.length ?? 0;
    box.current?.setSelectionRange(end, end);
  };
  const remove = async (n: Note) => {
    try {
      await api.noteDelete(n.id);
      finish(String(n.id));
      offerUndo("Note deleted.", n);
      void notes.reload();
    } catch (e) {
      setErr(errText(e));
    }
  };
  const list = [...(notes.data ?? [])].sort((a, b) => Number(b.pinned) - Number(a.pinned) || b.updated - a.updated);

  return (
    <div className="notesp">
      <form
        className="notesp-new"
        onSubmit={async (e) => {
          e.preventDefault();
          const body = draft.trim();
          if (!body || saving) return;
          setSaving(true);
          setErr(null);
          try {
            await api.noteSave(editing?.id ?? null, body, editing?.pinned ?? false);
            finish(at);
            void notes.reload();
          } catch (e) {
            setErr(errText(e));
          } finally {
            setSaving(false);
          }
        }}
      >
        <textarea
          ref={box}
          className="field"
          rows={7}
          readOnly={saving}
          value={draft}
          onChange={(e) => setDrafts((d) => ({ ...d, [at]: e.target.value }))}
          onKeyDown={(e) => {
            if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) e.currentTarget.form?.requestSubmit();
            if (!saving && e.key === "Escape" && editing) finish(at);
          }}
          placeholder={editing ? "Edit note" : `New note. ${SAVE_KEYS} saves.`}
          aria-label={editing ? "Edit note" : "New note"}
        />
        <div className="row">
          <span className="grow" />
          {editing && (
            <button type="button" className="btn ghost sm" disabled={saving} onClick={() => finish(at)}>
              Cancel
            </button>
          )}
          <button className="btn primary sm" disabled={saving || !draft.trim()}>
            {saving ? "Saving…" : editing ? "Save" : (<><Plus /> Add note</>)}
          </button>
        </div>
        {(err || copyError) && <Notice>{err ?? copyError}</Notice>}
        <UndoBar undo={undo} />
      </form>
      <ul className="notesp-list">
        {notes.data && list.length === 0 && <li className="muted">No notes yet.</li>}
        {list.map((n) => (
          <li key={n.id} className={`note ${n.pinned ? "pinned" : ""} ${editing?.id === n.id ? "editing" : ""}`}>
            <button className="note-body" disabled={saving} onClick={() => edit(n)} title="Edit">
              <span className="note-text">{n.body}</span>
              <span className="faint">
                {relative(n.updated * 1000, now)}
                {(drafts[n.id] ?? n.body) !== n.body && " · changes not saved"}
              </span>
            </button>
            <div className="note-actions">
              <button className="icon-btn" disabled={saving} aria-label={n.pinned ? "Unpin note" : "Pin note"} onClick={() => void pin(n)}>
                {n.pinned ? <PinOff /> : <Pin />}
              </button>
              <button className="icon-btn" aria-label="Copy note" onClick={() => void copy(n.body)}>
                <CopyMark done={copied === n.body} />
              </button>
              <button className="icon-btn" disabled={saving} aria-label="Delete note" onClick={() => void remove(n)}>
                <Trash2 />
              </button>
            </div>
          </li>
        ))}
      </ul>
    </div>
  );
}

// ----------------------------------------------------------------- snippets

type Snippet = { trigger: string; text: string };
const useSnippetUndo = createUndo<Snippet>();

// As with notes: one for each being changed, and "" for the next.
const useSnippetDrafts = createSession<Record<string, Snippet>>({});
const useSnippetEditing = createSession<string | null>(null);

/** Shortcut → phrase pairs. Rust's keyboard hook does the swapping (snippets.rs). */
export function SnippetsPanel() {
  const { s, set } = useSettings();
  const [list] = useJsonSetting<Snippet[]>("snippets.items", []);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [drafts, setDrafts] = useSnippetDrafts();
  const [editing, setEditing] = useSnippetEditing();
  const at = editing ?? "";
  const { trigger, text } = drafts[at] ?? list.find((x) => x.trigger === editing) ?? { trigger: "", text: "" };
  const change = (part: Partial<Snippet>) => setDrafts((d) => ({ ...d, [at]: { trigger, text, ...part } }));
  const { copied, copy, error: copyError } = useCopyFeedback();
  const on = s["snippets.on"] !== "0";
  const t = trigger.trim();
  const problem = !t
    ? null
    : /\s/.test(t)
      ? "Shortcuts can't contain spaces."
      : [...t].length < 2
        ? "Use at least 2 characters."
        : list.some((x) => x.trigger === t && x.trigger !== editing)
          ? "That shortcut is already used."
          : null;
  /** Done with one: back to the new one, as it was left. */
  const finish = (key: string) => {
    setDrafts((d) => without(d, key));
    setEditing((e) => (e === key ? null : e));
    setError(null);
  };
  const save = async (items: Snippet[], done?: string) => {
    if (saving) return false;
    setSaving(true);
    setError(null);
    try {
      await saveSetting("snippets.items", JSON.stringify(items));
      if (done !== undefined) finish(done);
      return true;
    } catch {
      setError("Couldn’t save snippets. Check their total size and try again.");
      return false;
    } finally {
      setSaving(false);
    }
  };

  // A Mac has to allow it, in System Settings: look again until it does.
  const [allowed, setAllowed] = useState(true);
  const waiting = IS_MAC && on && list.length > 0;
  useEffect(() => {
    if (!waiting) return;
    const look = () => void api.snippetsAccess(false).then(setAllowed, () => {});
    look();
    const timer = window.setInterval(look, 3000);
    return () => window.clearInterval(timer);
  }, [waiting]);

  const listRef = useRef(list);
  listRef.current = list;
  const { undo, offerUndo } = useSnippetUndo((x) => {
    // Its shortcut may have been given to a new snippet since.
    if (!listRef.current.some((y) => y.trigger === x.trigger)) void save([x, ...listRef.current]);
  });
  const remove = async (x: Snippet) => {
    if (!(await save(list.filter((y) => y.trigger !== x.trigger), x.trigger))) return;
    offerUndo(`${x.trigger} deleted.`, x);
  };

  return (
    <div className="notesp" inert={saving} aria-busy={saving}>
      <form
        className="notesp-new"
        onSubmit={(e) => {
          e.preventDefault();
          if (!t || problem || !text) return;
          const rest = list.filter((x) => x.trigger !== (editing ?? t));
          void save([{ trigger: t, text }, ...rest], at);
        }}
      >
        <input className="field mono" value={trigger} onChange={(e) => change({ trigger: e.target.value })} placeholder="Shortcut, e.g. ;addr" aria-label="Shortcut" spellCheck={false} autoComplete="off" />
        <textarea
          className="field"
          rows={4}
          value={text}
          onChange={(e) => change({ text: e.target.value })}
          onKeyDown={(e) => {
            if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) e.currentTarget.form?.requestSubmit();
            if (e.key === "Escape") finish(at);
          }}
          placeholder={`The text it turns into. ${SAVE_KEYS} saves.`}
          aria-label="Snippet text"
        />
        {(error || copyError) && <Notice>{error ?? copyError}</Notice>}
        <UndoBar undo={undo} />
        {problem && <p className="err">{problem}</p>}
        <div className="row">
          <Switch on={on} onChange={(v) => void set("snippets.on", v ? "1" : "0")} label="Expand snippets while typing" />
          <span className="muted">{on ? "On" : "Off"}</span>
          <span className="grow" />
          {editing && (
            <button type="button" className="btn ghost sm" onClick={() => finish(at)}>
              Cancel
            </button>
          )}
          <button className="btn primary sm" disabled={!t || !!problem || !text}>
            {editing ? "Save" : (<><Plus /> Add</>)}
          </button>
        </div>
        {waiting && !allowed ? (
          <div className="notice info">
            <span className="grow">To type these, Aru needs Accessibility access. Already on? macOS forgets after an update: remove Aru there with −, then allow it again.</span>
            <button type="button" className="btn sm" onClick={() => void api.snippetsAccess(true).then(setAllowed, () => {})}>
              Allow
            </button>
          </div>
        ) : (
          <p className="faint">Type a shortcut in any app and it turns into the text. Starting shortcuts with ; or / stops them firing inside normal words. Aru's own windows are left alone.</p>
        )}
      </form>
      <ul className="notesp-list">
        {list.length === 0 && <li className="muted">No snippets yet. Try ;email for your email address.</li>}
        {list.map((x) => (
          <li key={x.trigger} className={`note ${editing === x.trigger ? "editing" : ""}`}>
            <button className="note-body" onClick={() => setEditing(x.trigger)} title="Edit">
              <span className="mono snip-trigger">{x.trigger}</span>
              <span className="note-text">{x.text}</span>
            </button>
            <div className="note-actions">
              <button className="icon-btn" aria-label={`Edit ${x.trigger}`} onClick={() => setEditing(x.trigger)}>
                <Pencil />
              </button>
              <button className="icon-btn" aria-label={`Copy the text of ${x.trigger}`} onClick={() => void copy(x.text)}>
                <CopyMark done={copied === x.text} />
              </button>
              <button className="icon-btn" aria-label={`Delete ${x.trigger}`} onClick={() => void remove(x)}>
                <Trash2 />
              </button>
            </div>
          </li>
        ))}
      </ul>
    </div>
  );
}
