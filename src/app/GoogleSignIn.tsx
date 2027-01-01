import { openUrl } from "@tauri-apps/plugin-opener";
import { ArrowLeft, Check, Copy, ExternalLink } from "../ui/icons";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { api, errText } from "../lib/api";
import { Notice, Spinner } from "../ui/controls";
import { GoogleG } from "../ui/GoogleG";
import { SIGN_IN_CANCELLED, useCameBack } from "../lib/signin";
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
          <b>Where it goes.</b> Straight between this computer and Google, through a free key that belongs to you, made on Google's own page. Your key and sign-in stay in{" "}
          this computer's password store. Nobody behind Aru sees any of it.
        </li>
        <li>
          <b>Stopping.</b> Stop at any step: nothing is connected until you allow it. Remove the account in Settings to disconnect, or use an app password instead
          (Other way) to skip Google sign-in altogether.
        </li>
      </ul>
    </details>
  );
}

/**
 * The long way to a Google key, for accounts Google's one-page setup (below)
 * doesn't work for: one small step at a time, with the step most people miss
 * (adding yourself as a test user) on its own. This key works for every
 * account added as a test user.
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
        Application type: <b>Desktop app</b>. Name: <b>Aru</b>. Press <b>Create</b>, then press <b>Download JSON</b> in the box that opens. Aru finds the file in your Downloads and asks if it's yours.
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

/** The Client ID and secret by hand, for when the file didn't download. */
function PasteKey({ shared = false, onSaved }: { shared?: boolean; onSaved: () => void }) {
  const [id, setId] = useState("");
  const [secret, setSecret] = useState("");
  const [err, setErr] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const save = async () => {
    setSaving(true);
    setErr(null);
    try {
      await api.googleClientSave(id.trim(), secret.trim(), shared);
      onSaved();
    } catch (x) {
      setErr(errText(x));
    } finally {
      setSaving(false);
    }
  };
  const json = id.trim().startsWith("{");
  return (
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
      {err && <Notice>{err}</Notice>}
    </div>
  );
}

/** The step-by-step guide to make the Google key. Calls onSaved once Aru has it. */
export function GoogleKeyGuide({ email, onSaved }: { email: string; onSaved: () => void }) {
  const [n, setN] = useState(() => stepIndex(localStorage.getItem(STEP_KEY), STEPS.length));
  const [paste, setPaste] = useState(false);
  const step = STEPS[n];
  // Until the step's page has been opened, opening it is the thing to do;
  // after that, moving on is.
  const [visited, setVisited] = useState(-1);
  const last = n === STEPS.length - 1;

  useEffect(() => localStorage.setItem(STEP_KEY, String(n)), [n]);

  const done = () => {
    localStorage.removeItem(STEP_KEY);
    onSaved();
  };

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
          <WatchForKey shared onSaved={done} />
          {!paste ? (
            <button type="button" className="link-btn faint" onClick={() => setPaste(true)}>
              It didn't download? Paste the Client ID and secret instead
            </button>
          ) : (
            <PasteKey shared onSaved={done} />
          )}
        </>
      )}
    </div>
  );
}

/** Google's one-page setup, filled in for a desktop app with Gmail and Calendar
 * turned on ("ws"; the full API names are refused there). The key it makes
 * works only for the Google account that made it, so Google needs no test
 * users and shows no "hasn't verified this app" page. */
export const QUICK_SETUP = "https://console.cloud.google.com/auth/overview/personal?apis=ws&clientType=desktop";

/**
 * Sign in with Google, one button. An account whose key exists goes straight
 * to Google's sign-in page. The first time, the same button opens Google's
 * one-page setup, and Aru goes on once the key lands in Downloads and they say it's theirs.
 * After the browser sign-in, onAdded gets the account's address.
 */
export function GoogleSignIn({ email, start, onAdded }: { email: string; /** The button was already pressed somewhere else (the notch, Settings). */ start?: boolean; onAdded: (email: string) => void }) {
  const hint = /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email.trim()) ? email.trim() : undefined;
  const [ready, setReady] = useState<boolean | null>(null);
  // Google's setup page is open: waiting for the key.
  const [making, setMaking] = useState(false);
  const [long, setLong] = useState(false);
  const [paste, setPaste] = useState(false);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  // Signed in, but Gmail or Calendar is still off in Google's settings.
  const [off, setOff] = useState<{ who: string; url: string } | null>(null);
  const live = useRef(true);
  // Only the latest try may change the screen: an abandoned one still ends
  // by itself, minutes later.
  const attempt = useRef(0);
  const lastFresh = useRef(false);
  const pressed = useRef(false);
  const back = useCameBack(busy);
  useEffect(() => {
    live.current = true;
    return () => {
      live.current = false;
    };
  }, []);

  const finish = async (who: string, mine: number) => {
    const url = await api.googleApisOff(who).catch(() => null);
    if (!live.current || attempt.current !== mine) return;
    if (url) setOff({ who, url });
    else onAdded(who);
  };
  const go = async (fresh = false) => {
    lastFresh.current = fresh;
    let mine = ++attempt.current;
    setBusy(true);
    setErr(null);
    try {
      const who = await api.accountAdd(hint, fresh);
      // Whichever of Google's pages was finished, that's the one that counts.
      if (attempt.current !== mine) mine = ++attempt.current;
      setMaking(false);
      await finish(who, mine);
    } catch (e) {
      if (live.current && attempt.current === mine && errText(e) !== SIGN_IN_CANCELLED) setErr(friendlyGoogleSignInError(errText(e)));
    } finally {
      if (live.current && attempt.current === mine) setBusy(false);
    }
  };
  const again = () => void go(lastFresh.current);
  const cancel = () => {
    attempt.current++;
    setBusy(false);
    setMaking(false);
    setPaste(false);
    setErr(null);
    void api.accountAddCancel().catch(() => undefined);
  };
  const openSetup = () => void openUrl(consoleFor(QUICK_SETUP, email)).catch(() => undefined);
  const makeKey = () => {
    attempt.current++;
    setBusy(false);
    setErr(null);
    setPaste(false);
    setMaking(true);
    openSetup();
  };
  const gotKey = () => {
    setMaking(false);
    setLong(false);
    setReady(true);
    void go(true);
  };

  useEffect(() => {
    let mine = true;
    void api
      .googleClientReady(hint)
      .catch(() => false)
      .then((ok) => {
        if (!mine) return;
        setReady(ok);
        if (!start || pressed.current) return;
        pressed.current = true;
        if (ok) void go();
        else makeKey();
      });
    return () => {
      mine = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [hint]);

  if (off) return <TurnOnApis who={off.who} url={off.url} onDone={() => onAdded(off.who)} />;
  if (long)
    return (
      <div className="add-step">
        <GoogleKeyGuide email={email} onSaved={gotKey} />
        <button type="button" className="link-btn faint" onClick={() => setLong(false)}>
          Back to the quick way
        </button>
      </div>
    );
  if (making)
    return (
      <div className="gsetup" role="group" aria-label="Set up Google sign-in">
        <span className="srow-l">In the Google page that just opened:</span>
        <ol className="add-steps">
          <li>
            Tick <b>I agree</b> and press <b>Continue</b>. Everything else is filled in.
          </li>
          <li>
            Press <b>Download JSON</b>. Aru spots the file and asks if it's yours.
          </li>
          <li>
            Pick the same Google account, tick every box and press <b>Continue</b>. That's it.
          </li>
        </ol>
        <WatchForKey shared={false} onSaved={gotKey} />
        <span className="faint srow-h">You only do this once per Google account. After that, signing in is one click.</span>
        <div className="row">
          <button type="button" className="btn sm" onClick={openSetup}>
            Open the page again <ExternalLink />
          </button>
          <button type="button" className="btn ghost sm" onClick={() => setPaste(!paste)} aria-expanded={paste}>
            Paste the key instead
          </button>
          <button type="button" className="btn ghost sm" onClick={() => setLong(true)}>
            Page not working?
          </button>
          <button type="button" className="btn ghost sm" onClick={cancel}>
            Cancel
          </button>
        </div>
        {paste && <PasteKey onSaved={gotKey} />}
      </div>
    );

  return (
    <div className="add-step">
      <div className="row">
        <button type="button" className="btn primary gbtn" onClick={() => (busy ? again() : ready ? void go() : makeKey())} disabled={(busy && !back) || ready === null}>
          {busy && !back ? <Spinner /> : <GoogleG />} {busy && !back ? "Finish signing in in your browser…" : "Sign in with Google"}
        </button>
        {busy && !back && (
          <button type="button" className="btn" onClick={again}>
            Open the page again <ExternalLink />
          </button>
        )}
        {busy && (
          <button type="button" className="btn ghost" onClick={cancel}>
            Cancel
          </button>
        )}
      </div>
      {busy && back && (
        <p className="srow-h" role="status">
          Not signed in yet. Closed Google's page? Press the button again. If it's still open, you can finish there.
        </p>
      )}
      {ready ? (
        <p className="faint srow-h">
          On Google's page, tick every box and press Continue. Google shows an error?{" "}
          <button type="button" className="link-btn" onClick={makeKey}>
            Set this account up again
          </button>
        </p>
      ) : (
        <p className="faint srow-h">Mail, calendar and money. The first time takes about a minute; after that it's one click.</p>
      )}
      <GoogleAccessNote />
      {err && <Notice>{err}</Notice>}
    </div>
  );
}

/** Waits for the key: the file in Downloads, or its text on the clipboard. It
 * may be there from someone else, so it's used only once they say so. */
function WatchForKey({ shared, onSaved }: { shared: boolean; onSaved: () => void }) {
  const [found, setFound] = useState<{ id: string; file: string | null } | null>(null);
  const [not, setNot] = useState<string[]>([]);
  const [err, setErr] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  useEffect(() => {
    if (found) return;
    let live = true;
    let asking = false;
    const t = window.setInterval(() => {
      if (asking) return;
      asking = true;
      void api
        .googleClientFind(not)
        .then((key) => live && key && setFound(key))
        .catch(() => undefined)
        .finally(() => (asking = false));
    }, 1500);
    return () => {
      live = false;
      window.clearInterval(t);
    };
  }, [found, not]);
  if (!found)
    return (
      <>
        <span className="faint srow-h" role="status">
          <Spinner size={12} /> Waiting for the download…
        </span>
        {err && <Notice>{err}</Notice>}
      </>
    );
  const use = async () => {
    setSaving(true);
    setErr(null);
    try {
      await api.googleClientUse(found.id, not, shared);
      onSaved();
    } catch (e) {
      setErr(errText(e));
      setFound(null);
    } finally {
      setSaving(false);
    }
  };
  return (
    <div className="add-step" role="group" aria-label="Use this key?">
      <span className="srow-l" role="status">{found.file ? "Found a Google key in Downloads. Did you just make it?" : "Found a Google key you copied. Did you just make it?"}</span>
      <p className="faint srow-h mono">{found.file ?? found.id}</p>
      <div className="row">
        <button type="button" className="btn primary sm" disabled={saving} onClick={() => void use()}>
          {saving && <Spinner size={14} />} Yes, use it
        </button>
        <button
          type="button"
          className="btn sm"
          disabled={saving}
          onClick={() => {
            setNot([...not, found.id]);
            setFound(null);
          }}
        >
          No, wait for mine
        </button>
      </div>
    </div>
  );
}

/** Google's setup page can leave Gmail or Calendar off. One press fixes it. */
function TurnOnApis({ who, url, onDone }: { who: string; url: string; onDone: () => void }) {
  const [checking, setChecking] = useState(false);
  const [still, setStill] = useState(false);
  const check = async () => {
    setChecking(true);
    const more = await api.googleApisOff(who).catch(() => null);
    setChecking(false);
    if (more) setStill(true);
    else onDone();
  };
  return (
    <div className="gsetup last" role="group" aria-label="Turn on Gmail and Calendar">
      <span className="srow-l">You're signed in. One last press</span>
      <p className="faint srow-h">
        Google still has Gmail and Calendar switched off for your key. Open the page, press <b>Next</b> and then <b>Enable</b>.
      </p>
      <div className="row">
        <button type="button" className="btn primary sm" onClick={() => void openUrl(url).catch(() => undefined)}>
          Turn them on <ExternalLink />
        </button>
        <button type="button" className="btn sm" onClick={() => void check()} disabled={checking}>
          {checking && <Spinner size={14} />} Done
        </button>
        {still && (
          <button type="button" className="btn ghost sm" onClick={onDone}>
            Finish anyway
          </button>
        )}
      </div>
      {still && <span className="faint srow-h">Google says they're still off. It can take a minute or two after you press Enable; mail shows up by itself once they're on.</span>}
    </div>
  );
}
