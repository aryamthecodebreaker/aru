import { useEffect, useRef, useState, type ReactNode, type RefObject } from "react";
import { Search, X } from "../ui/icons";
import { matchingSettings, settingsOnPage, type Setting } from "./settingsSearch";

export function SettingsNav({ page, children }: { page: RefObject<HTMLDivElement | null>; children: ReactNode }) {
  const [query, setQuery] = useState("");
  const [settings, setSettings] = useState<Setting[]>([]);
  const input = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const searching = !!query.trim();
  const results = searching ? matchingSettings(settings, query) : [];

  useEffect(() => {
    const body = page.current;
    if (!searching || !body) return;
    const read = () => setSettings(settingsOnPage(body));
    read();
    const observer = new MutationObserver(read);
    observer.observe(body, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ["open", "hidden", "aria-hidden", "inert"] });
    return () => observer.disconnect();
  }, [page, searching]);

  const mark = useRef<() => void>(() => {});
  useEffect(() => () => mark.current(), []);
  const jump = (target: HTMLElement) => {
    mark.current();
    target.scrollIntoView({ block: "center" });
    const control = target.matches("button, summary") ? target : target.querySelector<HTMLElement>("button:enabled, input:enabled, select:enabled, a[href]");
    if (!control) target.tabIndex = -1;
    (control ?? target).focus({ preventScroll: true });
    target.classList.add("setting-found");
    const timer = window.setTimeout(() => target.classList.remove("setting-found"), 1800);
    mark.current = () => {
      window.clearTimeout(timer);
      target.classList.remove("setting-found");
    };
  };
  const clear = () => {
    setQuery("");
    input.current?.focus();
  };

  useEffect(() => {
    if (!query) return;
    const escape = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented || e.isComposing || document.querySelector("[role=dialog]")) return;
      e.preventDefault();
      clear();
    };
    window.addEventListener("keydown", escape);
    return () => window.removeEventListener("keydown", escape);
  }, [query]);

  return (
    <nav className="settings-nav" aria-label="Settings sections">
      <div className="search">
        <Search width={14} aria-hidden />
        <input className="field" ref={input} aria-label="Search settings" placeholder="Search" aria-controls="settings-list" value={query}
          onChange={(e) => {
            setQuery(e.target.value);
            if (list.current) list.current.scrollTop = 0;
          }}
          onKeyDown={(e) => {
            if (e.key !== "Enter" || e.nativeEvent.isComposing || !results[0]) return;
            // The jump moves the keyboard: this same Enter would then press what it found.
            e.preventDefault();
            jump(results[0].target);
          }}
        />
        {query && <button className="icon-btn" aria-label="Clear search" onClick={clear}><X /></button>}
      </div>
      <div role="status" className={searching && !results.length ? "muted setting-empty" : "sr-only"}>
        {searching && (results.length === 1 ? "1 setting found" : results.length ? `${results.length} settings found` : "No settings found")}
      </div>
      <div id="settings-list" className="settings-list" ref={list}>
        {searching ? results.map(({ name, section, target }, i) => (
          <button className="acct setting-result" key={i} onClick={() => jump(target)}>
            <span>{name}</span>
            <small>{section}</small>
          </button>
        )) : children}
      </div>
    </nav>
  );
}
