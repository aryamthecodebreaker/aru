import { Crosshair, Expand, EyeOff, Locate, LocateFixed, Lock, MousePointer2, MousePointerClick, Navigation, type IconType } from "../../ui/icons";
import type { ReactNode } from "react";
import { useSettings } from "../../lib/hooks";
import { IS_MAC } from "../../lib/platform";
import { act, ShortcutRow, useStatus, type KeyStatus } from "./screen-kit";
import type { ToolCtx, ToolDef } from "./types";
import { Switch } from "../../ui/controls";

type Status = {
  clickLock: boolean;
  windows: boolean;
  manyScreens: boolean;
  keys: { jump: KeyStatus; rings: KeyStatus; cross: KeyStatus };
};

/** One helper: what it is, its switch or button, and its shortcut if it has one. */
function Helper({ icon: Icon, name, children, on, onChange, action, status }: { icon: IconType; name: string; children: ReactNode; on?: boolean; onChange?: (v: boolean) => void; action?: ReactNode; status?: KeyStatus }) {
  return (
    <div className={`sk-card ${on ? "on" : ""}`}>
      <div className="row sk-row">
        <Icon aria-hidden />
        <span className="grow">
          <b>{name}</b>
          <span className="muted sk-sub">{children}</span>
        </span>
        {action}
        {onChange && <Switch on={!!on} onChange={onChange} label={name} />}
      </div>
      <ShortcutRow label="Shortcut" status={status} />
    </div>
  );
}

function MouseScreen({ fail }: ToolCtx) {
  const st = useStatus<Status>("mouse-helpers");
  const { s, set } = useSettings();
  const d = st.data;
  const run = async (action: string, args?: unknown) => {
    await act("mouse-helpers", action, fail, args);
    void st.reload();
  };
  const saved = (id: string) => ({
    on: s[`tool.mouse-helpers.${id}`] === "1",
    onChange: (v: boolean) => void set(`tool.mouse-helpers.${id}`, v ? "1" : "0").catch(fail),
  });
  const finds = saved("find").on;
  const ctrl = IS_MAC ? "Control" : "Ctrl";
  const tryIt = (action: string) => (
    <button className="btn ghost sm" onClick={() => void run(action)}>
      Try it
    </button>
  );
  return (
    <div className="sk">
      <div className="sk-cols">
        <Helper icon={Locate} name="Find my pointer" {...saved("find")} action={tryIt("spotlight")}>
          Lost it? Tap {ctrl} twice: everything but the pointer goes dark for a moment.
        </Helper>
        <Helper
          icon={LocateFixed}
          name="Ring follows the pointer"
          on={finds && saved("follow").on}
          onChange={(v) => {
            // It starts from Find my pointer, so that has to be on too.
            if (v && !finds) saved("find").onChange(true);
            saved("follow").onChange(v);
          }}
          action={tryIt("follow")}
        >
          An orange ring stays on the pointer. Tap {ctrl} twice, then Shift. Shift, Esc or {ctrl} twice ends it.
        </Helper>
        <Helper icon={Expand} name="Wrap around the edges" {...saved("wrap")}>
          Push the pointer off the left edge and it comes back on the right.
        </Helper>
        <Helper icon={MousePointerClick} name="Click rings" {...saved("rings")} status={d?.keys.rings}>
          A small orange ring shows wherever you click, so people watching a recording or call can follow.
        </Helper>
        <Helper icon={Crosshair} name="Crosshairs" {...saved("cross")} status={d?.keys.cross}>
          Orange lines across the whole screen that meet at the pointer.
        </Helper>
        {d?.manyScreens && (
          <Helper icon={Navigation} name="Pointer jump" action={tryIt("jump")} status={d.keys.jump}>
            A small map of all your screens: click a spot and the pointer lands there.
          </Helper>
        )}
        {d?.windows && (
          <>
            <Helper icon={Lock} name="Click lock" on={d.clickLock} onChange={(v) => void run("click-lock", { on: v })}>
              Hold the button a moment and it stays down for dragging. Click again to let go.
            </Helper>
            <Helper icon={EyeOff} name="Hide while typing" {...saved("hide")}>
              The pointer comes back as soon as you move it.
            </Helper>
          </>
        )}
      </div>
    </div>
  );
}

// Owner: thread "Build screen and mouse tools".
export const tool: ToolDef = {
  id: "mouse-helpers",
  name: "Mouse helpers",
  blurb: "Find the pointer, show clicks.",
  icon: MousePointer2,
  group: "Keys",
  platforms: ["windows", "mac", "linux"],
  linuxNeeds: "screen",
  status: "ready",
  words: ["locate pointer", "find my mouse", "follow", "ring", "highlight pointer", "crosshairs", "highlighter", "cursor", "click rings", "jump", "wrap", "click lock", "hide cursor"],
  Comp: MouseScreen,
};
