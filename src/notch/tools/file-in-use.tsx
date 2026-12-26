import { FileLock, FolderOpen, RefreshCw, ShieldCheck, X, XCircle } from "../../ui/icons";
import { useEffect, useRef, useState } from "react";
import { api } from "../../lib/api";
import { useAsync } from "../../lib/hooks";
import { FILE_MANAGER, IS_LINUX, IS_MAC } from "../../lib/platform";
import { Notice, Spinner } from "../../ui/controls";
import { createSession } from "../../lib/store";
import { baseName, errText, ft, PathPicker, PickArea } from "./files/shared";
import type { ToolCtx, ToolDef } from "./types";

// Owner: thread "Build file tools". Native side: src-tauri/src/tools/file_in_use.rs.

type Holder = { pid: number; name: string; exe: string | null; files: string[]; can_end: boolean };
type Report = { holders: Holder[]; checked: number; truncated: boolean };

const usePaths = createSession<string[]>([]);

function FileInUse({ flash }: ToolCtx) {
  const [paths, setPaths] = usePaths();
  const [err, setErr] = useState<string | null>(null);
  const [confirm, setConfirm] = useState<number | null>(null);
  const mounted = useRef(true);
  const pathsRef = useRef(paths);
  pathsRef.current = paths;
  const retry = useRef<number | undefined>(undefined);
  const check = useAsync(
    () => (paths.length ? ft<Report>("file-in-use", "find", { paths }) : Promise.resolve(null)),
    [paths]
  );
  useEffect(() => setErr(null), [paths]);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      window.clearTimeout(retry.current);
    };
  }, []);

  const end = async (h: Holder) => {
    setConfirm(null);
    try {
      await ft<number>("file-in-use", "end", { pids: [h.pid] });
      if (!mounted.current) return;
      setErr(null);
      flash(`Ended ${h.name}`);
      // Give it a moment to let go.
      window.clearTimeout(retry.current);
      retry.current = window.setTimeout(() => {
        if (pathsRef.current.length) void check.reload();
      }, 700);
    } catch (e) {
      if (mounted.current) setErr(errText(e));
    }
  };

  const rep = paths.length ? (check.data ?? null) : null;
  const busy = paths.length > 0 && check.loading;
  const shownErr = err ?? (check.loading ? null : check.error);
  return (
    <div className="ft">
      <PathPicker paths={paths} onChange={setPaths} label="Pick files" />
      {paths.length > 0 && (
        <div className="row ft-chips">
          {paths.slice(0, 6).map((p) => (
            <button key={p} className="chip ft-chip" title={`Leave out ${p}`} onClick={() => setPaths(paths.filter((x) => x !== p))}>
              <span className="truncate">{baseName(p)}</span> <X aria-hidden />
            </button>
          ))}
          {paths.length > 6 && <span className="faint">+{paths.length - 6}</span>}
          <span className="faint grow ft-count" role="status">
            {busy ? "Checking…" : rep && rep.holders.length > 0 ? `${rep.holders.length} ${rep.holders.length === 1 ? "app has" : "apps have"} ${paths.length === 1 ? "it" : "these"} open` : ""}
          </span>
          <button className="icon-btn" aria-label="Check again" title="Check again" onClick={() => {
            setErr(null);
            void check.reload();
          }} disabled={busy}>
            {busy ? <Spinner size={14} /> : <RefreshCw />}
          </button>
        </div>
      )}
      {shownErr && <Notice>{shownErr}</Notice>}
      {paths.length === 0 ? (
        <PickArea
          icon={FileLock}
          paths={paths}
          onChange={setPaths}
          title="Something “open in another program”? Click to pick it, or drop it on the notch."
          hint="Aru shows which apps are holding it, so you can close them."
        />
      ) : rep && rep.holders.length === 0 && !busy ? (
        <div className="dropzone">
          <ShieldCheck width={26} height={26} />
          <p>Nothing has {paths.length === 1 ? "it" : "them"} open.</p>
          <p className="faint">
            Checked {rep.checked} {rep.checked === 1 ? "file" : "files"}
            {rep.truncated ? " (the first 5,000)" : ""}.{IS_MAC || IS_LINUX ? "" : " If Windows still refuses, try again in a few seconds."}
          </p>
        </div>
      ) : (
        <ul className="list ft-scroll">
          {rep?.holders.map((h) => (
            <li key={h.pid} className="ft-holder">
              <div className="grow ft-holder-main">
                <div className="row">
                  <strong className="truncate">{h.name || "Unknown app"}</strong>
                  <span className="faint">PID {h.pid}</span>
                </div>
                {h.files.length > 0 && (
                  <div className="faint truncate" title={h.files.join("\n")}>
                    {h.files.slice(0, 3).map(baseName).join(", ")}
                    {h.files.length > 3 ? ` +${h.files.length - 3}` : ""}
                  </div>
                )}
              </div>
              {h.exe && (
                <button className="icon-btn" aria-label={`Show program in ${FILE_MANAGER}`} title={h.exe} onClick={() => api.showInFolder(h.exe!).catch((e) => setErr(errText(e)))}>
                  <FolderOpen />
                </button>
              )}
              {h.can_end ? (
                confirm === h.pid ? (
                  <>
                    <button className="btn sm danger" autoFocus onClick={() => void end(h)}>
                      Lose unsaved work and end it
                    </button>
                    <button className="btn sm ghost" onClick={() => setConfirm(null)}>
                      Keep
                    </button>
                  </>
                ) : (
                  <button className="btn sm" onClick={() => setConfirm(h.pid)} title="Unsaved work in that app will be lost">
                    <XCircle /> End task
                  </button>
                )
              ) : (
                <span className="faint" title={`${IS_MAC || IS_LINUX ? "System services and processes" : "Windows services and system processes"} can't be ended from here`}>
                  System
                </span>
              )}
            </li>
          ))}
        </ul>
      )}
      {rep && rep.holders.length > 0 && <p className="faint">Closing the app normally is safer: ending a task loses anything it hasn't saved.</p>}
    </div>
  );
}

export const tool: ToolDef = {
  id: "file-in-use",
  name: "What's using this file",
  blurb: "Find what holds a file open.",
  icon: FileLock,
  group: "Files",
  platforms: ["windows", "mac", "linux"],
  status: "ready",
  takesFiles: true,
  words: ["who locked my file", "file locksmith", "locked file", "in use", "can't delete", "open in another program"],
  Comp: FileInUse,
};
