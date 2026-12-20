import { Crosshair, Locate, MousePointer2, MousePointerClick, Navigation } from "lucide-react";
import { IS_MAC } from "../../lib/platform";
import { act, ShortcutRow, ToggleRow, useStatus, type KeyStatus } from "./screen-kit";
import type { ToolCtx, ToolDef } from "./types";
import { Switch } from "../../ui/controls";

type Status = {
  rings: boolean;
  cross: boolean;
  clickLock: boolean;
  windows: boolean;
  keys: { jump: KeyStatus; rings: KeyStatus; cross: KeyStatus };
};

function MouseScreen({ flash }: ToolCtx) {
  const st = useStatus<Status>("mouse-helpers");
  const d = st.data;
  const run = async (action: string, args?: unknown) => {
    await act("mouse-helpers", action, flash, args);
    void st.reload();
  };
  return (
    <div className="sk">
      <h3 className="sk-h">Find and show the pointer</h3>
      <ToggleRow setting="tool.mouse-helpers.find" label="Find my pointer">
        Tap {IS_MAC ? "Control" : "Ctrl"} twice to dim the screen around the pointer.
      </ToggleRow>
      <div className="row sk-row">
        <MousePointerClick aria-hidden />
        <span className="grow">
          <b>Click rings</b>
          <span className="muted sk-sub">A ring on every click, for screen recordings and calls.</span>
        </span>
        <Switch on={!!d?.rings} onChange={() => void run("rings")} label="Click rings" />
      </div>
      <ShortcutRow label="Click rings shortcut" status={d?.keys.rings} />
      <div className="row sk-row">
        <Crosshair aria-hidden />
        <span className="grow">
          <b>Crosshairs</b>
          <span className="muted sk-sub">Lines across the screen through the pointer.</span>
        </span>
        <Switch on={!!d?.cross} onChange={() => void run("cross")} label="Crosshairs" />
      </div>
      <ShortcutRow label="Crosshairs shortcut" status={d?.keys.cross} />

      <h3 className="sk-h">Move it further, faster</h3>
      <div className="row sk-row">
        <Navigation aria-hidden />
        <span className="grow">
          <b>Pointer jump</b>
          <span className="muted sk-sub">A small map of all your screens: click to send the pointer there.</span>
        </span>
        <button className="btn sm" onClick={() => void run("jump")}>
          Try it
        </button>
      </div>
      <ShortcutRow label="Pointer jump shortcut" status={d?.keys.jump} />
      <ToggleRow setting="tool.mouse-helpers.wrap" label="Wrap around the edges">
        Push past the left edge to come back on the right, and top to bottom.
      </ToggleRow>

      {d?.windows && (
        <>
          <h3 className="sk-h">Windows only</h3>
          <ToggleRow setting="tool.mouse-helpers.hide" label="Hide the pointer while typing">
            It comes back as soon as you move the mouse.
          </ToggleRow>
          <div className="row sk-row">
            <MousePointer2 aria-hidden />
            <span className="grow">
              <b>Click lock</b>
              <span className="muted sk-sub">Hold the button for a moment and it stays down, so you can drag without holding. Click again to let go.</span>
            </span>
            <Switch on={!!d?.clickLock} onChange={(v) => void run("click-lock", { on: v })} label="Click lock" />
          </div>
        </>
      )}
      <p className="faint">
        <Locate aria-hidden width={13} /> Click rings and crosshairs stay on until you turn them off here or with their shortcut.
      </p>
    </div>
  );
}

// Owner: thread "Build screen and mouse tools".
export const tool: ToolDef = {
  id: "mouse-helpers",
  name: "Mouse helpers",
  blurb: "Find your pointer, highlight clicks, crosshairs, hide the cursor and more.",
  icon: MousePointer2,
  platforms: ["windows", "mac"],
  status: "ready",
  words: ["locate pointer", "find my mouse", "crosshairs", "highlighter", "cursor", "click rings", "jump", "wrap", "click lock", "hide cursor"],
  Comp: MouseScreen,
};
