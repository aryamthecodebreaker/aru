// Windows notifications, read by Rust (src-tauri/src/notifs.rs).
import { useState } from "react";
import { api, errText } from "./api";
import { useAsync, useEvent } from "./hooks";

export type Notif = { id: number; app: { id: string; name: string }; title: string; body: string; /** Unix seconds. */ at: number };
export type NotifApp = { id: string; name: string; shown: boolean; /** Windows itself, not an app: hidden until asked for. */ system: boolean };
export type NotifState = {
  support: "ok" | "old" | "blocked";
  on: boolean;
  /** Do not disturb is on: nothing pops up. */
  quiet: boolean;
  items: Notif[];
  apps: NotifApp[];
};

export const NOTIF_TEXT_KEY = "notifs.text";

/** Why it can't be turned on, in plain words. */
export const NOTIF_WHY: Record<NotifState["support"], string | null> = {
  ok: null,
  old: "This only works on an up-to-date Windows 11, so it can't be turned on here yet. To look for updates, open Windows Settings > Windows Update.",
  blocked: "Windows is blocking this. Open Windows Settings > Privacy & security > Notifications, let apps read your notifications, then try again.",
};

export const NOTIF_TWICE =
  "Seeing everything twice? Windows still shows its own pop-ups in the corner. To stop them for one app, open Windows Settings > System > Notifications, click the app and turn off its banners. It still shows on the notch.";

/** One group per app, the app with the newest one first. */
export function byApp(items: Notif[]): { app: Notif["app"]; items: Notif[] }[] {
  const groups = new Map<string, { app: Notif["app"]; items: Notif[] }>();
  for (const n of items) {
    const g = groups.get(n.app.id);
    if (g) g.items.push(n);
    else groups.set(n.app.id, { app: n.app, items: [n] });
  }
  return [...groups.values()];
}

/** The state, kept current, and a way to run a command that changes it. */
export function useNotifs() {
  const res = useAsync(() => api.notifs(), []);
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEvent("notifs:changed", () => void res.reload());
  const run = (p: Promise<NotifState>) => {
    setBusy(true);
    setErr(null);
    void p
      .then(res.set)
      .catch((e) => setErr(errText(e)))
      .finally(() => setBusy(false));
  };
  return { st: res.data, err: err ?? res.error, busy, run, reload: res.reload };
}
