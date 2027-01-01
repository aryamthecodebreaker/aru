import { Retry } from "../ui/Retry";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Archive, ExternalLink, MailOpen, Paperclip, Plus, RefreshCw, Search, Star, Trash2, X } from "../ui/icons";
import { memo, useEffect, useMemo, useRef, useState } from "react";
import { api, errText, type FullMessage, type MessageSummary, type Unread } from "../lib/api";
import { createCache } from "../lib/cache";
import { mailHeading, runs } from "../lib/daygroups";
import { dayShort, initials, mailDate, time } from "../lib/format";
import { haveAnswer, remember, useCached, useDebounced, useEvent, useNow, useSettings } from "../lib/hooks";
import { hasRemoteContent, mailCsp } from "../lib/mailbody";
import { sameFields } from "../lib/same";
import { Notice, Seg, Spinner } from "../ui/controls";
import { SyncNotice } from "./SyncNotice";
import { friendlySyncError, needsSignIn } from "../lib/syncerror";
import { unreadTotal } from "../lib/unread";
import { AddAccount } from "./AddAccount";

const FOLDERS = [
  { value: "in:inbox category:primary", label: "Primary" },
  { value: "in:inbox", label: "Everything" },
  { value: "in:inbox is:unread", label: "Unread" },
  { value: "is:starred", label: "Starred" },
];

/** One list as last loaded: `key` says which accounts and search it answers. */
type Page = { key: string; msgs: MessageSummary[]; pages: Record<string, string> };
/** Recent lists, so switching account, folder or section shows mail at once. */
const lists = createCache<Page>(12);

type Props = {
  account: string;
  /** A message to open, from a link elsewhere in Aru. */
  message: string | null;
  unread: Unread[];
  /** Mail was read (-1) or marked unread (+1) here: keep the counts in step. */
  onCount: (account: string, by: number) => void;
  onAccount: (a: string) => void;
  goSettings: () => void;
};

export function InboxView({ account, message, unread, onCount, onAccount, goSettings }: Props) {
  const accounts = useCached("accounts", () => api.accounts());
  const [folder, setFolder] = useState(FOLDERS[0].value);
  useEvent("accounts:changed", () => void accounts.reload());

  // First launch: connect an email right here. Stays up after mail connects
  // so the calendar step that follows isn't swapped out from under the user.
  const [setup, setSetup] = useState(false);
  const [connected, setConnected] = useState(false);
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
        <h3>{connected ? "Email connected" : "Add your email"}</h3>
        {!connected && <p className="muted first-run-note">Optional. The notch and everything else in Aru work without it.</p>}
        <AddAccount
          first
          onCancel={accounts.data?.length === 0 ? () => setSetup(false) : undefined}
          onConnected={() => {
            setSetup(true);
            setConnected(true);
          }}
          onAdded={(email) => {
            setSetup(false);
            setConnected(false);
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
      {accounts.data && (
        <MailPane
          key={selected.join(",")}
          accounts={selected}
          colors={Object.fromEntries(list.map((a) => [a.email, a.color]))}
          showAccount={selected.length > 1}
          folder={folder}
          onFolder={setFolder}
          message={message}
          onOpened={() => onAccount(account)}
          onCount={onCount}
        />
      )}
    </div>
  );
}

type PaneProps = {
  accounts: string[];
  colors: Record<string, string>;
  showAccount: boolean;
  folder: string;
  onFolder: (f: string) => void;
  message: string | null;
  onOpened: () => void;
  onCount: (account: string, by: number) => void;
};

function MailPane({ accounts, colors, showAccount, folder, onFolder, message, onOpened, onCount }: PaneProps) {
  const [q, setQ] = useState("");
  const query = [folder, useDebounced(q.trim(), 400)].filter(Boolean).join(" ");
  const key = `${accounts.join(",")}|${query}`;
  const [page, setPage] = useState<Page>(() => lists.get(key) ?? { key, msgs: [], pages: {} });
  const { msgs, pages } = page;
  const [errors, setErrors] = useState<Record<string, string>>({});
  const [loading, setLoading] = useState(true);
  const [more, setMore] = useState(false);
  const [open, setOpen] = useState<MessageSummary | null>(null);
  const seq = useRef(0);
  const search = useRef<HTMLInputElement>(null);
  const rows = useRef<HTMLUListElement>(null);
  const now = useNow(60_000);

  useEffect(() => {
    // Not before the first answer: an empty list isn't an empty inbox yet.
    if (page.msgs.length || lists.get(page.key)) lists.set(page.key, page);
  }, [page]);

  /** `last`: what Aru kept of this list, to show until the answer is here. */
  const load = async (last?: ReturnType<typeof api.mailLast>) => {
    const n = ++seq.current;
    setLoading(true);
    const shown = last?.then((p) => p && n === seq.current && setPage({ key, msgs: p.messages, pages: p.pages })).catch(() => {});
    try {
      const p = await api.mailList(accounts, query, {});
      await shown;
      if (n !== seq.current) return;
      setPage((c) => keepFailed(c, { key, msgs: p.messages, pages: p.pages }, p.errors));
      setErrors(p.errors);
    } catch (e) {
      if (n === seq.current) setErrors({ "": errText(e) });
    } finally {
      if (n === seq.current) setLoading(false);
    }
  };
  useEffect(() => {
    const seen = lists.get(key);
    if (seen) setPage(seen);
    // A new window has seen nothing yet, but Aru remembers.
    void load(seen ? undefined : api.mailLast(accounts, query));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);

  // New mail arrived (Aru checks in the background): show it, unless older
  // pages are loaded, which a fresh first page would throw away.
  const older = useRef(false);
  useEffect(() => {
    older.current = false;
  }, [key]);
  const known = useRef<number | null>(null);
  useEvent<Unread[]>("mail:unread", (all) => {
    // Signed out by the mail service: its mail leaves the screen too.
    const out = all.filter((u) => needsSignIn(u.error)).map((u) => u.account);
    if (msgs.some((m) => out.includes(m.account))) {
      setPage((c) => ({ ...c, msgs: c.msgs.filter((m) => !out.includes(m.account)) }));
      setErrors((c) => ({ ...c, ...Object.fromEntries(all.filter((u) => accounts.includes(u.account) && out.includes(u.account)).map((u) => [u.account, u.error!])) }));
    }
    setOpen((m) => (m && out.includes(m.account) ? null : m));
    const n = all.filter((u) => accounts.includes(u.account)).reduce((sum, u) => sum + u.inbox, 0);
    if (known.current != null && n > known.current && !older.current) void load();
    known.current = n;
  });

  const loadMore = async () => {
    const n = seq.current;
    setMore(true);
    try {
      const p = await api.mailList(Object.keys(pages), query, pages);
      if (n !== seq.current) return;
      older.current = true;
      setPage((c) => ({ ...c, msgs: byDate([...c.msgs, ...p.messages.filter((x) => !c.msgs.some((y) => sameMail(x, y)))]), pages: p.pages }));
      setErrors(p.errors);
    } catch (e) {
      setErrors({ "": errText(e) });
    } finally {
      setMore(false);
    }
  };

  // A link to one message: from the list if it's there, else fetched.
  useEffect(() => {
    if (!message) return;
    const here = msgs.find((m) => m.id === message && accounts.includes(m.account));
    if (here) setOpen(here);
    else
      void api
        .mailOpen(accounts[0], message)
        .then((f) => {
          remember(bodyKey(f.summary), f);
          setOpen(f.summary);
        })
        .catch((e) => setErrors({ "": errText(e) }));
    onOpened();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [message]);

  const patch = (m: MessageSummary, f: Partial<MessageSummary>) => {
    setPage((p) => ({ ...p, msgs: p.msgs.map((x) => (sameMail(x, m) ? { ...x, ...f } : x)) }));
    setOpen((o) => (o && sameMail(o, m) ? { ...o, ...f } : o));
  };
  const drop = (m: MessageSummary) => {
    const i = msgs.findIndex((x) => sameMail(x, m));
    const rest = msgs.filter((x) => !sameMail(x, m));
    setPage((p) => ({ ...p, msgs: p.msgs.filter((x) => !sameMail(x, m)) }));
    setOpen(rest[Math.min(Math.max(i, 0), rest.length - 1)] ?? null);
  };
  /** Changes show at once; one the mail server refuses is put back. */
  const change = (m: MessageSummary, add: string[], remove: string[], undo: () => void, after?: Promise<void>) => {
    const send = () => api.mailModify(m.account, m.id, add, remove);
    return (after ? after.then(send) : send()).catch((e) => {
      undo();
      setErrors({ "": errText(e) });
    });
  };
  const putBack = (m: MessageSummary) => () => setPage((p) => (p.key !== key || p.msgs.some((x) => sameMail(x, m)) ? p : { ...p, msgs: byDate([...p.msgs, m]) }));
  // Only Primary mail is in the counts, and only this folder is sure to be it.
  const count = (m: MessageSummary, by: number) => folder === FOLDERS[0].value && onCount(m.account, by);
  // The mail after the open one, read ahead: just that one, forgotten with this
  // pane. Opening it uses it up, so a mail is still asked for only once.
  const ahead = useRef<{ id: string; at: number; mail?: FullMessage; asked: Promise<FullMessage | null> } | null>(null);
  const readAhead = (m: MessageSummary) => {
    const id = bodyKey(m);
    if (ahead.current?.id === id) return;
    const slot: NonNullable<typeof ahead.current> = { id, at: Date.now(), asked: api.mailAhead(m.account, m.id).catch(() => null) };
    ahead.current = slot;
    void slot.asked.then((f) => (slot.mail = f ?? undefined));
  };
  const fetchMail = async (m: MessageSummary) => {
    const slot = ahead.current;
    if (slot?.id === bodyKey(m)) {
      ahead.current = null;
      const age = Date.now() - slot.at;
      // One not here yet may be stuck on a dead connection: not waited for long.
      const late = new Promise<null>((r) => window.setTimeout(() => r(null), AHEAD_WAIT - age));
      const f = slot.mail ?? (await Promise.race([slot.asked, late]));
      // An older one may have changed: it shows, and is asked for again behind that.
      if (f && age < AHEAD_FRESH) return f;
    }
    return api.mailOpen(m.account, m.id);
  };
  // What "j" opens next.
  const after = open && msgs[msgs.findIndex((x) => sameMail(x, open)) + 1];
  // Mails being marked read right now. One marked unread meanwhile is taken out.
  const marking = useRef(new Map<string, Promise<void>>());
  const latest = useRef({ msgs, onCount });
  latest.current = { msgs, onCount };
  /** The text is on screen: the mail server is told behind it. The list and
   *  the count follow when it agrees, so where it doesn't the mail stays unread. */
  const markRead = (m: MessageSummary, f: FullMessage) => {
    const counted = folder === FOLDERS[0].value;
    const done = () => {
      const { msgs, onCount } = latest.current;
      if (counted && (msgs.find((x) => sameMail(x, m)) ?? m).unread) onCount(m.account, -1);
      patch(m, { unread: false });
    };
    if (!f.mark_read) return done();
    const id = bodyKey(m);
    const mark: Promise<void> = api
      .mailModify(m.account, m.id, [], ["UNREAD"])
      .then(() => {
        if (marking.current.get(id) === mark) done();
      })
      .catch(() => {})
      .finally(() => {
        if (marking.current.get(id) === mark) marking.current.delete(id);
      });
    marking.current.set(id, mark);
  };
  const act = {
    archive: (m: MessageSummary) => {
      drop(m);
      return change(m, [], ["INBOX"], putBack(m));
    },
    trash: (m: MessageSummary) => {
      drop(m);
      return change(m, ["TRASH"], [], putBack(m));
    },
    star: (m: MessageSummary) => {
      patch(m, { starred: !m.starred });
      return change(m, m.starred ? [] : ["STARRED"], m.starred ? ["STARRED"] : [], () => patch(m, { starred: m.starred }));
    },
    unread: (m: MessageSummary) => {
      // Sent after "read", or that could arrive last and win.
      const read = marking.current.get(bodyKey(m));
      marking.current.delete(bodyKey(m));
      patch(m, { unread: true });
      setOpen(null);
      if (!m.unread) count(m, 1);
      return change(m, ["UNREAD"], [], () => {
        patch(m, { unread: m.unread });
        if (!m.unread) count(m, -1);
      }, read);
    },
  };

  // The keyboard can move past the edge of the list: keep the open row in view.
  useEffect(() => {
    if (open) rows.current?.querySelector("[aria-current=true]")?.scrollIntoView({ block: "nearest" });
  }, [open?.account, open?.id]);

  // j / k to move, / to search, e archive, s star, u unread, # delete. Ignored while typing.
  const keys = useRef({ msgs, open, act, setOpen });
  keys.current = { msgs, open, act, setOpen };
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement;
      if (e.defaultPrevented || e.isComposing || t.closest("input, textarea, select, [contenteditable], [role=dialog]") || e.ctrlKey || e.altKey || e.metaKey) return;
      if (e.repeat && ["#", "Delete", "e", "s", "u"].includes(e.key)) return;
      const { msgs, open, act, setOpen } = keys.current;
      const i = open ? msgs.findIndex((m) => sameMail(m, open)) : -1;
      if (e.key === "j" || e.key === "ArrowDown") setOpen(msgs[Math.min(i + 1, msgs.length - 1)] ?? null);
      else if (e.key === "k" || e.key === "ArrowUp") setOpen(msgs[Math.max(i - 1, 0)] ?? null);
      else if (e.key === "/") search.current?.focus();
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

  const groups = useMemo(() => runs(msgs, (m) => mailHeading(m.date, now)), [msgs, now]);
  const errs = Object.entries(errors);
  // Still showing the last list while a new search or folder loads.
  const stale = page.key !== key;
  return (
    <>
      <section className="mail-list" aria-label="Messages">
        <div className="mail-tools">
          <div className="search">
            <Search width={15} />
            <input
              ref={search}
              className="field"
              placeholder="Search mail, e.g. from:amazon invoice"
              title="Press / to search"
              value={q}
              onChange={(e) => setQ(e.target.value)}
              onKeyDown={(e) => {
                if (e.key !== "Escape") return;
                if (q) setQ("");
                else e.currentTarget.blur();
              }}
              aria-label="Search mail"
            />
            {q && (
              <button
                className="search-clear"
                aria-label="Clear search"
                title="Clear (Esc)"
                onClick={() => {
                  setQ("");
                  search.current?.focus();
                }}
              >
                <X />
              </button>
            )}
          </div>
          <div className="row">
            <Seg label="Folder" value={folder} onChange={onFolder} options={FOLDERS} />
            <span className="grow" />
            <button className="icon-btn" aria-label="Refresh" title="Refresh" onClick={() => void load()} disabled={loading}>
              <RefreshCw className={loading ? "spin" : ""} />
            </button>
          </div>
        </div>
        {errs.map(([a, e]) => (
          <SyncNotice key={a} account={a} error={e} onSignedIn={() => void load()} />
        ))}
        <ul className={`mail-rows ${stale ? "stale" : ""}`} ref={rows} aria-busy={loading}>
          {loading && msgs.length === 0 && <MailSkeleton />}
          {!loading && msgs.length === 0 && errs.length === 0 && (
            <li className="empty">
              <p>{q ? `Nothing matches “${q}”.` : "Nothing here. Inbox zero, or close to it."}</p>
            </li>
          )}
          {groups.map((g) => (
            <li key={g.heading + g.items[0].account + g.items[0].id}>
              <h3 className="day-h">{g.heading}</h3>
              <ul>
                {g.items.map((m) => (
                  <MailRow key={m.account + m.id} m={m} on={!!open && sameMail(m, open)} bar={showAccount ? colors[m.account] : null} now={now} onOpen={setOpen} />
                ))}
              </ul>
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
          <Reader
            key={open.account + open.id}
            m={open}
            act={act}
            fetchMail={fetchMail}
            early={ahead.current?.id === bodyKey(open) ? ahead.current.mail : undefined}
            next={after || null}
            readAhead={readAhead}
            onRead={(f) => markRead(open, f)}
          />
        ) : (
          <div className="empty faint">
            <MailOpen width={28} height={28} />
            <p>Pick a message to read it here.</p>
            <ul className="keys" aria-label="Keyboard shortcuts">
              {SHORTCUTS.map(([k, what]) => (
                <li key={what}>
                  <kbd>{k}</kbd> {what}
                </li>
              ))}
            </ul>
          </div>
        )}
      </section>
    </>
  );
}

/** `bar`: its account's colour, or null when only one account is shown. */
type RowProps = { m: MessageSummary; on: boolean; bar: string | null | undefined; now: number; onOpen: (m: MessageSummary) => void };

/** Drawn again only when it would say something else: opening one mail leaves the others alone. */
const MailRow = memo(
  function MailRow({ m, on, bar, now, onOpen }: RowProps) {
    return (
      <li>
        <button className={`mail-row ${m.unread ? "unread" : ""} ${on ? "on" : ""}`} aria-current={on} onClick={() => onOpen(m)}>
          {bar !== null && <span className="acct-bar" style={{ background: bar }} title={m.account} />}
          <span className="mail-from truncate">{m.from_name || m.from}</span>
          <span className="mail-date num">{mailDate(m.date, now)}</span>
          <span className="mail-subj truncate">
            {m.starred && <Star solid className="star" aria-label="Starred" />}
            {m.has_attachment && <Paperclip className="faint clip-ic" aria-label="Has attachment" />}
            {m.subject || "(no subject)"}
          </span>
          <span className="mail-snip truncate">{m.snippet}</span>
        </button>
      </li>
    );
  },
  (a, b) => a.on === b.on && a.bar === b.bar && a.now === b.now && a.onOpen === b.onOpen && sameFields(a.m, b.m),
);

const SHORTCUTS = [
  ["J", "next"],
  ["K", "previous"],
  ["E", "archive"],
  ["S", "star"],
  ["U", "mark unread"],
  ["#", "bin"],
  ["/", "search"],
];

const sameMail = (a: MessageSummary, b: MessageSummary) => a.id === b.id && a.account === b.account;
const bodyKey = (m: MessageSummary) => `mail:${m.account}:${m.id}`;
const byDate = (list: MessageSummary[]) => list.sort((a, b) => b.date - a.date);

/** An account that couldn't be reached answers with an error and no mail: keep
 *  what this list last showed of it, and its place for "Load older mail". Not
 *  for an account that was signed out: its mail goes with the sign-in. */
function keepFailed(last: Page, next: Page, errors: Record<string, string>): Page {
  const unreached = (account: string) => account in errors && !needsSignIn(errors[account]);
  const kept = last.key === next.key ? last.msgs.filter((m) => unreached(m.account)) : [];
  if (!kept.length) return next;
  const places = Object.entries(last.pages).filter(([account]) => unreached(account));
  return { ...next, msgs: byDate([...next.msgs, ...kept]), pages: { ...next.pages, ...Object.fromEntries(places) } };
}

/** Row-shaped placeholders, so the list doesn't jump when mail arrives. */
function MailSkeleton() {
  return (
    <li className="skeleton" role="status" aria-label="Loading mail">
      {Array.from({ length: 7 }, (_, i) => (
        <div key={i} className="mail-row">
          <i style={{ width: `${38 + ((i * 17) % 25)}%` }} />
          <i style={{ width: `${62 + ((i * 23) % 30)}%` }} />
          <i style={{ width: "92%" }} />
        </div>
      ))}
    </li>
  );
}

type Actions = Record<"archive" | "trash" | "star" | "unread", (m: MessageSummary) => unknown>;

type ReaderProps = {
  m: MessageSummary;
  act: Actions;
  onRead: (f: FullMessage) => void;
  fetchMail: (m: MessageSummary) => Promise<FullMessage>;
  /** Its text, if it was read ahead. */
  early?: FullMessage;
  next: MessageSummary | null;
  readAhead: (m: MessageSummary) => void;
};

/** A mail open this long is being read, not skipped past (ms). */
const SETTLED = 500;
/** A mail read ahead this recently needn't be asked for again (ms). */
const AHEAD_FRESH = 60_000;
/** Opened while still being read ahead: asked for again if it isn't here this long after it was asked for (ms). */
const AHEAD_WAIT = 3000;

function Reader({ m, act, onRead, fetchMail, early, next, readAhead }: ReaderProps) {
  // Marking it unread closes the reader (and so may unmount it) before the
  // body arrives; the late answer must not mark it read again.
  const live = useRef(true);
  useEffect(() => {
    live.current = true;
    return () => {
      live.current = false;
    };
  }, []);
  const [first] = useState(early);
  const full = useCached<FullMessage>(bodyKey(m), async () => {
    const f = await fetchMail(m);
    if (live.current) onRead(f);
    return f;
  });
  const f = full.data ?? first;
  const ready = !!f && !full.loading;
  const nextId = next && bodyKey(next);
  useEffect(() => {
    if (!ready || !next || haveAnswer(bodyKey(next))) return;
    const t = window.setTimeout(() => readAhead(next), SETTLED);
    return () => window.clearTimeout(t);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ready, nextId]);
  return (
    <article className="msg">
      <header className="msg-head">
        <div className="msg-actions">
          <button className="btn sm" onClick={() => void act.archive(m)} title="Archive (E)">
            <Archive /> Archive
          </button>
          <button className={`icon-btn ${m.starred ? "on" : ""}`} onClick={() => void act.star(m)} aria-label={m.starred ? "Unstar" : "Star"} title="Star (S)">
            <Star solid={m.starred} className={m.starred ? "filled" : ""} />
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
            {initials(m.from_name || m.from)}
          </span>
          <div className="grow">
            <div className="truncate">
              <strong>{m.from_name || m.from}</strong> <span className="faint">{m.from_name ? address(m.from) : ""}</span>
            </div>
            <div className="faint truncate">
              to {f?.to || m.account}
              {f?.cc ? `, cc ${f.cc}` : ""}
            </div>
          </div>
          <span className="faint num">{`${dayShort(m.date)}, ${time(m.date)}`}</span>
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
      {full.error && !f && <Notice>{friendlySyncError(full.error)}</Notice>}
      {!f && !full.error && (
        <div className="empty">
          <Spinner />
        </div>
      )}
      {f && <MailBody key={f.summary.id} html={f.html} text={f.text} from={f.summary.from} />}
    </article>
  );
}

/** The address in a "Name <address>" header. */
const address = (from: string) => /<([^<>]+)>\s*$/.exec(from)?.[1] ?? from;

/** Wide emails shrink to fit, down to this; below it they'd be unreadable. */
const MIN_FIT = 0.6;

const esc = (s: string) => s.replace(/[&<>]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;" })[c]!);

/** The email renders in a sandboxed frame: no scripts, links open in the
 *  default browser, on white paper because that's what senders design for.
 *  Remote images (and other remote content) stay blocked until you ask, so
 *  senders can't tell when you opened their email. */
function MailBody({ html, text, from }: { html: string; text: string; from: string }) {
  const ref = useRef<HTMLIFrameElement>(null);
  const watch = useRef<ResizeObserver | null>(null);
  const [h, setH] = useState(120);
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
    body{padding:20px 24px;box-sizing:border-box;transform-origin:0 0}img{max-width:100%;height:auto}pre{white-space:pre-wrap;font:inherit}a{color:#0b57d0}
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
    // The body's own height, not the document's: that is never less than the
    // frame, so a short email would keep the tall frame it started with. The
    // observer follows images loading and the window changing width.
    // Newsletters are often laid out at a fixed 600-700 px: scale those down
    // instead of cutting them off.
    const fit = () => {
      const { style } = d.body;
      style.width = style.transform = d.documentElement.style.overflowY = "";
      const [room, needs] = [d.documentElement.clientWidth, d.documentElement.scrollWidth];
      if (room && needs > room + 1) {
        style.width = `${needs}px`;
        style.transform = `scale(${Math.max(MIN_FIT, room / needs)})`;
        // The page still counts the unscaled height as scrollable.
        d.documentElement.style.overflowY = "hidden";
      }
      setH(Math.max(120, Math.ceil(d.body.getBoundingClientRect().height)));
    };
    fit();
    watch.current?.disconnect();
    watch.current = new ResizeObserver(fit);
    watch.current.observe(d.documentElement);
  };
  useEffect(() => () => watch.current?.disconnect(), []);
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
