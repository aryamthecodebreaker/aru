import { createRoot } from "react-dom/client";
import "./styles/base.css";
import "./styles/fonts.css";
import { api } from "./lib/api";
import { startLook } from "./ui/look";
import { installTips } from "./ui/tips";

// One bundle, two windows: the notch loads `index.html?w=notch`.
const which = new URLSearchParams(location.search).get("w");
const notch = which === "notch";
const looked = startLook();
const root = createRoot(document.getElementById("root")!);

if (which !== "overlay") installTips();
if (which === "overlay") {
  // See-through window over a screen for the screen and mouse tools.
  document.documentElement.classList.add("overlay");
  void Promise.all([import("./overlay/Overlay"), import("./overlay/overlay.css"), looked]).then(([m]) => root.render(<m.Overlay />));
} else if (notch) {
  document.documentElement.classList.add("notch");
  void Promise.all([import("./notch/Notch"), import("./styles/notch.css"), import("./styles/panels.css"), import("./notch/typing"), looked]).then(([m, , , t]) => {
    t.installTyping();
    root.render(<m.NotchApp />);
    // Two frames on, the pill is on the screen: Rust notes how long that took.
    requestAnimationFrame(() => requestAnimationFrame(() => void api.notchDrawn().catch(() => {})));
  });
} else {
  document.documentElement.classList.add("main");
  void Promise.all([import("./app/App"), import("./styles/panels.css"), import("./styles/main.css"), looked]).then(([m]) => root.render(<m.App />));
}
