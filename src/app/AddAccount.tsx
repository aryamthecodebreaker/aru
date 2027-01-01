import { openUrl } from "@tauri-apps/plugin-opener";
import { Check, ExternalLink } from "../ui/icons";
import { useEffect, useRef, useState } from "react";
import { api, errText, type MailGuess } from "../lib/api";
import { useDebounced } from "../lib/hooks";
import { Notice, Spinner } from "../ui/controls";
import { THIS_COMPUTER } from "../lib/platform";
import { GoogleSignIn } from "./GoogleSignIn";
import { SIGN_IN_CANCELLED } from "../lib/signin";

const TWO_STEP = "https://myaccount.google.com/signinoptions/twosv";
const APP_PASSWORDS = "https://myaccount.google.com/apppasswords";

/** Google pages opened for this exact account, so the right one shows up
 * when several are signed in to the browser. */
export function googleFor(url: string, email: string): string {
  const e = email.trim();
  return /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(e) ? `${url}?authuser=${encodeURIComponent(e)}` : url;
}

/** Gmail addresses are known before the server lookup answers. */
export function isGmailAddress(email: string): boolean {
  return /@(gmail|googlemail)\.com\s*$/i.test(email);
}

/** A Google app password is 16 letters, shown as four groups of four. */
export function looksLikeGoogleAppPassword(pw: string): boolean {
  const s = pw.replace(/[\s\u200B-\u200F\u2060-\u2064\uFEFF\u00AD"'“”‘’]/g, "");
  return /^[a-z]{16}$/i.test(s);
}
const GCAL_SETTINGS = "https://calendar.google.com/calendar/r/settings";
const ICLOUD_CAL = "https://www.icloud.com/calendar/";

/** Straight to this account's own calendar in Google Calendar settings, where
 * "Secret address in iCal format" lives. Google names a calendar's settings
 * page by the base64 of its id, which for the main calendar is the address. */
export function gcalSettingsFor(email: string): string {
  const e = email.trim();
  let id = "";
  try {
    // base64url: a "/" or "+" from plain base64 would break the path.
    id = btoa(unescape(encodeURIComponent(e))).replace(/=+$/, "").replace(/\+/g, "-").replace(/\//g, "_");
  } catch {
    return GCAL_SETTINGS;
  }
  return `${GCAL_SETTINGS}/calendar/${id}?authuser=${encodeURIComponent(e)}`;
}

/**
 * Add a mail account with an email and an app password. No Google Cloud,
 * no keys: Aru logs in over IMAP. While the password box is empty, Aru
 * watches the clipboard and fills in an app password the moment it's copied.
 */
export function AddAccount({
  onAdded,
  onConnected,
  onCancel,
  first,
  google: start,
}: {
  /** After mail and the calendar step (added or skipped). */
  onAdded: (email: string) => void;
  /** As soon as mail connects, before the calendar step. */
  onConnected?: (email: string) => void;
  onCancel?: () => void;
  first?: boolean;
  /** "Sign in with Google" was already pressed: go straight on. */
  google?: boolean;
}) {
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [picked, setPicked] = useState(false);
  const [added, setAdded] = useState<string | null>(null);
  const [host, setHost] = useState("");
  const [port, setPort] = useState("");
  const [guess, setGuess] = useState<MailGuess | null>(null);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const typed = useDebounced(email.trim(), 300);
  // The address the lookup has finished for.
  const [lookedUp, setLookedUp] = useState("");
  const emailOk = /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(typed);

  useEffect(() => {
    if (!emailOk) return setGuess(null);
    let live = true;
    void api
      .mailGuess(typed)
      .then((g) => live && setGuess(g))
      .catch(() => live && setGuess(null))
      .finally(() => live && setLookedUp(typed));
    return () => {
      live = false;
    };
  }, [typed, emailOk]);

  // Gmail is known from the address alone, so its help shows at once
  // instead of waiting for the server lookup.
  const gmail = (guess?.gmail ?? false) || isGmailAddress(email);
  const workspace = gmail && !isGmailAddress(email);
  // Gmail's main way in is Sign in with Google; the app password is the
  // other way, one click away.
  const [way, setWay] = useState<"google" | "password">("google");
  const google = gmail && way === "google";
  // Nothing typed yet: the Google button comes first, the address box second.
  const blank = !email.trim();
  // One thing at a time: the password steps depend on whose address it is.
  const ask = emailOk && !google;
  // Pick the app password up from the clipboard as soon as it's copied.
  // Keep watching after a picked-up password was refused, so copying the
  // right one next replaces it and connects.
  // One already there when this step opens or the address changes was copied
  // for another account: only a fresh copy counts. Pasting it still works.
  const stale = useRef<{ email: string; pw: string | null } | null>(null);
  useEffect(() => {
    stale.current = null;
    if (!ask) return;
    let live = true;
    const seen = (pw: string | null) => live && (stale.current = { email: typed, pw });
    void api.clipboardAppPassword().then(seen, () => seen(null));
    return () => {
      live = false;
    };
  }, [ask, typed]);
  /** The address a password was picked up for: it connects by itself only there. */
  const pickedFor = useRef("");
  const watching = ask && !busy && (!password || (picked && !!err));
  useEffect(() => {
    if (!watching) return;
    // An answer that arrives after you typed or moved on is dropped.
    let live = true;
    const t = window.setInterval(() => {
      if (stale.current?.email !== typed) return;
      void api
        .clipboardAppPassword()
        .then((pw) => {
          if (live && pw && pw !== password && stale.current?.email === typed && pw !== stale.current.pw) {
            pickedFor.current = typed;
            setPassword(pw);
            setPicked(true);
          }
        })
        .catch(() => undefined);
    }, 1000);
    return () => {
      live = false;
      window.clearInterval(t);
    };
  }, [watching, password, typed]);

  const [opened, setOpened] = useState<string | null>(null);
  useEffect(() => setOpened(null), [typed]);
  const open = (url: string) => {
    setOpened(url);
    void openUrl(url).catch(() => undefined);
  };
  const normalPassword = gmail && password.trim().length > 0 && !looksLikeGoogleAppPassword(password);
  const unsupported = guess?.unsupported ?? null;
  const submit = async () => {
    if (busy) return;
    setBusy(true);
    setErr(null);
    try {
      const who = await api.imapAccountAdd(email.trim(), password, host.trim() || null, port.trim() ? Number(port) : null, null);
      // Mail works now. Calendar is one copy away: ask for it next.
      onConnected?.(who);
      setAdded(who);
    } catch (e) {
      setErr(errText(e) === SIGN_IN_CANCELLED ? null : errText(e));
    } finally {
      setBusy(false);
    }
  };

  // A password picked up from the clipboard connects by itself: copying it
  // is the last thing the user has to do. Only once per password, so an
  // error stays on screen instead of retrying in a loop.
  const autoTried = useRef("");
  const pwRef = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (!picked || !password || !emailOk || unsupported || busy || google || autoTried.current === password) return;
    // Not before the lookup: the provider may not take app passwords at all.
    if (email.trim() !== typed || lookedUp !== typed || pickedFor.current !== typed) return;
    autoTried.current = password;
    void submit();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [picked, password, emailOk, unsupported, typed, email, lookedUp, busy, google]);

  if (added) return <CalendarStep email={added} gmail={gmail} provider={guess?.provider ?? null} onDone={() => onAdded(added)} />;

  return (
    <form
      className="client-form add-account"
      onSubmit={(e) => {
        e.preventDefault();
        // Enter after the address goes on to the password.
        if (ask && !password.trim()) pwRef.current?.focus();
        else if (ask) void submit();
      }}
    >
      {first && <p className="muted">Mail, calendar and money come from your email. Everything stays on {THIS_COMPUTER}.</p>}
      {/* One place in the tree for both, so typing an address doesn't restart it. */}
      {(blank || google) && (
        <GoogleSignIn
          email={email}
          start={start}
          onAdded={(who) => {
            onConnected?.(who);
            onAdded(who);
          }}
        />
      )}
      {blank && <span className="or faint">or</span>}
      <label>
        <span className="srow-l">{blank ? "Any other email" : "Email"}</span>
        <input className="field" type="email" value={email} onChange={(e) => setEmail(e.target.value)} placeholder="you@icloud.com, you@yahoo.com…" autoComplete="email" spellCheck={false} autoFocus={!start} />
      </label>

      {unsupported && <Notice>{unsupported}</Notice>}

      {google && (
        <>
          <div className="row">
            <button type="button" className="link-btn faint" onClick={() => setWay("password")}>
              Other way: use a Gmail app password instead
            </button>
            {onCancel && (
              <button type="button" className="btn ghost sm" onClick={onCancel}>
                Cancel
              </button>
            )}
          </div>
        </>
      )}

      {!unsupported && ask && (
        <>
          {gmail && (
            <button type="button" className="link-btn faint" onClick={() => setWay("google")}>
              Back to Sign in with Google (easier)
            </button>
          )}
          <div className="add-step">
            <span className="srow-l">App password</span>
            {gmail ? (
              <GmailSteps email={email} workspace={workspace} open={open} />
            ) : (
              <>
                <p className="faint srow-h">
                  {guess?.provider
                    ? `${guess.provider} wants an app password for apps like Aru. Make one, copy it, and Aru fills it in and connects.`
                    : "Most mail services want an app password for apps like Aru. Make one in your account's security settings and copy it."}
                </p>
                <div className="row">
                  {guess?.app_password_url && (
                    <button type="button" className="btn sm" onClick={() => open(guess.app_password_url!)}>
                      Get an app password <ExternalLink />
                    </button>
                  )}
                  {emailOk && !guess?.app_password_url && !guess?.provider && (
                    <button type="button" className="btn ghost sm" onClick={() => open(googleFor(APP_PASSWORDS, email))}>
                      Is this a Google account? Get a Google app password <ExternalLink />
                    </button>
                  )}
                </div>
              </>
            )}
            {opened && (
              <span className="faint srow-h add-opened">
                Opened in your browser. Nothing opened? Go to <span className="mono">{opened.replace(/^https:\/\//, "").replace(/\?.*$/, "")}</span>
              </span>
            )}
            <input
              ref={pwRef}
              className="field mono"
              type="password"
              value={password}
              onChange={(e) => {
                setPassword(e.target.value);
                setPicked(false);
              }}
              placeholder={gmail ? "abcd efgh ijkl mnop" : "App password"}
              autoComplete="off"
              spellCheck={false}
              aria-label="App password"
            />
            {picked && (
              <span className="faint srow-h">
                <Check size={12} aria-hidden /> Picked up from your clipboard
                {busy ? ", connecting…" : ""}
              </span>
            )}
            {normalPassword && !picked && (
              <span className="faint srow-h add-warn">That doesn't look like an app password. Google's are 16 letters, like abcd efgh ijkl mnop. Your normal Gmail password won't work here.</span>
            )}
          </div>

          <details className="add-advanced">
            <summary className="faint">Mail server</summary>
            <div className="row">
              <input className="field mono grow" value={host} onChange={(e) => setHost(e.target.value)} placeholder={guess?.host ?? "imap.example.com"} aria-label="IMAP server" spellCheck={false} />
              <input className="field mono port" value={port} onChange={(e) => setPort(e.target.value.replace(/\D/g, ""))} placeholder={String(guess?.port ?? 993)} aria-label="IMAP port" inputMode="numeric" />
            </div>
          </details>
        </>
      )}

      {err && !google && <Notice>{err}</Notice>}
      {!google && (ask || onCancel) && (
        <div className="row">
          {ask && <button className="btn primary" disabled={!emailOk || !password.trim() || busy || !!unsupported}>
            {busy ? <Spinner /> : null} {busy ? "Checking…" : "Connect"}
          </button>}
          {onCancel && (
            <button type="button" className="btn ghost" onClick={onCancel}>
              Cancel
            </button>
          )}
        </div>
      )}
    </form>
  );
}

/**
 * Gmail's app password in three plain steps. Google hides "App passwords"
 * from its menus, so Aru links straight to it, and says what to do when
 * Google answers "The setting you are looking for is not available".
 */
function GmailSteps({ email, workspace, open }: { email: string; workspace: boolean; open: (url: string) => void }) {
  return (
    <>
      <ol className="add-steps faint">
        <li>
          Turn on 2-Step Verification for this Google account (a phone number or Google Authenticator, not only a security key).{" "}
          <button type="button" className="link-btn" onClick={() => open(googleFor(TWO_STEP, email))}>
            Open 2-Step Verification <ExternalLink size={12} />
          </button>
        </li>
        <li>Press Get an app password below, type Aru as the name, press Create, then copy the 16 letters.</li>
        <li>Aru fills it in below and connects by itself.</li>
      </ol>
      <div className="row">
        <button type="button" className="btn sm" onClick={() => open(googleFor(APP_PASSWORDS, email))}>
          Get an app password <ExternalLink />
        </button>
      </div>
      <p className="faint srow-h">
        Google says "The setting you are looking for is not available"? 2-Step Verification is still off, or only uses a security key: do step 1 first.
        {workspace
          ? " This is a work or school Google account, so your admin may have switched app passwords off. Ask them, or use a personal Gmail."
          : " With Advanced Protection on, Google doesn't allow app passwords at all."}
      </p>
    </>
  );
}

/**
 * Right after mail connects: the calendar. Aru can't reach calendars with an
 * app password, so it asks for the private iCal link, opens the exact page
 * that has it, and fills it in the moment it's copied.
 */
export function CalendarStep({
  email,
  gmail,
  provider,
  onDone,
  fresh = true,
  autoOpen = false,
}: {
  email: string;
  gmail: boolean;
  provider: string | null;
  onDone: () => void;
  /** Mail was just connected (the setup flow), rather than enabling later. */
  fresh?: boolean;
  /** Open the page with the calendar link straight away (one-click Enable). */
  autoOpen?: boolean;
}) {
  const [url, setUrl] = useState("");
  const [picked, setPicked] = useState(false);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const tried = useRef("");
  const icloud = /icloud/i.test(provider ?? "") || /@(icloud|me|mac)\.com$/i.test(email);
  const opened = useRef(false);
  useEffect(() => {
    if (!autoOpen || opened.current) return;
    opened.current = true;
    if (gmail) void openUrl(gcalSettingsFor(email));
    else if (icloud) void openUrl(ICLOUD_CAL);
  }, [autoOpen, gmail, icloud, email]);

  const save = async (value: string) => {
    if (busy) return;
    setBusy(true);
    setErr(null);
    try {
      await api.accountSetCalendar(email, value.trim());
      onDone();
    } catch (e) {
      setErr(errText(e));
    } finally {
      setBusy(false);
    }
  };

  // Watch the clipboard for the link, and save it as soon as it's copied.
  // A link already there when this step opens (say, another account's) is
  // ignored: only a fresh copy counts. Pasting it by hand still works.
  const primed = useRef(false);
  useEffect(() => {
    void api
      .clipboardCalendarLink()
      .then((link) => {
        if (link) tried.current = link;
      })
      .catch(() => undefined)
      .finally(() => (primed.current = true));
  }, []);
  useEffect(() => {
    if (url) return;
    let live = true;
    const t = window.setInterval(() => {
      if (!primed.current) return;
      void api
        .clipboardCalendarLink()
        .then((link) => {
          if (live && link && tried.current !== link) {
            tried.current = link;
            setUrl(link);
            setPicked(true);
            void save(link);
          }
        })
        .catch(() => undefined);
    }, 1000);
    return () => {
      live = false;
      window.clearInterval(t);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [url]);

  return (
    <form
      className="client-form add-account"
      onSubmit={(e) => {
        e.preventDefault();
        void save(url);
      }}
    >
      {fresh && (
        <p className="add-done">
          <Check size={14} aria-hidden /> {email} is connected. Your mail is on its way.
        </p>
      )}
      <div className="add-step">
        <span className="srow-l">{fresh ? "Now your calendar" : `Calendar for ${email}`}</span>
        <p className="faint srow-h">
          {gmail
            ? 'In the page that opens, scroll to "Integrate calendar" and copy "Secret address in iCal format". Aru fills it in and connects.'
            : icloud
              ? "On iCloud.com, open Calendar, click the share icon next to your calendar, tick Public Calendar and copy the link. Aru fills it in and connects."
              : "Copy your calendar's private iCal (.ics) or webcal link from its settings. Aru fills it in and connects."}
        </p>
        <div className="row">
          {gmail && (
            <button type="button" className="btn sm" onClick={() => void openUrl(gcalSettingsFor(email))}>
              Open my calendar settings <ExternalLink />
            </button>
          )}
          {icloud && (
            <button type="button" className="btn sm" onClick={() => void openUrl(ICLOUD_CAL)}>
              Open iCloud Calendar <ExternalLink />
            </button>
          )}
        </div>
        <input
          className="field mono"
          value={url}
          onChange={(e) => {
            setUrl(e.target.value);
            setPicked(false);
          }}
          placeholder={gmail ? "https://calendar.google.com/calendar/ical/…/basic.ics" : "https://… .ics or webcal://…"}
          aria-label="Calendar link"
          spellCheck={false}
        />
        {picked && (
          <span className="faint srow-h">
            <Check size={12} aria-hidden /> Picked up from your clipboard
            {busy ? ", connecting…" : ""}
          </span>
        )}
      </div>
      {err && <Notice>{err}</Notice>}
      <div className="row">
        <button className="btn primary" disabled={!url.trim() || busy}>
          {busy ? <Spinner /> : null} {busy ? "Checking…" : "Add calendar"}
        </button>
        <button type="button" className="btn ghost" onClick={onDone} disabled={busy}>
          {fresh ? "Skip for now" : "Cancel"}
        </button>
      </div>
    </form>
  );
}

/** Add, change or remove an app-password account's calendar link. */
export function CalendarLink({ email, has, onDone }: { email: string; has: boolean; onDone: () => void }) {
  const [open, setOpen] = useState(false);
  const [url, setUrl] = useState("");
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const [gmail, setGmail] = useState(false);
  const tried = useRef("");
  // While open: know whether it's Google (for the settings shortcut), and
  // save a calendar link the moment it's copied, like the setup screen does.
  useEffect(() => {
    if (!open) return;
    let live = true;
    void api
      .mailGuess(email)
      .then((g) => live && setGmail(g.gmail))
      .catch(() => undefined);
    // As on the setup screen: a link already on the clipboard when this
    // opens may belong to another account, so only a fresh copy is saved.
    let primed = false;
    void api
      .clipboardCalendarLink()
      .then((link) => {
        if (link) tried.current = link;
      })
      .catch(() => undefined)
      .finally(() => (primed = true));
    const t = window.setInterval(() => {
      if (!primed) return;
      void api
        .clipboardCalendarLink()
        .then((link) => {
          if (live && link && tried.current !== link) {
            tried.current = link;
            setUrl(link);
            void save(link);
          }
        })
        .catch(() => undefined);
    }, 1000);
    return () => {
      live = false;
      window.clearInterval(t);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, email]);
  if (!open)
    return (
      <button className="btn ghost sm" onClick={() => setOpen(true)}>
        {has ? "Change calendar link" : "Add calendar link"}
      </button>
    );
  const save = async (value: string) => {
    setBusy(true);
    setErr(null);
    try {
      await api.accountSetCalendar(email, value);
      setOpen(false);
      setUrl("");
      onDone();
    } catch (e) {
      setErr(errText(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <form
      className="cal-link"
      onSubmit={(e) => {
        e.preventDefault();
        void save(url.trim());
      }}
    >
      {gmail && (
        <button type="button" className="btn sm" onClick={() => void openUrl(gcalSettingsFor(email))}>
          Open my calendar settings <ExternalLink />
        </button>
      )}
      <input className="field mono" value={url} onChange={(e) => setUrl(e.target.value)} placeholder="Paste or copy the iCal link: Aru picks it up" aria-label="Calendar link" spellCheck={false} autoFocus />
      <button className="btn primary sm" disabled={!url.trim() || busy}>
        {busy ? <Spinner size={14} /> : null} Save
      </button>
      {has && (
        <button type="button" className="btn ghost sm" onClick={() => void save("")} disabled={busy}>
          Remove link
        </button>
      )}
      <button type="button" className="btn ghost sm" onClick={() => setOpen(false)}>
        Cancel
      </button>
      {err && <Notice>{err}</Notice>}
    </form>
  );
}
