import { useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Cloud, ExternalLink, FolderOpen, X } from "../../ui/icons";
import { api, errText } from "../../lib/api";
import { relative } from "../../lib/format";
import { useAsync, useJsonSetting, useNow } from "../../lib/hooks";
import { createSession, createStore } from "../../lib/store";
import { Notice, Seg, Spinner } from "../../ui/controls";
import { useNotch } from "../data";
import { baseName, pickFiles } from "./files/shared";
import type { PanelProps } from "../panels";
import { useToolCtx } from "./say";
import type { ToolCtx, ToolDef } from "./types";

type Setup = { installed: boolean; projects: { path: string; name: string }[] };
/** Claude Code's own account, which can be another one than the browser's. */
type Account = { signed_in: boolean; email: string | null } | null;
type Ask = { text: string; options: string[] };
type Outcome = { id?: string; ask?: Ask };
type Task = { id: string; title: string; folder: string; model: string; at: number; account?: string };

const SENT = "tool.cloud-tasks.sent";
const KEEP = 20;

/** The names Claude Code takes; "" leaves it to the account's own choice. */
const MODELS = [
  { value: "", label: "Default" },
  { value: "haiku", label: "Haiku" },
  { value: "sonnet", label: "Sonnet" },
  { value: "opus", label: "Opus" },
  { value: "fable", label: "Fable" },
];

/** What's being written, here so the command bar can fill it in, and so it
 *  outlives the board folding away. */
export const cloudDraft = createStore("");
const useFolder = createSession("");
/** The task on its way, from Send until Claude Code has it or asks something. */
const sending = createStore<{ busy: boolean; ask: Ask | null; task: Omit<Task, "id" | "at"> | null }>({ busy: false, ask: null, task: null });
const failed = createStore<string | null>(null);

const run = <T,>(action: string, args?: unknown) => api.tool<T>("cloud-tasks", action, args);
const linkTo = (t: Task) => `https://claude.ai/code/${t.id}`;

/** The first line, short enough for a row. */
export function titleOf(task: string): string {
  const line = task.trim().split("\n")[0].trim();
  return line.length > 80 ? `${line.slice(0, 79).trimEnd()}…` : line;
}

function CloudTasks({ flash }: ToolCtx) {
  const { usage } = useNotch();
  const setup = useAsync(() => run<Setup>("setup"), []);
  const account = useAsync(() => run<Account>("account"), []).data ?? null;
  const [sent, setSent] = useJsonSetting<Task[]>(SENT, []);
  const [model, setModel] = useJsonSetting<string>("tool.cloud-tasks.model", "");
  const [picked, setPicked] = useFolder();
  const text = cloudDraft.use();
  const { busy, ask } = sending.use();
  const err = failed.use();
  const now = useNow(30_000);

  if (setup.error) return <Notice>{errText(setup.error)}</Notice>;
  if (!setup.data) return <Spinner />;
  if (!setup.data.installed) {
    return (
      <div className="ct">
        <p>Cloud tasks need Claude Code on this computer, signed in with a paid Claude plan.</p>
        <p className="faint">Install it, run “claude” once in a terminal to sign in, then come back here.</p>
        <div className="row">
          <button className="btn" onClick={() => void openUrl("https://code.claude.com/docs/en/setup")}>
            <ExternalLink /> How to install it
          </button>
          <button className="btn ghost" onClick={() => void setup.reload()}>
            Look again
          </button>
        </div>
      </div>
    );
  }

  const projects = setup.data.projects;
  const folder = picked || projects[0]?.path || "";
  const listed = !folder || projects.some((p) => p.path === folder) ? projects : [{ path: folder, name: baseName(folder) }, ...projects];
  const five = usage?.claude?.five_hour;
  const used = five && !five.reset_passed ? five.used_percent : null;

  // The board can close before Claude Code is done; this carries on then.
  const follow = async (step: Promise<Outcome>, task: Omit<Task, "id" | "at">) => {
    failed.set(null);
    sending.set({ busy: true, ask: null, task });
    try {
      const r = await step;
      if (r.ask) return sending.set({ busy: false, ask: r.ask, task });
      sending.set({ busy: false, ask: null, task: null });
      cloudDraft.set("");
      const saved = await api.settingsAll().then((s) => JSON.parse(s[SENT] || "[]") as Task[], () => sent);
      await setSent([{ ...task, id: r.id!, at: Date.now() }, ...saved.filter((t) => t.id !== r.id)].slice(0, KEEP));
      flash("Sent to the cloud", task.title);
    } catch (e) {
      sending.set({ busy: false, ask: null, task: null });
      failed.set(errText(e));
    }
  };
  const start = () => {
    if (busy || ask || !text.trim() || !folder) return;
    void follow(run<Outcome>("start", { task: text, folder, model }), { title: titleOf(text), folder, model, account: account?.email ?? undefined });
  };
  const answer = (option: string) => {
    const { task } = sending.get();
    if (task) void follow(run<Outcome>("answer", { option }), task);
  };
  const stop = () => {
    void run("cancel").catch(() => {});
    sending.set({ busy: false, ask: null, task: null });
  };

  if (account && !account.signed_in) {
    return (
      <div className="ct">
        <p>Claude Code isn't signed in with a Claude account.</p>
        <p className="faint">Run “claude auth login” in a terminal, then come back here. Cloud tasks need a paid Claude plan.</p>
      </div>
    );
  }

  return (
    <div className="ct">
      {ask ? (
        <section className="ct-ask" aria-label="Claude Code asks first">
          <strong>Claude Code asks first</strong>
          <p className="ct-asked">{ask.text}</p>
          <div className="row wrap">
            {ask.options.map((o) => (
              <button key={o} className="btn sm" onClick={() => answer(o)}>
                {o}
              </button>
            ))}
            <span className="grow" />
            <button className="btn sm ghost" onClick={stop}>
              Don't send
            </button>
          </div>
        </section>
      ) : (
        <>
          <textarea
            className="field ct-task"
            rows={4}
            placeholder="What should Claude do? It can be as long as you like."
            aria-label="Task"
            value={text}
            disabled={busy}
            onChange={(e) => cloudDraft.set(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && (e.ctrlKey || e.metaKey) && !e.nativeEvent.isComposing) start();
            }}
          />
          <div className="row wrap">
            {listed.length > 0 && (
              <select className="field ct-project" aria-label="Project" title={folder} value={folder} disabled={busy} onChange={(e) => setPicked(e.target.value)}>
                {listed.map((p) => (
                  <option key={p.path} value={p.path} title={p.path}>
                    {p.name}
                  </option>
                ))}
              </select>
            )}
            <button className={`btn sm ${listed.length ? "ghost" : ""}`} disabled={busy} onClick={() => void pickFiles({ folders: true, multiple: false }).then(([d]) => d && setPicked(d))}>
              <FolderOpen /> {listed.length ? "Other folder" : "Pick a project folder"}
            </button>
            <span className="grow" />
            <Seg label="Model" options={MODELS} value={model} onChange={(m) => void setModel(m)} />
          </div>
          <div className="row">
            <p className="faint grow">
              {account?.email ? `Goes to ${account.email}, on its Claude plan` : "Uses your Claude plan"}
              {used != null && ` (${Math.round(used)}% of 5 hours used)`}, and keeps going with this computer off. Claude works from what's on GitHub, so push your changes first.
            </p>
            <button className="btn primary" disabled={busy || !text.trim() || !folder} onClick={start}>
              {busy ? <Spinner size={14} /> : <Cloud />} {busy ? "Sending…" : "Send"}
            </button>
          </div>
        </>
      )}
      {err && <Notice>{err}</Notice>}
      {sent.length > 0 && (
        <section>
          <div className="row">
            <h3 className="bay-h grow">Sent</h3>
            <span className="faint">Open one to read Claude's answer. {account?.email && `Your browser has to be signed in as ${account.email}.`}</span>
          </div>
          <ul className="list ct-sent">
            {sent.map((t) => (
              <SentTask key={t.id} task={t} now={now} onForget={() => void setSent(sent.filter((x) => x.id !== t.id))} />
            ))}
          </ul>
        </section>
      )}
    </div>
  );
}

/** What a message led to can come in below the board's edge. */
const intoView = (el: HTMLElement | null) => el?.scrollIntoView({ block: "nearest" });

/** Messages being written, by task. */
const messages = createStore<Record<string, string>>({});

function SentTask({ task, now, onForget }: { task: Task; now: number; onForget: () => void }) {
  const text = messages.use()[task.id] ?? "";
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState<{ text: string; err?: boolean } | null>(null);
  const write = (v: string) => messages.set((m) => ({ ...m, [task.id]: v }));
  const send = () => {
    if (busy || !text.trim()) return;
    setBusy(true);
    setNote(null);
    run("send", { id: task.id, text, folder: task.folder })
      .then(() => {
        write("");
        setNote({ text: "Message sent" });
      })
      .catch((e) => setNote({ text: errText(e), err: true }))
      .finally(() => setBusy(false));
  };
  const model = MODELS.find((m) => m.value && m.value === task.model)?.label;
  return (
    <li>
      <div className="row">
        <span className="grow ct-what">
          <span className="truncate" title={task.title}>
            {task.title}
          </span>
          <span className="faint truncate">{[baseName(task.folder), model, relative(task.at, now)].filter(Boolean).join(" · ")}</span>
        </span>
        <button className="btn sm" title={task.account && `Opens for ${task.account}`} onClick={() => void openUrl(linkTo(task)).catch((e) => setNote({ text: errText(e), err: true }))}>
          <ExternalLink /> Open
        </button>
        <button className="icon-btn" aria-label={`Take ${task.title} off this list`} title="Take off this list. It keeps running." onClick={onForget}>
          <X />
        </button>
      </div>
      <div className="row">
        <input
          className="field grow"
          placeholder="Send another message"
          aria-label={`Message to ${task.title}`}
          value={text}
          disabled={busy}
          onChange={(e) => write(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.nativeEvent.isComposing) send();
          }}
        />
        {(text.trim() || busy) && (
          <button className="btn sm" disabled={busy} onClick={send}>
            {busy ? "Sending…" : "Send message"}
          </button>
        )}
      </div>
      {note && (
        <p ref={intoView} className={note.err ? "err" : "faint"} role={note.err ? "alert" : "status"}>
          {note.text}
        </p>
      )}
    </li>
  );
}

/** Its own panel, behind More. */
export function CloudPanel(props: PanelProps) {
  const { ctx, notice } = useToolCtx(props);
  return (
    <div className="ct-panel">
      {notice}
      <CloudTasks {...ctx} />
    </div>
  );
}

// The tile stays in Tools, and opens the panel.
export const tool: ToolDef = {
  id: "cloud-tasks",
  name: "Cloud tasks",
  blurb: "Give Claude Code a cloud task.",
  icon: Cloud,
  group: "Developer",
  platforms: ["windows", "mac", "linux"],
  status: "ready",
  words: ["claude cloud", "cloud agent", "claude code", "send task", "background agent", "remote agent", "prompt"],
  panel: "cloud",
};
