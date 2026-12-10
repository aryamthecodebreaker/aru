import { openUrl } from "@tauri-apps/plugin-opener";
import { Check, ExternalLink } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { api, errText, type MailGuess } from "../lib/api";
import { useDebounced } from "../lib/hooks";
import { Notice, Spinner } from "../ui/controls";
import { THIS_COMPUTER } from "../lib/platform";

const TWO_STEP = "https://myaccount.google.com/signinoptions/twosv";
const GCAL_SETTINGS = "https://calendar.google.com/calendar/r/settings";
const ICLOUD_CAL = "https://www.icloud.com/calendar/";

/** Straight to this account's own calendar in Google Calendar settings, where
 * "Secret address in iCal format" lives. Google names a calendar's settings
 * page by the base64 of its id, which for the main calendar is the address. */
export function gcalSettingsFor(email: string): string {
  const e = email.trim();
  let id = "";
  try {
    id = btoa(unescape(encodeURIComponent(e))).replace(/=+$/, "");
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
}: {
  /** After mail and the calendar step (added or skipped). */
  onAdded: (email: string) => void;
  /** As soon as mail connects, before the calendar step. */
  onConnected?: (email: string) => void;
  onCancel?: () => void;
  first?: boolean;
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
  const emailOk = /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(typed);

  useEffect(() => {
    if (!emailOk) return setGuess(null);
    let live = true;
    void api
      .mailGuess(typed)
      .then((g) => live && setGuess(g))
      .catch(() => live && setGuess(null));
    return () => {
      live = false;
    };
  }, [typed, emailOk]);

  // Pick the app password up from the clipboard as soon as it's copied.
  useEffect(() => {
    if (password) return;
    const t = window.setInterval(() => {
      void api
        .clipboardAppPassword()
        .then((pw) => {
          if (pw) {
            setPassword(pw);
            setPicked(true);
          }
        })
        .catch(() => undefined);
    }, 1000);
    return () => window.clearInterval(t);
  }, [password]);

  const gmail = guess?.gmail ?? false;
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
      setErr(errText(e));
    } finally {
      setBusy(false);
    }
  };

  // A password picked up from the clipboard connects by itself: copying it
  // is the last thing the user has to do. Only once per password, so an
  // error stays on screen instead of retrying in a loop.
  const autoTried = useRef("");
  useEffect(() => {
    if (!picked || !password || !emailOk || unsupported || busy || autoTried.current === password) return;
    if (email.trim() !== typed) return;
    autoTried.current = password;
    void submit();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [picked, password, emailOk, unsupported, typed, email]);

  if (added) return <CalendarStep email={added} gmail={gmail} provider={guess?.provider ?? null} onDone={() => onAdded(added)} />;

  return (
    <form
      className="client-form add-account"
      onSubmit={(e) => {
        e.preventDefault();
        void submit();
      }}
    >
      {first && <p className="muted">Mail, calendar and money come from your email. Everything stays on {THIS_COMPUTER}.</p>}
      <label>
        <span className="srow-l">Email</span>
        <input className="field" type="email" value={email} onChange={(e) => setEmail(e.target.value)} placeholder="you@gmail.com" autoComplete="email" spellCheck={false} autoFocus />
      </label>

      {unsupported && <Notice>{unsupported}</Notice>}

      {!unsupported && (
        <>
          <div className="add-step">
            <span className="srow-l">App password</span>
            <p className="faint srow-h">
              {gmail
                ? "Gmail doesn't let apps use your normal password. Make an app password: name it Aru, press Create, then copy the 16 letters. Aru fills them in and connects."
                : guess?.provider
                  ? `${guess.provider} wants an app password for apps like Aru. Make one, copy it, and Aru fills it in and connects.`
                  : "Most mail services want an app password for apps like Aru. Make one in your account's security settings and copy it."}
            </p>
            <div className="row">
              {guess?.app_password_url && (
                <button type="button" className="btn sm" onClick={() => void openUrl(guess.app_password_url!)}>
                  Get an app password <ExternalLink />
                </button>
              )}
              {gmail && (
                <button type="button" className="btn ghost sm" onClick={() => void openUrl(TWO_STEP)}>
                  No app password option? Turn on 2-Step Verification <ExternalLink />
                </button>
              )}
            </div>
            <input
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

      {err && <Notice>{err}</Notice>}
      <div className="row">
        <button className="btn primary" disabled={!emailOk || !password.trim() || busy || !!unsupported}>
          {busy ? <Spinner /> : null} {busy ? "Checking…" : "Connect"}
        </button>
        {onCancel && (
          <button type="button" className="btn ghost" onClick={onCancel}>
            Cancel
          </button>
        )}
      </div>
    </form>
  );
}

/**
 * Right after mail connects: the calendar. Aru can't reach calendars with an
 * app password, so it asks for the private iCal link, opens the exact page
 * that has it, and fills it in the moment it's copied.
 */
export function CalendarStep({ email, gmail, provider, onDone }: { email: string; gmail: boolean; provider: string | null; onDone: () => void }) {
  const [url, setUrl] = useState("");
  const [picked, setPicked] = useState(false);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const tried = useRef("");
  const icloud = /icloud/i.test(provider ?? "") || /@(icloud|me|mac)\.com$/i.test(email);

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

  // Watch the clipboard for the link, and save it as soon as it shows up.
  useEffect(() => {
    if (url) return;
    const t = window.setInterval(() => {
      void api
        .clipboardCalendarLink()
        .then((link) => {
          if (link && tried.current !== link) {
            tried.current = link;
            setUrl(link);
            setPicked(true);
            void save(link);
          }
        })
        .catch(() => undefined);
    }, 1000);
    return () => window.clearInterval(t);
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
      <p className="add-done">
        <Check size={14} aria-hidden /> {email} is connected. Your mail is on its way.
      </p>
      <div className="add-step">
        <span className="srow-l">Now your calendar</span>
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
            <Check size={12} aria-hidden /> Picked up from your clipboard{busy ? ", connecting…" : ""}
          </span>
        )}
      </div>
      {err && <Notice>{err}</Notice>}
      <div className="row">
        <button className="btn primary" disabled={!url.trim() || busy}>
          {busy ? <Spinner /> : null} {busy ? "Checking…" : "Add calendar"}
        </button>
        <button type="button" className="btn ghost" onClick={onDone} disabled={busy}>
          Skip for now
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
    const t = window.setInterval(() => {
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
