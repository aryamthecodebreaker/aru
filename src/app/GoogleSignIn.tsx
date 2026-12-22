import { openUrl } from "@tauri-apps/plugin-opener";
import { ArrowLeft, Check, Copy, ExternalLink } from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { api, errText } from "../lib/api";
import { Notice, Spinner } from "../ui/controls";
import { friendlyGoogleSignInError } from "../lib/syncerror";
import { stepIndex } from "../lib/step-index";

/** What Google's screen will ask for, and what Aru actually does with it,
 * shown before any setup so people know what they're agreeing to and that
 * they can stop at any point. */
export function GoogleAccessNote() {
  return (
    <details className="gaccess">
      <summary>What Aru gets, and what it does with it</summary>
      <ul className="faint">
        <li>
          <b>Gmail.</b> Google asks to allow Aru to read and change your mail. That access is broader than Aru needs: Aru reads mail, and marks it read, stars,
          archives or moves it to the Bin only when you click. It never sends email.
        </li>
        <li>
          <b>Calendar.</b> Aru reads your calendars, and adds an event only when you save one with this account picked under Save to.
        </li>
        <li>
          <b>Where it goes.</b> Straight between this computer and Google, through a key you make in your own Google Cloud project. Your key and sign-in stay in{" "}
          this computer's password store. Nobody behind Aru sees any of it.
        </li>
        <li>
          <b>Stopping.</b> Stop at any step: Aru remembers where you got to. Remove the account in Settings to disconnect, or use an app password instead
          (Other way) to skip Google Cloud altogether.
        </li>
      </ul>
    </details>
  );
}

/**
 * Gmail's main way in: "Sign in with Google" through the user's own free
 * Google Cloud app. Aru has no shared keys, so the first time it walks
 * through making one, one small step at a time, with the step most people
 * miss (adding yourself as a test user) on its own. The last step needs no
 * typing: Aru finds the key file in Downloads the moment it lands.
 */

type Step = {
  title: string;
  url?: string;
  body: (email: string) => ReactNode;
  key?: boolean;
};

const STEP_KEY = "aru.googleSetupStep";

/** A Cloud Console page opened as this Google account, so people signed in
 * to several accounts don't make the project in the wrong one. */
export function consoleFor(url: string, email: string): string {
  const e = email.trim();
  if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(e)) return url;
  return `${url}${url.includes("?") ? "&" : "?"}authuser=${encodeURIComponent(e)}`;
}

const STEPS: Step[] = [
  {
    title: "Make a free Google Cloud project",
    url: "https://console.cloud.google.com/projectcreate",
    body: () => (
      <>
        Sign in with your Google account if it asks. Type <b>Aru</b> as the project name and press <b>Create</b>. Wait a few seconds until it says the project is ready.
      </>
    ),
  },
  {
    title: "Turn on Gmail for it",
    url: "https://console.cloud.google.com/apis/library/gmail.googleapis.com",
    body: () => (
      <>
        Check that <b>Aru</b> is the project picked at the top of the page, then press <b>Enable</b>.
      </>
    ),
  },
  {
    title: "Turn on Google Calendar for it",
    url: "https://console.cloud.google.com/apis/library/calendar-json.googleapis.com",
    body: () => (
      <>
        Same again: <b>Aru</b> picked at the top, then press <b>Enable</b>.
      </>
    ),
  },
  {
    title: "Name the sign-in screen",
    url: "https://console.cloud.google.com/auth/overview",
    body: () => (
      <>
        Press <b>Get started</b>. App name: <b>Aru</b>, support email: yours. Press Next, choose <b>External</b>, press Next, type your email, press Next, tick the box to agree, then press <b>Create</b>.
      </>
    ),
  },
  {
    title: "Add yourself as a test user",
    url: "https://console.cloud.google.com/auth/audience",
    key: true,
    body: (email) => (
      <>
        Most people miss this one. Scroll to <b>Test users</b>, press <b>+ Add users</b>, type {email ? <CopyChip text={email} /> : "your Gmail address"} and press <b>Save</b>. Without it Google says "Access blocked"
        when you sign in.
      </>
    ),
  },
  {
    title: "Stop the weekly sign-outs (if Google lets you)",
    url: "https://console.cloud.google.com/auth/audience",
    body: () => (
      <>
        On the same page, press <b>Publish app</b>, then <b>Confirm</b>. Your key is only for you, so Google needs no review. If the button is greyed out (a Google bug), just press Done: everything still works, Google only asks
        you to sign in again about once a week.
      </>
    ),
  },
  {
    title: "Make Aru's key",
    url: "https://console.cloud.google.com/auth/clients/create",
    body: () => (
      <>
        Application type: <b>Desktop app</b>. Name: <b>Aru</b>. Press <b>Create</b>, then press <b>Download JSON</b> in the box that opens. Aru finds the file in your Downloads by itself.
      </>
    ),
  },
];

function CopyChip({ text }: { text: string }) {
  const [done, setDone] = useState(false);
  const timer = useRef<number | undefined>(undefined);
  useEffect(() => () => window.clearTimeout(timer.current), []);
  return (
    <button
      type="button"
      className="copy-chip mono"
      title="Copy"
      onClick={() => {
        void navigator.clipboard
          ?.writeText(text)
          .then(() => setDone(true))
          .catch(() => undefined);
        window.clearTimeout(timer.current);
        timer.current = window.setTimeout(() => setDone(false), 1500);
      }}
    >
      {text} {done ? <Check size={12} aria-hidden /> : <Copy size={12} aria-hidden />}
    </button>
  );
}

/** The step-by-step guide to make the Google key. Calls onSaved once Aru has it. */
export function GoogleKeyGuide({ email, onSaved }: { email: string; onSaved: () => void }) {
  const [n, setN] = useState(() => stepIndex(localStorage.getItem(STEP_KEY), STEPS.length));
  const [paste, setPaste] = useState(false);
  const [id, setId] = useState("");
  const [secret, setSecret] = useState("");
  const [err, setErr] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const step = STEPS[n];
  // Until the step's page has been opened, opening it is the thing to do;
  // after that, moving on is.
  const [visited, setVisited] = useState(-1);
  const last = n === STEPS.length - 1;

  useEffect(() => localStorage.setItem(STEP_KEY, String(n)), [n]);

  // The parent passes a fresh onSaved on every render; keeping it in a ref
  // stops its identity from restarting the watch interval below.
  const saved = useRef(onSaved);
  useEffect(() => {
    saved.current = onSaved;
  }, [onSaved]);

  // On the last step, watch Downloads (and the clipboard) for the key.
  useEffect(() => {
    if (!last) return;
    let live = true;
    const t = window.setInterval(() => {
      void api
        .googleClientFind()
        .then((ok) => {
          if (ok && live) {
            localStorage.removeItem(STEP_KEY);
            saved.current();
          }
        })
        .catch(() => undefined);
    }, 1500);
    return () => {
      live = false;
      window.clearInterval(t);
    };
  }, [last]);

  const save = async () => {
    setSaving(true);
    setErr(null);
    try {
      await api.googleClientSave(id.trim(), secret.trim());
      localStorage.removeItem(STEP_KEY);
      saved.current();
    } catch (x) {
      setErr(errText(x));
    } finally {
      setSaving(false);
    }
  };
  const json = id.trim().startsWith("{");

  return (
    <div className={`gsetup${step.key ? " key" : ""}`}>
      <div className="gsetup-dots" aria-hidden>
        {STEPS.map((_, i) => (
          <span key={i} className={i < n ? "done" : i === n ? "now" : ""} />
        ))}
      </div>
      <span className="faint gsetup-n">
        Step {n + 1} of {STEPS.length}
        {step.key ? " · the one people miss" : ""}
      </span>
      <span className="srow-l">{step.title}</span>
      <p className="faint srow-h">{step.body(email.trim())}</p>
      <div className="row">
        {step.url && (
          <button type="button" className={`btn sm ${visited === n ? "" : "primary"}`}
            onClick={() => {
              setVisited(n);
              void openUrl(consoleFor(step.url!, email)).catch(() => undefined);
            }}
          >
            Open this page <ExternalLink />
          </button>
        )}
        {!last && (
          <button type="button" className={`btn sm ${visited === n ? "primary" : ""}`} onClick={() => setN(n + 1)}>
            Done, next step
          </button>
        )}
        {n > 0 && (
          <button type="button" className="btn ghost sm" onClick={() => setN(n - 1)}>
            <ArrowLeft /> Back
          </button>
        )}
      </div>
      {last && (
        <>
          <span className="faint srow-h">
            <Spinner size={12} /> Waiting for the downloaded file…
          </span>
          {!paste ? (
            <button type="button" className="link-btn faint" onClick={() => setPaste(true)}>
              It didn't download? Paste the Client ID and secret instead
            </button>
          ) : (
            <div className="client-form">
              <textarea className="field mono" rows={json ? 4 : 1} value={id} onChange={(e) => setId(e.target.value)} placeholder="Client ID (…apps.googleusercontent.com)" spellCheck={false} aria-label="Client ID" />
              {!json && (
                <input
                  className="field mono"
                  type="password"
                  value={secret}
                  onChange={(e) => setSecret(e.target.value)}
                  placeholder="Client secret (GOCSPX-…)"
                  autoComplete="off"
                  spellCheck={false}
                  aria-label="Client secret"
                />
              )}
              <div className="row">
                <button type="button" className="btn sm" disabled={!id.trim() || (!json && !secret.trim()) || saving} onClick={() => void save()}>
                  {saving ? <Spinner size={14} /> : null} Save key
                </button>
              </div>
            </div>
          )}
        </>
      )}
      {err && <Notice>{err}</Notice>}
    </div>
  );
}

/**
 * Sign in with Google: the guide if there's no key yet, then one button.
 * After the browser sign-in, onAdded gets the account's address.
 */
export function GoogleSignIn({ email, onAdded }: { email: string; onAdded: (email: string) => void }) {
  const [ready, setReady] = useState<boolean | null>(null);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const live = useRef(true);
  useEffect(() => {
    live.current = true;
    return () => {
      live.current = false;
    };
  }, []);
  useEffect(() => {
    void api
      .googleClientReady()
      .then((ok) => {
        if (live.current) setReady(ok);
      })
      .catch(() => {
        if (live.current) setReady(false);
      });
  }, []);

  if (ready === null) return <Spinner />;
  if (!ready)
    return (
      <div className="add-step">
        <p className="faint srow-h">The first time, Aru needs its own free Google key. Seven short steps, about five minutes, once. Then it's one click forever.</p>
        <GoogleAccessNote />
        <GoogleKeyGuide email={email} onSaved={() => setReady(true)} />
      </div>
    );

  const go = async () => {
    setBusy(true);
    setErr(null);
    try {
      const added = await api.accountAdd(email.trim() || undefined);
      if (live.current) onAdded(added);
    } catch (e) {
      if (live.current) setErr(friendlyGoogleSignInError(errText(e)));
    } finally {
      if (live.current) setBusy(false);
    }
  };
  return (
    <div className="add-step">
      <div className="row">
        <button type="button" className="btn primary" onClick={() => void go()} disabled={busy}>
          {busy ? <Spinner /> : <GoogleG />} {busy ? "Finish signing in in your browser…" : "Sign in with Google"}
        </button>
      </div>
      <p className="faint srow-h">
        Google may say it "hasn't verified this app". That's normal for your own key: press <b>Continue</b> (or <b>Advanced</b>, then <b>Go to Aru</b>), then tick every box and press Continue again. Says "Access blocked"? You're not a test user yet: add yourself
        on the{" "}
        <button type="button" className="link-btn" onClick={() => void openUrl(consoleFor("https://console.cloud.google.com/auth/audience", email)).catch(() => undefined)}>
          Audience page <ExternalLink size={12} />
        </button>{" "}
        and try again.
      </p>
      <p className="faint srow-h">If you couldn't publish your key, Google asks you to sign in again about once a week. Aru shows a Sign in again button when it does: one click.</p>
      <GoogleAccessNote />
      {err && <Notice>{err}</Notice>}
    </div>
  );
}

function GoogleG() {
  return (
    <svg width="14" height="14" viewBox="0 0 48 48" aria-hidden>
      <path
        fill="#FFC107"
        d="M43.6 20.5H42V20H24v8h11.3C33.7 32.7 29.2 36 24 36c-6.6 0-12-5.4-12-12s5.4-12 12-12c3.1 0 5.8 1.2 7.9 3.1l5.7-5.7C34 6.1 29.3 4 24 4 12.9 4 4 12.9 4 24s8.9 20 20 20 20-8.9 20-20c0-1.3-.1-2.4-.4-3.5z"
      />
      <path fill="#FF3D00" d="M6.3 14.7l6.6 4.8C14.7 15.1 19 12 24 12c3.1 0 5.8 1.2 7.9 3.1l5.7-5.7C34 6.1 29.3 4 24 4 16.3 4 9.7 8.3 6.3 14.7z" />
      <path fill="#4CAF50" d="M24 44c5.2 0 9.9-2 13.4-5.2l-6.2-5.2C29.2 35.1 26.7 36 24 36c-5.2 0-9.6-3.3-11.3-8l-6.5 5C9.5 39.6 16.2 44 24 44z" />
      <path fill="#1976D2" d="M43.6 20.5H42V20H24v8h11.3c-.8 2.2-2.2 4.2-4.1 5.6l6.2 5.2C37 39.2 44 34 44 24c0-1.3-.1-2.4-.4-3.5z" />
    </svg>
  );
}
