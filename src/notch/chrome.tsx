// Chrome profiles: open Chrome (or a saved site) in the profile you pick,
// or Incognito. The list is read from Chrome's own files on this computer.
import { VenetianMask, X } from "lucide-react";
import { useEffect, useRef } from "react";
import { api, type ChromeProfile } from "../lib/api";
import { useAsync } from "../lib/hooks";

/** The `chrome` value on a saved link that means Incognito. */
export const INCOGNITO = "incognito";

/** Chrome's profiles; null when Chrome isn't installed, undefined while loading. */
export function useChromeProfiles(): ChromeProfile[] | null | undefined {
  const r = useAsync(() => api.chromeProfiles().catch(() => null), []);
  return r.data;
}

/** Open Chrome for a profile dir or "incognito"; url null = a new window. */
export function openInChrome(target: string, url: string | null): Promise<void> {
  return target === INCOGNITO ? api.chromeOpen(null, true, url) : api.chromeOpen(target, false, url);
}

/** "Work", "Incognito", or null when the saved profile is gone. */
export function targetName(target: string, profiles: ChromeProfile[] | null | undefined): string | null {
  if (target === INCOGNITO) return "Incognito";
  return profiles?.find((p) => p.dir === target)?.name ?? null;
}

/** A profile's picture, or its initial on Chrome's colour for it. */
export function ProfileMark({ profile, size = 24 }: { profile: ChromeProfile | typeof INCOGNITO; size?: number }) {
  const style = { width: size, height: size, fontSize: Math.round(size * 0.48) };
  if (profile === INCOGNITO) {
    return (
      <span className="pmark incog" style={style} aria-hidden>
        <VenetianMask style={{ width: size * 0.62, height: size * 0.62 }} />
      </span>
    );
  }
  if (profile.picture) return <img className="pmark" style={style} src={profile.picture} alt="" />;
  return (
    <span className="pmark" style={{ ...style, background: profile.color ?? undefined }} aria-hidden>
      {profile.name.slice(0, 1).toUpperCase()}
    </span>
  );
}

/** Pick a profile (or Incognito) to open `url` in, or a new Chrome window. */
export function ChromePicker({
  profiles,
  url,
  label,
  onPick,
  onClose,
}: {
  profiles: ChromeProfile[];
  url: string | null;
  label: string;
  onPick: (target: string) => void;
  onClose: () => void;
}) {
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    box.current?.querySelector<HTMLElement>(".chrome-choice")?.focus();
  }, [url]);
  return (
    <div
      ref={box}
      className="chrome-pick"
      role="group"
      aria-label={`Open ${label} in`}
      onKeyDown={(e) => {
        if (e.key === "Escape") {
          e.stopPropagation();
          onClose();
        }
      }}
    >
      <div className="row">
        <h3 className="bay-h grow truncate">Open {label} in</h3>
        <button className="icon-btn" aria-label="Close" onClick={onClose}>
          <X />
        </button>
      </div>
      <div className="chrome-choices">
        {profiles.map((p) => (
          <button key={p.dir} className="chrome-choice" onClick={() => onPick(p.dir)} title={p.email ?? p.name}>
            <ProfileMark profile={p} />
            <span className="chrome-choice-text">
              <span className="truncate">{p.name}</span>
              {p.email && <span className="muted truncate">{p.email}</span>}
            </span>
          </button>
        ))}
        <button className="chrome-choice" onClick={() => onPick(INCOGNITO)}>
          <ProfileMark profile={INCOGNITO} />
          <span className="chrome-choice-text">
            <span>Incognito</span>
            <span className="muted">Nothing saved</span>
          </span>
        </button>
      </div>
    </div>
  );
}
