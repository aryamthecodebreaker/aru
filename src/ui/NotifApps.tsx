import { Check } from "lucide-react";
import { api } from "../lib/api";
import type { NotifApp, NotifState } from "../lib/notifs";

/** Which apps' notifications Aru shows. */
export function NotifApps({ apps, run }: { apps: NotifApp[]; run: (p: Promise<NotifState>) => void }) {
  if (!apps.length) return <p className="faint">Apps are listed here once they send something.</p>;
  return (
    <div className="chips">
      {apps.map((a) => (
        <button key={a.id} className={`chip ${a.shown ? "on" : ""}`} aria-pressed={a.shown} onClick={() => run(api.notifsSetApp(a.id, !a.shown))}>
          {a.shown && <Check aria-hidden />}
          {a.name}
        </button>
      ))}
    </div>
  );
}
