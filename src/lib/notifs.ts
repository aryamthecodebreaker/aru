// Windows notifications, read by Rust (src-tauri/src/notifs.rs).
import { useState } from "react";
import { api, errText } from "./api";
import { useAsync, useEvent } from "./hooks";

export type Notif = { id: number; app: { id: string; name: string }; title: string; body: string; /** Unix seconds. */ at: number };
export type NotifApp = { id: string; name: string; shown: boolean };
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
  old: "This needs an up-to-date Windows 11. Older versions don't tell Aru when Do not disturb is on, and Aru won't talk over it.",
  blocked: "Windows isn't letting Aru read notifications. Allow it in Windows Settings > Privacy & security > Notifications, then turn this on.",
};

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
