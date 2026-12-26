import { BellRing, EyeOff, X } from "../../ui/icons";
import { useState } from "react";
import { api } from "../../lib/api";
import { useNow } from "../../lib/hooks";
import { ago } from "../../lib/news";
import { byApp, NOTIF_TWICE, NOTIF_WHY, useNotifs, type Notif, type NotifState } from "../../lib/notifs";
import { AppIcon } from "../../ui/AppIcon";
import { NotifApps } from "../../ui/NotifApps";
import { Notice, Spinner } from "../../ui/controls";

/** What's waiting in Windows' notification centre. Off until turned on. */
export function NotifsPanel() {
  const { st, err, busy, run, reload } = useNotifs();
  const [choosing, setChoosing] = useState(false);
  const [hidden, setHidden] = useState<Notif["app"] | null>(null);
  const now = useNow(30_000) / 1000;

  if (!st)
    return err ? (
      <Notice>
        {err}{" "}
        <button className="btn sm" onClick={() => void reload()}>
          Retry
        </button>
      </Notice>
    ) : (
      <Spinner />
    );

  const why = NOTIF_WHY[st.support];
  if (!st.on || why)
    return (
      <div className="empty">
        <BellRing width={28} height={28} className="faint" />
        <h3>See messages from your other apps here</h3>
        <p>When an app like WhatsApp or Discord sends you a notification, Windows shows it in the corner of your screen. Turn this on to see it on the notch too, and to read the ones you missed here.</p>
        {why ? (
          <Notice>{why}</Notice>
        ) : (
          <p className="faint">You pick which apps show, and it stays quiet while Do not disturb is on. Your messages stay on this computer.</p>
        )}
        {st.support !== "old" && (
          <button className="btn primary" disabled={busy} onClick={() => run(api.notifsSetOn(true))}>
            {why ? "Try again" : "Turn on"}
          </button>
        )}
        {err && <Notice>{err}</Notice>}
      </div>
    );

  return (
    <div className="notifs">
      <div className="row">
        <span className="faint grow">{choosing ? "Click an app to show or hide its notifications" : st.quiet ? "Do not disturb is on in Windows, so nothing pops up. New ones are still listed here." : st.items.length ? "Click one to open its app" : ""}</span>
        {st.items.length > 0 && !choosing && (
          <button className="btn sm ghost" disabled={busy} onClick={() => run(api.notifsDismiss(st.items.map((i) => i.id)))}>
            Clear all
          </button>
        )}
        <button className="btn sm" aria-expanded={choosing} onClick={() => {
            setHidden(null);
            setChoosing((c) => !c);
          }}>
          {choosing ? "Done" : "Choose apps"}
        </button>
      </div>
      {err && <Notice>{err}</Notice>}
      {hidden && !choosing && (
        <Notice>
          {hidden.name} won't show here any more.{" "}
          <button
            className="btn sm"
            onClick={() => {
              run(api.notifsSetApp(hidden.id, true));
              setHidden(null);
            }}
          >
            Undo
          </button>
        </Notice>
      )}
      {choosing ? (
        <>
          <NotifApps apps={st.apps} run={run} />
          <p className="faint">{NOTIF_TWICE}</p>
          <div className="row">
            <button
              className="btn sm"
              disabled={busy}
              onClick={() => {
                setChoosing(false);
                run(api.notifsSetOn(false));
              }}
            >
              Turn off app notifications
            </button>
          </div>
        </>
      ) : st.items.length ? (
        byApp(st.items).map((g) => (
          <Group
            key={g.app.id}
            app={g.app}
            items={g.items}
            now={now}
            opens={!st.apps.some((a) => a.id === g.app.id && a.system)}
            run={run}
            onHide={() => {
              setHidden(g.app);
              run(api.notifsSetApp(g.app.id, false));
            }}
          />
        ))
      ) : (
        <p className="faint">Nothing new. The next time an app sends you a notification, it pops up on the notch and is listed here.</p>
      )}
    </div>
  );
}

/** An app with a lot to say shows its newest few first. */
const FEW = 3;

type GroupProps = { app: Notif["app"]; items: Notif[]; now: number; /** Windows' own notices have no app to open. */ opens: boolean; run: (p: Promise<NotifState>) => void; onHide: () => void };

function Group({ app, items, now, opens, run, onHide }: GroupProps) {
  const [all, setAll] = useState(false);
  const [failed, setFailed] = useState(false);
  // As in Windows: opening one takes it off the list.
  const open = (n: Notif) =>
    void api.launcherOpen(app.id).then(
      () => run(api.notifsDismiss([n.id])),
      () => setFailed(true),
    );
  const shown = all ? items : items.slice(0, FEW);
  return (
    <section className="notif-group" aria-label={app.name}>
      <header>
        <AppIcon id={app.id} name={app.name} />
        <b className="truncate">{app.name}</b>
        {items.length > 1 && <span className="notif-count">{items.length}</span>}
        <span className="grow" />
        <button className="btn sm ghost" onClick={onHide} title={`Stop showing ${app.name} on the notch`}>
          <EyeOff /> Hide app
        </button>
        {items.length > 1 && (
          <button className="btn sm ghost" onClick={() => run(api.notifsDismiss(items.map((i) => i.id)))} aria-label={`Clear ${app.name}`}>
            Clear
          </button>
        )}
      </header>
      {failed && <p role="alert">Aru couldn't open {app.name}. Open it from the Start menu.</p>}
      <ul>
        {shown.map((n) => (
          <li key={n.id} className="notif">
            <button className="notif-open" disabled={!opens} title={opens ? `Open ${app.name}` : undefined} onClick={() => open(n)}>
              <span className="notif-title truncate">{n.title || "New notification"}</span>
              <span className="faint notif-when">{ago(n.at, now)}</span>
              {n.body && <span className="notif-body">{n.body}</span>}
            </button>
            <button className="btn sm ghost" onClick={() => run(api.notifsDismiss([n.id]))} aria-label={`Dismiss ${n.title || app.name}`}>
              <X />
            </button>
          </li>
        ))}
      </ul>
      {items.length > FEW && (
        <button className="btn sm ghost notif-more" onClick={() => setAll(!all)}>
          {all ? "Show fewer" : `Show ${items.length - FEW} more`}
        </button>
      )}
    </section>
  );
}
