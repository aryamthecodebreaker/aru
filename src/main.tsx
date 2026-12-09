import { createRoot } from "react-dom/client";
import "./styles/base.css";

// One bundle, two windows: the notch loads `index.html?w=notch`.
const notch = new URLSearchParams(location.search).get("w") === "notch";
const root = createRoot(document.getElementById("root")!);

if (notch) {
  document.documentElement.classList.add("notch");
  void Promise.all([import("./notch/Notch"), import("./styles/notch.css"), import("./styles/panels.css")]).then(([m]) => root.render(<m.NotchApp />));
} else {
  void Promise.all([import("./app/App"), import("./styles/panels.css"), import("./styles/main.css")]).then(([m]) => root.render(<m.App />));
}
