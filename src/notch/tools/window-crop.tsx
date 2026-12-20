import { Crop } from "lucide-react";
import { act, ShortcutRow, useStatus, type KeyStatus } from "./screen-kit";
import type { ToolCtx, ToolDef } from "./types";

function CropScreen({ flash }: ToolCtx) {
  const st = useStatus<{ shortcut: KeyStatus }>("window-crop");
  return (
    <div className="sk">
      <p className="muted">
        Keep an eye on just part of a window: a video, a chat, a build log. Click the window, press the shortcut, drag over the part you want. It opens as its own small
        window that stays live. Close it like any window.
      </p>
      <div className="row">
        <button className="btn" onClick={() => void act("window-crop", "open", flash)}>
          <Crop /> Crop the window behind Aru
        </button>
      </div>
      <ShortcutRow label="Shortcut" status={st.data?.shortcut} />
      <p className="faint">The cropped view is view-only; click the original window to type in it.</p>
    </div>
  );
}

// Owner: thread "Build screen and mouse tools".
export const tool: ToolDef = {
  id: "window-crop",
  name: "Window crop",
  blurb: "Keep a live view of just part of any window.",
  icon: Crop,
  platforms: ["windows"],
  status: "ready",
  words: ["watch part of a window", "crop", "picture in picture", "pip", "thumbnail", "lock"],
  Comp: CropScreen,
};
