import { Retry } from "../ui/Retry";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Archive, ExternalLink, MailOpen, Paperclip, Plus, RefreshCw, Search, Star, Trash2 } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { api, errText, type FullMessage, type MessageSummary, type Unread } from "../lib/api";
import { mailDate } from "../lib/format";
import { useAsync, useDebounced, useEvent, useNow, useSettings } from "../lib/hooks";
import { hasRemoteContent, mailCsp } from "../lib/mailbody";
import { Notice, Seg, Spinner } from "../ui/controls";
import { SyncNotice } from "./SyncNotice";
import { friendlySyncError } from "../lib/syncerror";
import { unreadTotal } from "../lib/unread";
import { AddAccount } from "./AddAccount";

const FOLDERS = [
  { value: "in:inbox category:primary", label: "Primary" },
  { value: "in:inbox", label: "Everything" },
  { value: "in:inbox is:unread", label: "Unread" },
  { value: "is:starred", label: "Starred" },
];

type Props = { account: string; unread: Unread[]; onAccount: (a: string) => void; goSettings: () => void };

export function InboxView({ account, unread, onAccount, goSettings }: Props) {
  const accounts = useAsync(() => api.accounts(), []);
  useEvent("accounts:changed", () => void accounts.reload());

  // First launch: connect an email right here. Stays up after mail connects
  // so the calendar step that follows isn't swapped out from under the user.
  const [setup, setSetup] = useState(false);
  // No email yet: say so calmly and let the person choose to connect. The
  // form only appears once they ask for it, so a first run that skipped
  // the tour doesn't land on a sign-in form.
  if (!setup && accounts.error && !accounts.data)
    return <div className="empty"><Retry label="email accounts" sources={[accounts]} /></div>;
  if (accounts.data?.length === 0 && !setup)
    return (
      <div className="empty first-run">
        <h3>No email connected</h3>
        <p className="muted first-run-note">
          That's fine: the notch, timers, agents, weather and everything else in Aru work without it. Connect an email when you want mail, calendar and money here too. It
          stays on this computer.
        </p>
        <div className="row">
          <button className="btn primary" onClick={() => setSetup(true)}>
            <Plus aria-hidden /> Connect email
          </button>
        </div>
      </div>
    );
  if (setup)
    return (
      <div className="empty first-run">
        <h3>Add your email</h3>
        <p className="muted first-run-note">Optional. The notch and everything else in Aru work without it.</p>
        <AddAccount
          first
          onCancel={accounts.data?.length === 0 ? () => setSetup(false) : undefined}
          onConnected={() => setSetup(true)}
          onAdded={(email) => {
            setSetup(false);
            void accounts.reload();
            onAccount(email);
          }}
        />
      </div>
    );

  const list = accounts.data ?? [];
  const selected = account === "all" ? list.map((a) => a.email) : [account];
  const total = unreadTotal(unread);

  return (
    <div className="inbox">
      <aside className="acct-rail" aria-label="Accounts">
        <h2 className="sec-h">Inboxes</h2>
        <button className={`acct ${account === "all" ? "on" : ""}`} onClick={() => onAccount("all")} aria-current={account === "all" ? "page" : undefined}>
          <span className="acct-dot all" aria-hidden />
          <span className="grow truncate">All inboxes</span>
          {total > 0 && <span className="num acct-n">{total}</span>}
        </button>
        {list.map((a) => {
          const u = unread.find((x) => x.account === a.email);
          return (
            <button key={a.email} className={`acct ${account === a.email ? "on" : ""}`} onClick={() => onAccount(a.email)} aria-current={account === a.email ? "page" : undefined} title={a.email}>
              <span className="acct-dot" style={{ background: a.color }} aria-hidden />
              <span className="grow truncate">{a.email}</span>
              {a.needs_auth ? <span className="err acct-n">Sign in</span> : u && u.primary > 0 && <span className="num acct-n">{u.primary}</span>}
            </button>
          );
        })}
        <button className="acct add" onClick={goSettings}>
          <Plus aria-hidden />
          <span className="grow">Add account</span>
        </button>
      </aside>
      {accounts.data && <MailPane key={selected.join(",")} accounts={selected} colors={Object.fromEntries(list.map((a) => [a.email, a.color]))} showAccount={selected.length > 1} />}
    </div>
  );
}

function MailPane({ accounts, colors, showAccount }: { accounts: string[]; colors: Record<string, string>; showAccount: boolean }) {
  const [folder, setFolder] = useState(FOLDERS[0].value);
  const [q, setQ] = useState("");
  const query = [folder, useDebounced(q.trim(), 400)].filter(Boolean).join(" ");
  const [msgs, setMsgs] = useState<MessageSummary[]>([]);
  const [pages, setPages] = useState<Record<string, string>>({});
  const [errors, setErrors] = useState<Record<string, string>>({});
  const [loading, setLoading] = useState(true);
  const [more, setMore] = useState(false);
  const [open, setOpen] = useState<MessageSummary | null>(null);
  const seq = useRef(0);
  const now = useNow(60_000);

  const load = async () => {
    const n = ++seq.current;
    setLoading(true);
    try {
      const p = await api.mailList(accounts, query, {});
      if (n !== seq.current) return;
      setMsgs(p.messages);
      setPages(p.pages);
      setErrors(p.errors);
    } catch (e) {
      if (n === seq.current) setErrors({ "": errText(e) });
    } finally {
      if (n === seq.current) setLoading(false);
    }
  };
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useEffect(() => void load(), [query]);

  const loadMore = async () => {
    setMore(true);
    try {
      const p = await api.mailList(Object.keys(pages), query, pages);
      setMsgs((m) => [...m, ...p.messages.filter((x) => !m.some((y) => y.id === x.id))].sort((a, b) => b.date - a.date));
      setPages(p.pages);
      setErrors(p.errors);
    } catch (e) {
      setErrors({ "": errText(e) });
    } finally {
      setMore(false);
    }
  };

  const patch = (id: string, f: Partial<MessageSummary>) => {
    setMsgs((m) => m.map((x) => (x.id === id ? { ...x, ...f } : x)));
    setOpen((o) => (o && o.id === id ? { ...o, ...f } : o));
  };
  const drop = (m: MessageSummary) => {
    const i = msgs.findIndex((x) => x.id === m.id);
    const rest = msgs.filter((x) => x.id !== m.id);
    setMsgs(rest);
    setOpen(rest[Math.min(i, rest.length - 1)] ?? null);
  };
  const act = {
    archive: (m: MessageSummary) => (drop(m), api.mailModify(m.account, m.id, [], ["INBOX"]).catch((e) => setErrors({ "": errText(e) }))),
    trash: (m: MessageSummary) => (drop(m), api.mailModify(m.account, m.id, ["TRASH"], []).catch((e) => setErrors({ "": errText(e) }))),
    star: (m: MessageSummary) => (patch(m.id, { starred: !m.starred }), api.mailModify(m.account, m.id, m.starred ? [] : ["STARRED"], m.starred ? ["STARRED"] : [])),
    unread: (m: MessageSummary) => (patch(m.id, { unread: true }), setOpen(null), api.mailModify(m.account, m.id, ["UNREAD"], [])),
  };

  // j / k to move, e archive, s star, u unread, # delete. Ignored while typing.
  const keys = useRef({ msgs, open, act, setOpen });
  keys.current = { msgs, open, act, setOpen };
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement;
      if (e.defaultPrevented || e.isComposing || t.closest("input, textarea, select, [contenteditable], [role=dialog]") || e.ctrlKey || e.altKey || e.metaKey) return;
      if (e.repeat && ["#", "Delete", "e", "s", "u"].includes(e.key)) return;
      const { msgs, open, act, setOpen } = keys.current;
      const i = open ? msgs.findIndex((m) => m.id === open.id) : -1;
      if (e.key === "j" || e.key === "ArrowDown") setOpen(msgs[Math.min(i + 1, msgs.length - 1)] ?? null);
      else if (e.key === "k" || e.key === "ArrowUp") setOpen(msgs[Math.max(i - 1, 0)] ?? null);
      else if (!open) return;
      else if (e.key === "e") void act.archive(open);
      else if (e.key === "s") void act.star(open);
      else if (e.key === "u") void act.unread(open);
      else if (e.key === "#" || e.key === "Delete") void act.trash(open);
      else return;
      e.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const errs = Object.entries(errors);
  return (
    <>
      <section className="mail-list" aria-label="Messages">
        <div className="mail-tools">
          <div className="search">
            <Search width={15} />
            <input className="field" placeholder="Search mail, e.g. from:amazon invoice" value={q} onChange={(e) => setQ(e.target.value)} aria-label="Search mail" />
          </div>
          <div className="row">
            <Seg label="Folder" value={folder} onChange={setFolder} options={FOLDERS} />
            <span className="grow" />
            <button className="icon-btn" aria-label="Refresh" title="Refresh" onClick={() => void load()} disabled={loading}>
              <RefreshCw className={loading ? "spin" : ""} />
            </button>
          </div>
        </div>
        {errs.map(([a, e]) => (
          <SyncNotice key={a} account={a} error={e} onSignedIn={() => void load()} />
        ))}
        <ul className="mail-rows">
          {loading && msgs.length === 0 && (
            <li className="empty">
              <Spinner />
            </li>
          )}
          {!loading && msgs.length === 0 && errs.length === 0 && (
            <li className="empty">
              <p>{q ? `Nothing matches “${q}”.` : "Nothing here. Inbox zero, or close to it."}</p>
            </li>
          )}
          {msgs.map((m) => (
            <li key={m.account + m.id}>
              <button className={`mail-row ${m.unread ? "unread" : ""} ${open?.id === m.id ? "on" : ""}`} onClick={() => setOpen(m)}>
                {showAccount && <span className="acct-bar" style={{ background: colors[m.account] }} aria-hidden />}
                <span className="mail-from truncate">{m.from_name || m.from}</span>
                <span className="mail-date num">{mailDate(m.date, now)}</span>
                <span className="mail-subj truncate">
                  {m.starred && <Star className="star" aria-label="Starred" />}
                  {m.has_attachment && <Paperclip className="faint clip-ic" aria-label="Has attachment" />}
                  {m.subject || "(no subject)"}
                </span>
                <span className="mail-snip truncate">{m.snippet}</span>
              </button>
            </li>
          ))}
          {Object.keys(pages).length > 0 && msgs.length > 0 && (
            <li className="mail-more">
              <button className="btn ghost" onClick={() => void loadMore()} disabled={more}>
                {more ? <Spinner /> : null} Load older mail
              </button>
            </li>
          )}
        </ul>
      </section>
      <section className="reader" aria-label="Message">
        {open ? (
          <Reader key={open.account + open.id} m={open} act={act} onRead={() => patch(open.id, { unread: false })} />
        ) : (
          <div className="empty faint">
            <MailOpen width={28} height={28} />
            <p>Pick a message. J and K move, E archives, S stars, U marks unread.</p>
          </div>
        )}
      </section>
    </>
  );
}

type Actions = Record<"archive" | "trash" | "star" | "unread", (m: MessageSummary) => unknown>;

function Reader({ m, act, onRead }: { m: MessageSummary; act: Actions; onRead: () => void }) {
  // Marking it unread closes the reader (and so may unmount it) before the
  // body arrives; the late answer must not mark it read again.
  const live = useRef(true);
  useEffect(() => {
    live.current = true;
    return () => {
      live.current = false;
    };
  }, []);
  const full = useAsync<FullMessage>(async () => {
    const f = await api.mailGet(m.account, m.id);
    if (live.current) onRead();
    return f;
  }, []);
  const f = full.data;
  return (
    <article className="msg">
      <header className="msg-head">
        <div className="msg-actions">
          <button className="btn sm" onClick={() => void act.archive(m)} title="Archive (E)">
            <Archive /> Archive
          </button>
          <button className={`icon-btn ${m.starred ? "on" : ""}`} onClick={() => void act.star(m)} aria-label={m.starred ? "Unstar" : "Star"} title="Star (S)">
            <Star className={m.starred ? "filled" : ""} />
          </button>
          <button className="icon-btn" onClick={() => void act.unread(m)} aria-label="Mark unread" title="Mark unread (U)">
            <MailOpen />
          </button>
          <button className="icon-btn" onClick={() => void act.trash(m)} aria-label="Move to bin" title="Move to bin (#)">
            <Trash2 />
          </button>
          <span className="grow" />
          {f?.web_url && (
            <button className="btn ghost sm" onClick={() => void openUrl(f.web_url)}>
              <ExternalLink /> Reply in Gmail
            </button>
          )}
        </div>
        <h1 className="msg-subj">{m.subject || "(no subject)"}</h1>
        <div className="msg-meta">
          <span className="msg-avatar" aria-hidden>
            {(m.from_name || m.from).slice(0, 1).toUpperCase()}
          </span>
          <div className="grow">
            <div className="truncate">
              <strong>{m.from_name || m.from}</strong> <span className="faint">{m.from_name ? `<${m.from}>` : ""}</span>
            </div>
            <div className="faint truncate">
              to {f?.to || m.account}
              {f?.cc ? `, cc ${f.cc}` : ""}
            </div>
          </div>
          <span className="faint num">{new Date(m.date).toLocaleString(undefined, { day: "numeric", month: "short", hour: "numeric", minute: "2-digit" })}</span>
        </div>
        {f && f.attachments.length > 0 && (
          <div className="msg-files">
            <Paperclip className="faint" width={14} />
            {f.attachments.map((a) => (
              <span key={a} className="file-chip truncate">
                {a}
              </span>
            ))}
          </div>
        )}
      </header>
      {full.error && <Notice>{friendlySyncError(full.error)}</Notice>}
      {!f && !full.error && (
        <div className="empty">
          <Spinner />
        </div>
      )}
      {f && <MailBody key={f.summary.id} html={f.html} text={f.text} from={f.summary.from} />}
    </article>
  );
}

const esc = (s: string) => s.replace(/[&<>]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;" })[c]!);

/** The email renders in a sandboxed frame: no scripts, links open in the
 *  default browser, on white paper because that's what senders design for.
 *  Remote images (and other remote content) stay blocked until you ask, so
 *  senders can't tell when you opened their email. */
function MailBody({ html, text, from }: { html: string; text: string; from: string }) {
  const ref = useRef<HTMLIFrameElement>(null);
  const [h, setH] = useState(400);
  const { s, set } = useSettings();
  const trusted: string[] = (() => {
    try {
      return JSON.parse(s["mail.images.senders"] || "[]") as string[];
    } catch {
      return [];
    }
  })();
  const sender = from.toLowerCase();
  const [shown, setShown] = useState(false);
  const remote = hasRemoteContent(html);
  const load = shown || s["mail.images"] === "always" || trusted.includes(sender);
  const doc = `<!doctype html><html><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="${mailCsp(load)}"><base target="_blank"><style>
    html,body{margin:0;background:#fff;color:#1b1b1f;font:14px/1.55 "Segoe UI",system-ui,sans-serif;word-wrap:break-word}
    body{padding:20px 24px}img{max-width:100%;height:auto}pre{white-space:pre-wrap;font:inherit}a{color:#0b57d0}
    blockquote{margin:0 0 0 8px;padding-left:12px;border-left:3px solid #d0d0d6;color:#55555e}
  </style></head><body>${html || `<pre>${esc(text)}</pre>`}</body></html>`;
  const onLoad = () => {
    const d = ref.current?.contentDocument;
    if (!d) return;
    d.addEventListener("click", (e) => {
      const a = (e.target as HTMLElement).closest("a");
      if (!a) return;
      e.preventDefault();
      const href = a.getAttribute("href") ?? "";
      if (/^(https?:|mailto:)/i.test(href)) void openUrl(href);
    });
    const fit = () => setH(Math.max(200, d.documentElement.scrollHeight));
    fit();
    d.querySelectorAll("img").forEach((img) => img.addEventListener("load", fit));
  };
  return (
    <>
      {remote && !load && (
        <div className="img-bar">
          <span className="grow">Images hidden to stop tracking.</span>
          <button className="btn sm" onClick={() => setShown(true)}>
            Show images
          </button>
          {sender && (
            <button className="btn sm ghost" onClick={() => void set("mail.images.senders", JSON.stringify([...trusted, sender].slice(-500)))}>
              Always for sender
            </button>
          )}
        </div>
      )}
      <iframe ref={ref} className="msg-body" title="Message body" sandbox="allow-same-origin" srcDoc={doc} onLoad={onLoad} style={{ height: h }} />
    </>
  );
}
