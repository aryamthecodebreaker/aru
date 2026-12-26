import { Copy, Search, ShieldCheck, SquareTerminal } from "../../ui/icons";
import { useEffect, useState } from "react";
import { api } from "../../lib/api";
import { useAsync, useDebounced } from "../../lib/hooks";
import { IS_LINUX, IS_MAC } from "../../lib/platform";
import { Switch } from "../../ui/controls";
import type { ToolCtx, ToolDef } from "./types";

type Status = { shells: { name: string; path: string; on: boolean }[]; blocked: string | null; manager: string | null };

/** What installs things here: the name people know it by, and how to search it. */
const MANAGERS: Record<string, [name: string, search: string]> = {
  windows: ["winget", "winget search"],
  mac: ["brew", "brew search"],
  apt: ["apt", "apt search"],
  dnf: ["dnf", "dnf search"],
  pacman: ["pacman", "pacman -Ss"],
  zypper: ["zypper", "zypper search"],
  xbps: ["xbps", "xbps-query -Rs"],
  apk: ["apk", "apk search"],
};

const EXAMPLES = ["git", "node", "python", "ffmpeg", "jq", "rg"];

function CommandHelper({ flash, fail }: ToolCtx) {
  const [q, setQ] = useState("");
  const dq = useDebounced(q.trim(), 200);
  const status = useAsync(() => api.tool<Status>("command-helper", "status"), []);
  const lookup = useAsync(async () => {
    if (!dq) return undefined;
    return (await api.tool<{ tip: string | null }>("command-helper", "lookup", { command: dq })).tip;
  }, [dq]);
  // `fail` is rebuilt by ToolPanel on every render; depending on it would
  // re-run this effect after its own message update causes that render.
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useEffect(() => {
    if (status.error) fail(status.error);
  }, [status.error]);

  const st = status.data;
  const manager = st ? st.manager : IS_LINUX ? "apt" : IS_MAC ? "mac" : "windows";
  const [name, search] = (manager && MANAGERS[manager]) || ["", ""];
  const demo = useAsync(async () => (IS_LINUX ? (await api.tool<{ tip: string | null }>("command-helper", "lookup", { command: "rg" })).tip : null), []);
  const tip = dq ? (lookup.error ? null : lookup.data) : undefined;
  const on = !!st?.shells.some((x) => x.on);
  const toggle = (v: boolean) =>
    void api
      .tool<Status>("command-helper", "set", { on: v })
      .then((s) => (status.set(s), flash(v ? "Command helper is on" : "Command helper is off", "Open a new terminal window to see it")))
      .catch(fail);
  const allow = () =>
    void api
      .tool<Status>("command-helper", "allow_scripts")
      .then(status.set)
      .catch(fail);

  const copy = (t: string) => void api.clipCopy(t).then(() => flash("Copied", "Paste it into a terminal to install"), fail);

  return (
    <div className="ch">
      <div className="row sk-card ch-switch">
        <Switch on={on} onChange={toggle} label="Command helper" />
        <span className="grow">
          When you type a command that isn't installed, the terminal says how to get it {name && `(${name})`}, instead of a bare error.
        </span>
      </div>
      {st && !manager && <div className="notice">Aru doesn't know this system's package manager yet, so it can't help here.</div>}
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
        {IS_LINUX ? `$ rg TODO\n\n  rg isn't installed. To get it:\n    ${demo.data ?? "sudo apt install ripgrep"}` : IS_MAC ? "% rg TODO\n\n  rg isn't installed. To get it:\n    brew install ripgrep" : "PS> rg TODO\n\n  'rg' isn't installed. To get it:\n    winget install --id BurntSushi.ripgrep.MSVC -e"}
      </pre>
      <div className="search">
        <Search width={15} />
        <input className="field mono" placeholder="Which package gives… (e.g. jq)" value={q} onChange={(e) => setQ(e.target.value)} aria-label="Look up a command" spellCheck={false} onKeyDown={(e) => e.key === "Enter" && tip && copy(tip)} />
      </div>
      {!dq && (
        <div className="row">
          <span className="faint">Try</span>
          {EXAMPLES.map((c) => (
            <button key={c} className="btn ghost sm mono" onClick={() => setQ(c)}>
              {c}
            </button>
          ))}
        </div>
      )}
      {tip !== undefined && (
        <p className="row">
          {tip ? (
            <>
              <code className="mono grow ch-tip">{tip}</code>
              <button className="btn sm" onClick={() => copy(tip)} title="Copy (Enter)">
                <Copy /> Copy
              </button>
            </>
          ) : (
            <span className="muted">Aru doesn't know that one. {search && `Try ${search} ${dq}.`}</span>
          )}
        </p>
      )}
      <p className="faint">
        Aru adds a short, marked block to {st?.shells.map((x) => x.name).join(", ").replace(/, ([^,]*)$/, " and $1") || (IS_LINUX ? "your shell's start file" : IS_MAC ? "~/.zshrc" : "your PowerShell profiles")}. It works with Aru closed, and switching off takes it out
        again. It never installs anything by itself.
      </p>
    </div>
  );
}

// Owner: thread "Build window and keyboard tools".
export const tool: ToolDef = {
  id: "command-helper",
  name: "Command helper",
  blurb: "Says how to install a missing command.",
  icon: SquareTerminal,
  group: "Developer",
  platforms: ["windows", "mac", "linux"],
  status: "ready",
  words: ["missing command", "command not found", "winget", "powershell", "brew", "terminal"],
  Comp: CommandHelper,
};
