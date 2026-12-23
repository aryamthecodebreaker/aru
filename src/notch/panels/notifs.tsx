import { BellRing, X } from "lucide-react";
import { useEffect, useState } from "react";
import { api, errText } from "../../lib/api";
import { useNow } from "../../lib/hooks";
import { ago } from "../../lib/news";
import { NOTIF_WHY, useNotifs, type Notif } from "../../lib/notifs";
import { NotifApps } from "../../ui/NotifApps";
import { Notice, Spinner } from "../../ui/controls";

/** What's waiting in Windows' notification centre. Off until turned on. */
export function NotifsPanel() {
  const { st, err, busy, run, reload } = useNotifs();
  const [choosing, setChoosing] = useState(false);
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
        <h3>Notifications are off</h3>
        <p>See what your other apps tell you on the notch, from the apps you pick. Aru stays quiet while Do not disturb is on. What they say is never saved and never leaves this computer.</p>
        {why && <Notice>{why}</Notice>}
        {st.support !== "old" && (
          <button className="btn primary" disabled={busy} onClick={() => run(api.notifsSetOn(true))}>
            Turn on notifications
          </button>
        )}
        {err && <Notice>{err}</Notice>}
      </div>
    );

  return (
    <div className="notifs">
      <div className="row">
        <span className="faint grow">{choosing ? "Apps that may show on the notch" : st.quiet ? "Do not disturb is on, so nothing pops up. New ones wait here." : "Waiting in Windows' notification centre"}</span>
        {st.items.length > 0 && !choosing && (
          <button className="btn sm ghost" disabled={busy} onClick={() => run(api.notifsDismiss(st.items.map((i) => i.id)))}>
            Clear all
          </button>
        )}
        <button className="btn sm" aria-expanded={choosing} onClick={() => setChoosing((c) => !c)}>
          {choosing ? "Done" : "Choose apps"}
        </button>
      </div>
      {err && <Notice>{err}</Notice>}
      {choosing ? (
        <>
          <NotifApps apps={st.apps} run={run} />
          <p className="faint">New apps show until you switch them off. Windows still shows its own pop-ups: to see an app only here, turn off its banners in Windows Settings &gt; System &gt; Notifications.</p>
        </>
      ) : st.items.length ? (
        <ul className="list">
          {st.items.map((n) => (
            <Row key={n.id} n={n} when={ago(n.at, now)} onDismiss={() => run(api.notifsDismiss([n.id]))} />
          ))}
        </ul>
      ) : (
        <p className="faint">Nothing waiting.</p>
      )}
    </div>
  );
}

/** An app keeps its icon while Aru runs, so each is asked for once. */
const icons = new Map<string, Promise<string | null>>();
const iconOf = (id: string) => {
  let p = icons.get(id);
  if (!p) icons.set(id, (p = api.launcherIcon(id).catch(() => null)));
  return p;
};

function Row({ n, when, onDismiss }: { n: Notif; when: string; onDismiss: () => void }) {
  const [icon, setIcon] = useState<string | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
  useEffect(() => {
    let gone = false;
    void iconOf(n.app.id).then((i) => !gone && setIcon(i));
    return () => {
      gone = true;
    };
  }, [n.app.id]);
  return (
    <li className="notif">
      <button className="notif-open" title={`Open ${n.app.name}`} onClick={() => void api.launcherOpen(n.app.id).then(() => setFailed(null), (e) => setFailed(errText(e)))}>
        {icon ? <img src={icon} alt="" /> : <BellRing aria-hidden />}
        <span className="notif-text">
          <span className="truncate notif-title">{n.title || n.app.name}</span>
          {n.body && <span className="notif-body">{n.body}</span>}
          <span className="faint truncate">
            {n.app.name} · {when}
          </span>
        </span>
      </button>
      <button className="btn sm ghost" onClick={onDismiss} aria-label={`Dismiss ${n.title || n.app.name}`}>
        <X />
      </button>
      {failed && <p role="alert">{failed}</p>}
    </li>
  );
}
