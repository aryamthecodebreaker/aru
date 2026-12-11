import { Copy, Pencil, Pin, PinOff, Plus, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { api, errText, type Note } from "../../lib/api";
import { relative, textMeta } from "../../lib/format";
import { useAsync, useDebounced, useJsonSetting, useNow, useSettings } from "../../lib/hooks";
import { Notice, Range, Seg, Switch } from "../../ui/controls";
import { Led, type LedEffect } from "../../ui/Led";
import { IS_MAC } from "../../lib/platform";

const SAVE_KEYS = IS_MAC ? "⌘↩" : "Ctrl+Enter";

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
  const [text, setText] = useState(s["message.text"] ?? "");
  const saved = useDebounced(text, 400);
  useEffect(() => {
    if (saved !== (s["message.text"] ?? "")) void set("message.text", saved);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [saved]);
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
        <input className="field" maxLength={80} placeholder="Back at 3 · Deep work · Do not disturb" value={text} onChange={(e) => setText(e.target.value)} aria-label="Message" />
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
  const { s, set } = useSettings();
  const [text, setText] = useState(s["scratchpad"] ?? "");
  const saved = useDebounced(text, 500);
  // Settings arrive after first paint on a cold start.
  const [synced, setSynced] = useState(s["scratchpad"] !== undefined);
  useEffect(() => {
    if (!synced && s["scratchpad"] !== undefined) {
      setText(s["scratchpad"]);
      setSynced(true);
    }
  }, [s, synced]);
  useEffect(() => {
    if (synced && saved !== (s["scratchpad"] ?? "")) void set("scratchpad", saved);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [saved]);
  const m = textMeta(text);
  return (
    <div className="scratch">
      <textarea className="field" value={text} onChange={(e) => (setSynced(true), setText(e.target.value))} placeholder="Anything. It saves as you type." aria-label="Scratchpad" />
      <div className="row">
        <span className="faint grow num">
          {m.words} words · {m.chars} chars · {text ? text.split("\n").length : 0} lines{text !== saved ? " · saving" : ""}
        </span>
        <button className="btn sm" disabled={!text} onClick={() => void api.clipCopy(text)}>
          <Copy /> Copy
        </button>
        <button className="btn ghost sm" disabled={!text} onClick={() => (setSynced(true), setText(""))}>
          Clear
        </button>
      </div>
    </div>
  );
}

// -------------------------------------------------------------------- notes

export function NotesPanel() {
  const notes = useAsync(() => api.notes(), []);
  const [draft, setDraft] = useState("");
  const [editing, setEditing] = useState<Note | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const now = useNow(60_000);
  const run = (p: Promise<unknown>) => p.then(notes.reload).catch((e) => setErr(errText(e)));
  const list = [...(notes.data ?? [])].sort((a, b) => Number(b.pinned) - Number(a.pinned) || b.updated - a.updated);

  return (
    <div className="notesp">
      <form
        className="notesp-new"
        onSubmit={(e) => {
          e.preventDefault();
          const body = draft.trim();
          if (!body) return;
          void run(api.noteSave(editing?.id ?? null, body, editing?.pinned ?? false));
          setDraft("");
          setEditing(null);
        }}
      >
        <textarea
          className="field"
          rows={3}
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) e.currentTarget.form?.requestSubmit();
            if (e.key === "Escape" && editing) (setEditing(null), setDraft(""));
          }}
          placeholder={editing ? "Edit note" : `New note. ${SAVE_KEYS} saves.`}
          aria-label={editing ? "Edit note" : "New note"}
        />
        <div className="row">
          <span className="grow" />
          {editing && (
            <button type="button" className="btn ghost sm" onClick={() => (setEditing(null), setDraft(""))}>
              Cancel
            </button>
          )}
          <button className="btn primary sm" disabled={!draft.trim()}>
            {editing ? "Save" : (<><Plus /> Add note</>)}
          </button>
        </div>
      </form>
      {err && <Notice>{err}</Notice>}
      <ul className="notesp-list">
        {notes.data && list.length === 0 && <li className="muted">No notes yet.</li>}
        {list.map((n) => (
          <li key={n.id} className={`note ${n.pinned ? "pinned" : ""} ${editing?.id === n.id ? "editing" : ""}`}>
            <button className="note-body" onClick={() => (setEditing(n), setDraft(n.body))} title="Edit">
              <span className="note-text">{n.body}</span>
              <span className="faint">{relative(n.updated * 1000, now)}</span>
            </button>
            <div className="note-actions">
              <button className="icon-btn" aria-label={n.pinned ? "Unpin note" : "Pin note"} onClick={() => void run(api.noteSave(n.id, n.body, !n.pinned))}>
                {n.pinned ? <PinOff /> : <Pin />}
              </button>
              <button className="icon-btn" aria-label="Copy note" onClick={() => void api.clipCopy(n.body)}>
                <Copy />
              </button>
              <button className="icon-btn" aria-label="Delete note" onClick={() => void run(api.noteDelete(n.id))}>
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

/** Shortcut → phrase pairs. Rust's keyboard hook does the swapping (snippets.rs). */
export function SnippetsPanel() {
  const { s, set } = useSettings();
  const [list, setList] = useJsonSetting<Snippet[]>("snippets.items", []);
  const [trigger, setTrigger] = useState("");
  const [text, setText] = useState("");
  const [editing, setEditing] = useState<string | null>(null);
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
  const reset = () => (setTrigger(""), setText(""), setEditing(null));

  return (
    <div className="notesp">
      <form
        className="notesp-new"
        onSubmit={(e) => {
          e.preventDefault();
          if (!t || problem || !text) return;
          const rest = list.filter((x) => x.trigger !== (editing ?? t));
          void setList([{ trigger: t, text }, ...rest]);
          reset();
        }}
      >
        <input className="field mono" value={trigger} onChange={(e) => setTrigger(e.target.value)} placeholder="Shortcut, e.g. ;addr" aria-label="Shortcut" spellCheck={false} autoComplete="off" />
        <textarea
          className="field"
          rows={4}
          value={text}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) e.currentTarget.form?.requestSubmit();
            if (e.key === "Escape") reset();
          }}
          placeholder={`The text it turns into. ${SAVE_KEYS} saves.`}
          aria-label="Snippet text"
        />
        {problem && <p className="err">{problem}</p>}
        <div className="row">
          <Switch on={on} onChange={(v) => void set("snippets.on", v ? "1" : "0")} label="Expand snippets while typing" />
          <span className="muted">{on ? "On" : "Off"}</span>
          <span className="grow" />
          {editing && (
            <button type="button" className="btn ghost sm" onClick={reset}>
              Cancel
            </button>
          )}
          <button className="btn primary sm" disabled={!t || !!problem || !text}>
            {editing ? "Save" : (<><Plus /> Add</>)}
          </button>
        </div>
        <p className="faint">Type a shortcut in any app and it turns into the text. Starting shortcuts with ; or / stops them firing inside normal words. Aru's own windows are left alone.</p>
      </form>
      <ul className="notesp-list">
        {list.length === 0 && <li className="muted">No snippets yet. Try ;email for your email address.</li>}
        {list.map((x) => (
          <li key={x.trigger} className={`note ${editing === x.trigger ? "editing" : ""}`}>
            <button className="note-body" onClick={() => (setEditing(x.trigger), setTrigger(x.trigger), setText(x.text))} title="Edit">
              <span className="mono snip-trigger">{x.trigger}</span>
              <span className="note-text">{x.text}</span>
            </button>
            <div className="note-actions">
              <button className="icon-btn" aria-label={`Edit ${x.trigger}`} onClick={() => (setEditing(x.trigger), setTrigger(x.trigger), setText(x.text))}>
                <Pencil />
              </button>
              <button className="icon-btn" aria-label={`Copy the text of ${x.trigger}`} onClick={() => void api.clipCopy(x.text)}>
                <Copy />
              </button>
              <button className="icon-btn" aria-label={`Delete ${x.trigger}`} onClick={() => void setList(list.filter((y) => y.trigger !== x.trigger))}>
                <Trash2 />
              </button>
            </div>
          </li>
        ))}
      </ul>
    </div>
  );
}
