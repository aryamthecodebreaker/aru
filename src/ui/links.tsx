import { openUrl } from "@tauri-apps/plugin-opener";
import { Check, Copy } from "lucide-react";
import { useState } from "react";
import { api } from "../lib/api";
import { splitLinks } from "../lib/links";

/** Text with its URLs clickable (open in the browser). Right-click a link
 *  and the browser menu offers to copy it too. */
export function Linked({ text }: { text: string }) {
  return (
    <>
      {splitLinks(text).map((p, i) =>
        p.url ? (
          <a
            key={i}
            href={p.url}
            className="link"
            title={`Open ${p.url}`}
            onClick={(e) => {
              e.preventDefault();
              e.stopPropagation();
              void openUrl(p.url!);
            }}
          >
            {p.text}
          </a>
        ) : (
          <span key={i}>{p.text}</span>
        ),
      )}
    </>
  );
}

/** A small button that copies `url` and shows a tick for a moment. */
export function CopyLink({ url, label = "Copy link" }: { url: string; label?: string }) {
  const [done, setDone] = useState(false);
  return (
    <button
      className="icon-btn"
      aria-label={label}
      title={done ? "Copied" : label}
      onClick={async (e) => {
        e.stopPropagation();
        try {
          await api.clipCopy(url).catch(() => navigator.clipboard.writeText(url));
          setDone(true);
          window.setTimeout(() => setDone(false), 1500);
        } catch {
          /* clipboard refused: nothing to do */
        }
      }}
    >
      {done ? <Check width={15} /> : <Copy width={15} />}
    </button>
  );
}
