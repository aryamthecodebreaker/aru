import { Search, ShieldCheck, SquareTerminal } from "lucide-react";
import { useEffect, useState } from "react";
import { api, errText } from "../../lib/api";
import { useDebounced } from "../../lib/hooks";
import { IS_MAC } from "../../lib/platform";
import { Switch } from "../../ui/controls";
import type { ToolCtx, ToolDef } from "./types";

type Status = { shells: { name: string; path: string; on: boolean }[]; blocked: string | null };

function CommandHelper({ flash }: ToolCtx) {
  const [st, setSt] = useState<Status | null>(null);
  const [q, setQ] = useState("");
  const [tip, setTip] = useState<string | null | undefined>(undefined);
  const dq = useDebounced(q.trim(), 200);

  useEffect(() => {
    let live = true;
    api
      .tool<Status>("command-helper", "status")
      .then((s) => {
        if (live) setSt(s);
      })
      .catch((e) => {
        if (live) flash(errText(e));
      });
    return () => {
      live = false;
    };
  }, []);
  useEffect(() => {
    if (!dq) {
      setTip(undefined);
      return;
    }
    let live = true;
    api
      .tool<{ tip: string | null }>("command-helper", "lookup", { command: dq })
      .then((r) => {
        if (live) setTip(r.tip);
      })
      .catch(() => {
        if (live) setTip(null);
      });
    return () => {
      live = false;
    };
  }, [dq]);

  const on = !!st?.shells.some((x) => x.on);
  const toggle = (v: boolean) =>
    void api
      .tool<Status>("command-helper", "set", { on: v })
      .then((s) => (setSt(s), flash(v ? "Command helper is on" : "Command helper is off", "Open a new terminal window to see it")))
      .catch((e) => flash(errText(e)));
  const allow = () =>
    void api
      .tool<Status>("command-helper", "allow_scripts")
      .then(setSt)
      .catch((e) => flash(errText(e)));

  return (
    <div className="ch">
      <div className="row">
        <Switch on={on} onChange={toggle} label="Command helper" />
        <span className="grow">
          When you type a command that isn't installed, the terminal says how to get it ({IS_MAC ? "brew" : "winget"}), instead of a bare error.
        </span>
      </div>
      {st?.blocked && on && (
        <div className="row notice">
          <ShieldCheck />
          <span className="grow">{st.blocked}</span>
          <button className="btn sm" onClick={allow}>
            Allow my own scripts
          </button>
        </div>
      )}
      <pre className="ch-demo mono">
        {IS_MAC ? "% rg TODO\n\n  rg isn't installed. To get it:\n    brew install ripgrep" : "PS> rg TODO\n\n  'rg' isn't installed. To get it:\n    winget install --id BurntSushi.ripgrep.MSVC -e"}
      </pre>
      <div className="search">
        <Search width={15} />
        <input className="field mono" placeholder="Which package gives… (e.g. jq)" value={q} onChange={(e) => setQ(e.target.value)} aria-label="Look up a command" spellCheck={false} />
      </div>
      {tip !== undefined && (
        <p>
          {tip ? (
            <>
              <code className="mono">{tip}</code>{" "}
              <button className="btn ghost sm" onClick={() => void api.clipCopy(tip).then(() => flash("Copied"))}>
                Copy
              </button>
            </>
          ) : (
            <span className="muted">Aru doesn't know that one. Try {IS_MAC ? `brew search ${dq}` : `winget search ${dq}`}.</span>
          )}
        </p>
      )}
      <p className="faint">
        Aru adds a short, marked block to {st?.shells.map((x) => x.name).join(" and ") || (IS_MAC ? "~/.zshrc" : "your PowerShell profiles")}. It works with Aru closed, and switching off takes it out
        again. It never installs anything by itself.
      </p>
    </div>
  );
}

// Owner: thread "Build window and keyboard tools".
export const tool: ToolDef = {
  id: "command-helper",
  name: "Command helper",
  blurb: "Suggests how to install a command that isn't found.",
  icon: SquareTerminal,
  platforms: ["windows", "mac"],
  status: "ready",
  words: ["missing command", "command not found", "winget", "powershell", "brew", "terminal"],
  Comp: CommandHelper,
};
