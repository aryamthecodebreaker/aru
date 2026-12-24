import { Check } from "lucide-react";
import { api } from "../lib/api";
import type { NotifApp, NotifState } from "../lib/notifs";
import { AppIcon } from "./AppIcon";

/** Which apps' notifications Aru shows. */
export function NotifApps({ apps, run }: { apps: NotifApp[]; run: (p: Promise<NotifState>) => void }) {
  if (!apps.length) return <p className="faint">No apps yet. Each one appears here after it sends its first notification.</p>;
  const chips = (list: NotifApp[]) => (
    <div className="chips">
      {list.map((a) => (
        <button key={a.id} className={`chip ${a.shown ? "on" : ""}`} aria-pressed={a.shown} onClick={() => run(api.notifsSetApp(a.id, !a.shown))}>
          {!a.system && <AppIcon id={a.id} name={a.name} />}
          {a.name}
          {a.shown && <Check aria-hidden />}
        </button>
      ))}
    </div>
  );
  const own = apps.filter((a) => !a.system);
  const windows = apps.filter((a) => a.system);
  return (
    <div className="notif-apps">
      {own.length > 0 && chips(own)}
      {windows.length > 0 && (
        <>
          <span className="faint">From Windows itself, such as battery and storage tips. Hidden unless you click one.</span>
          {chips(windows)}
        </>
      )}
    </div>
  );
}
