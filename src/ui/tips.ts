// Aru's own tooltips. Every `title` in the notch and the main window shows in
// one style, straight away readable, and never on top of what's next: the
// system's own tooltip is a white box on Windows, covers the row below, and on
// Linux takes the click meant for it.
//
// Plain DOM, one listener per window, so nothing re-renders. While the pointer
// is on an element its `title` is emptied (that is what stops the system's
// tooltip) and put back when the pointer leaves.
import { placeTip } from "./tip-place";

/** How long the pointer rests before a tip shows; the next one is quicker. */
const WAIT_MS = 450;
const NEXT_MS = 80;
/** A tip closed this recently means you're looking along a row of buttons. */
const WARM_MS = 600;

export function installTips() {
  let on: { el: HTMLElement; text: string; named: boolean } | null = null;
  let timer = 0;
  let gone = 0;
  let hiddenAt = 0;
  let at = { x: 0, y: 0 };

  const tip = document.createElement("div");
  tip.className = "tip";
  tip.hidden = true;
  tip.setAttribute("aria-hidden", "true");
  document.body.append(tip);

  const hide = () => {
    window.clearTimeout(timer);
    window.clearInterval(gone);
    if (!tip.hidden) hiddenAt = performance.now();
    tip.hidden = true;
  };

  const show = () => {
    if (!on?.el.isConnected) return leave();
    tip.textContent = on.text;
    tip.hidden = false;
    // The board has its own edge inside a larger see-through window.
    const inside = (on.el.closest(".shell") ?? document.documentElement).getBoundingClientRect();
    const spot = placeTip(on.el.getBoundingClientRect(), at, { width: tip.offsetWidth, height: tip.offsetHeight }, inside, on.el.dataset.tipSide === "right");
    tip.style.left = `${spot.left}px`;
    tip.style.top = `${spot.top}px`;
    // The board can fold away under a still pointer, which sends no event.
    gone = window.setInterval(() => !on?.el.isConnected && leave(), 200);
  };

  // React can change or drop the title while the pointer is on it (a button
  // that now says "Copied"): follow it.
  const changes = new MutationObserver(() => {
    if (!on) return;
    const now = on.el.getAttribute("title");
    if (now === "") return;
    if (now === null) {
      on.text = "";
      return leave();
    }
    on.text = now;
    on.el.setAttribute("title", "");
    if (!tip.hidden) {
      window.clearInterval(gone);
      show();
    }
  });

  function leave() {
    hide();
    changes.disconnect();
    if (!on) return;
    if (on.text && on.el.getAttribute("title") === "") on.el.setAttribute("title", on.text);
    if (on.named) on.el.removeAttribute("aria-label");
    on = null;
  }

  document.addEventListener("pointerover", (e) => {
    if (e.pointerType === "touch") return;
    at = { x: e.clientX, y: e.clientY };
    const el = (e.target as Element).closest?.<HTMLElement>("[title]") ?? null;
    if (el === on?.el) return;
    leave();
    const text = el?.getAttribute("title");
    if (!el || !text) return;
    // Keep the name a screen reader was getting from the title.
    const named = !el.hasAttribute("aria-label") && !el.textContent?.trim();
    on = { el, text, named };
    if (named) el.setAttribute("aria-label", text);
    el.setAttribute("title", "");
    changes.observe(el, { attributes: true, attributeFilter: ["title"] });
    timer = window.setTimeout(show, performance.now() - hiddenAt < WARM_MS ? NEXT_MS : WAIT_MS);
  });
  document.addEventListener("pointermove", (e) => (at = { x: e.clientX, y: e.clientY }), { passive: true });
  document.documentElement.addEventListener("pointerleave", leave);
  // Doing something with the element answers the question: put the tip away,
  // but keep the system's from coming up until the pointer leaves.
  for (const type of ["pointerdown", "keydown", "wheel", "scroll"]) document.addEventListener(type, hide, { capture: true, passive: true });
  window.addEventListener("blur", leave);
}
