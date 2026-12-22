import { Crop } from "lucide-react";
import { act, StartCard, useStatus, type KeyStatus } from "./screen-kit";
import type { ToolCtx, ToolDef } from "./types";

function CropScreen({ fail }: ToolCtx) {
  const st = useStatus<{ shortcut: KeyStatus }>("window-crop");
  return (
    <div className="sk">
      <StartCard
        status={st.data?.shortcut}
        button={
          <button className="btn primary" onClick={() => void act("window-crop", "open", fail)}>
            <Crop /> Crop the window behind Aru
          </button>
        }
      >
        Keep an eye on just part of a window: a video, a chat, a build log.
      </StartCard>
      <ol className="sk-steps">
        <li>
          <b>Click the window</b> you want to watch.
        </li>
        <li>
          <b>Start the crop</b> with the button or the shortcut.
        </li>
        <li>
          <b>Drag over the part</b> to keep. It stays live in its own small window.
        </li>
      </ol>
      <p className="faint">The small window is for looking only: click the original to type in it. Close it like any window.</p>
    </div>
  );
}

// Owner: thread "Build screen and mouse tools".
export const tool: ToolDef = {
  id: "window-crop",
  name: "Window crop",
  blurb: "Keep a live view of just part of any window.",
  icon: Crop,
  group: "Windows",
  platforms: ["windows"],
  status: "ready",
  words: ["watch part of a window", "crop", "picture in picture", "pip", "thumbnail", "lock"],
  Comp: CropScreen,
};
