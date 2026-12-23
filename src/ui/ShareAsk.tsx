import { api } from "../lib/api";
import { useAsync, useSettings } from "../lib/hooks";
import { SHARE_HIDE_KEY, shouldAskShare } from "../lib/share";

/** Whether to show the question now, for `calls` calls you can join. */
export function useShareAsk(calls: number): boolean {
  const { s } = useSettings();
  const info = useAsync(() => api.screensInfo(), []);
  return shouldAskShare(s[SHARE_HIDE_KEY], !!info.data?.can_hide, calls);
}

/** Asked once, beside a call you can join: should people see Aru when you
 *  share your screen? Nothing is hidden until you say so. */
export function ShareAsk() {
  const { set } = useSettings();
  return (
    <div className="share-ask" role="group" aria-label="Screen sharing">
      <span className="grow">
        Sharing your screen on a call? People can see Aru. <span className="faint">Change it any time in Settings.</span>
      </span>
      <button className="btn sm" onClick={() => void set(SHARE_HIDE_KEY, "0")}>
        Keep showing it
      </button>
      <button className="btn sm" onClick={() => void set(SHARE_HIDE_KEY, "1")}>
        Hide it
      </button>
    </div>
  );
}
