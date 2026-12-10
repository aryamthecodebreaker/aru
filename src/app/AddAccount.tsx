import { openUrl } from "@tauri-apps/plugin-opener";
import { Check, ExternalLink } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { api, errText, type MailGuess } from "../lib/api";
import { useDebounced } from "../lib/hooks";
import { Notice, Spinner } from "../ui/controls";
import { THIS_COMPUTER } from "../lib/platform";

const TWO_STEP = "https://myaccount.google.com/signinoptions/twosv";
const GCAL_SETTINGS = "https://calendar.google.com/calendar/r/settings";

/**
 * Add a mail account with an email and an app password. No Google Cloud,
 * no keys: Aru logs in over IMAP. While the password box is empty, Aru
 * watches the clipboard and fills in an app password the moment it's copied.
 */
export function AddAccount({ onAdded, onCancel, first }: { onAdded: (email: string) => void; onCancel?: () => void; first?: boolean }) {
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [picked, setPicked] = useState(false);
  const [calendar, setCalendar] = useState("");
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
      const added = await api.imapAccountAdd(email.trim(), password, host.trim() || null, port.trim() ? Number(port) : null, calendar.trim() || null);
      onAdded(added);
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

          <label>
            <span className="srow-l">Calendar link (optional)</span>
            <span className="faint srow-h">
              {gmail ? 'Google Calendar: Settings, click your calendar, then copy "Secret address in iCal format".' : "Your calendar's private iCal or webcal link, if it has one."}
              {gmail && (
                <>
                  {" "}
                  <button type="button" className="link-btn" onClick={() => void openUrl(GCAL_SETTINGS)}>
                    Open calendar settings
                  </button>
                </>
              )}
            </span>
            <input className="field mono" value={calendar} onChange={(e) => setCalendar(e.target.value)} placeholder="https://calendar.google.com/calendar/ical/…/basic.ics" spellCheck={false} />
          </label>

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

/** Add, change or remove an app-password account's calendar link. */
export function CalendarLink({ email, has, onDone }: { email: string; has: boolean; onDone: () => void }) {
  const [open, setOpen] = useState(false);
  const [url, setUrl] = useState("");
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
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
      <input className="field mono" value={url} onChange={(e) => setUrl(e.target.value)} placeholder="Secret address in iCal format" aria-label="Calendar link" spellCheck={false} autoFocus />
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
