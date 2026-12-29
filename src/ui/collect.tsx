import { collectState, PAUSE_MS } from "../lib/collect";
import { FEATURES_KEY, offSet, TRACKERS, withSwitch } from "../lib/features";
import { useNow, useSettings } from "../lib/hooks";
import { Seg } from "./controls";

/** On / Pause 15 min / Off for a background collector. The setting is
 * enforced in the background loop itself, so it holds even while this panel
 * and the main window are closed. The same work also has a switch under
 * Features: off there is off here, and On here turns that on too. */
export function CollectControl({ what, modeKey, pauseKey, bare }: { what: string; modeKey: string; pauseKey: string; bare?: boolean }) {
  const { s, set } = useSettings();
  const now = useNow(15_000);
  const st = collectState(s[modeKey], s[pauseKey], now);
  const tracker = TRACKERS.find((t) => t.mode === modeKey)?.id ?? "";
  const switchedOff = offSet(s[FEATURES_KEY]).has(tracker);
  const value = switchedOff ? "off" : st.kind;
  const choose = async (v: "on" | "paused" | "off") => {
    if (v === "paused") {
      // In this order nothing is collected in between, or if the second save fails.
      await set(pauseKey, String(Date.now() + PAUSE_MS));
      await set(modeKey, "on");
    } else if (v === "off") {
      await set(modeKey, "off");
      await set(pauseKey, "");
    } else {
      await set(pauseKey, "");
      await set(modeKey, v);
    }
    if (v !== "off" && switchedOff) await set(FEATURES_KEY, withSwitch(s[FEATURES_KEY], tracker, true));
  };
  const time = st.kind === "paused" ? new Date(st.until).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" }) : "";
  return (
    <div className="row collect">
      {!bare && <span className="muted">{what}</span>}
      <Seg
        label={what}
        value={value}
        onChange={(v) => void choose(v)}
        options={[
          { value: "on", label: "On" },
          { value: "paused", label: value === "paused" ? `Paused till ${time}` : "Pause 15 min" },
          { value: "off", label: "Off" },
        ]}
      />
    </div>
  );
}
