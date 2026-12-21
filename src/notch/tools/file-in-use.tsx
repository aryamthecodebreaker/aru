import { FileLock, FolderOpen, RefreshCw, ShieldCheck, XCircle } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { api } from "../../lib/api";
import { FILE_MANAGER, IS_LINUX, IS_MAC } from "../../lib/platform";
import { Notice, Spinner } from "../../ui/controls";
import { baseName, errText, ft, PathPicker } from "./files/shared";
import type { ToolCtx, ToolDef } from "./types";

// Owner: thread "Build file tools". Native side: src-tauri/src/tools/file_in_use.rs.

type Holder = { pid: number; name: string; exe: string | null; files: string[]; can_end: boolean };
type Report = { holders: Holder[]; checked: number; truncated: boolean };

function FileInUse({ flash }: ToolCtx) {
  const [paths, setPaths] = useState<string[]>([]);
  const [rep, setRep] = useState<Report | null>(null);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const [confirm, setConfirm] = useState<number | null>(null);
  const live = useRef(true);
  const seq = useRef(0);
  const pathsRef = useRef(paths);
  pathsRef.current = paths;
  const retry = useRef<number | undefined>(undefined);
  useEffect(() => {
    live.current = true;
    return () => {
      live.current = false;
      window.clearTimeout(retry.current);
    };
  }, []);

  const check = useCallback(async (ps: string[]) => {
    const run = ++seq.current;
    if (!ps.length) {
      if (live.current) {
        setRep(null);
        setBusy(false);
      }
      return;
    }
    setBusy(true);
    setErr(null);
    try {
      const report = await ft<Report>("file-in-use", "find", { paths: ps });
      if (run === seq.current && live.current) setRep(report);
    } catch (e) {
      if (run === seq.current && live.current) {
        setErr(errText(e));
        setRep(null);
      }
    } finally {
      if (run === seq.current && live.current) setBusy(false);
    }
  }, []);
  useEffect(() => void check(paths), [paths, check]);

  const end = async (h: Holder) => {
    setConfirm(null);
    try {
      await ft<number>("file-in-use", "end", { pids: [h.pid] });
      if (!live.current) return;
      flash(`Ended ${h.name}`);
      // Give it a moment to let go.
      window.clearTimeout(retry.current);
      retry.current = window.setTimeout(() => void check(pathsRef.current), 700);
    } catch (e) {
      if (live.current) setErr(errText(e));
    }
  };

  return (
    <div className="ft">
      <PathPicker paths={paths} onChange={setPaths} label="Pick files" />
      {paths.length > 0 && (
        <div className="row ft-chips">
          {paths.slice(0, 6).map((p) => (
            <span key={p} className="chip" title={p}>
              {baseName(p)}
            </span>
          ))}
          {paths.length > 6 && <span className="faint">+{paths.length - 6}</span>}
          <span className="grow" />
          <button className="icon-btn" aria-label="Check again" title="Check again" onClick={() => void check(paths)} disabled={busy}>
            {busy ? <Spinner size={14} /> : <RefreshCw />}
          </button>
        </div>
      )}
      {err && <Notice>{err}</Notice>}
      {paths.length === 0 ? (
        <div className="dropzone">
          <FileLock width={26} height={26} />
          <p>Can't delete, move or rename something because it's "open in another program"?</p>
          <p className="faint">Pick the file or folder and Aru shows which apps are holding it, so you can close them.</p>
        </div>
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
                    <button className="btn sm danger" onClick={() => void end(h)}>
                      End it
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
                <span className="faint" title="Windows services and system processes can't be ended from here">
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
  blurb: "See which apps hold a file open, and close them.",
  icon: FileLock,
  platforms: ["windows", "mac", "linux"],
  status: "ready",
  words: ["who locked my file", "file locksmith", "locked file", "in use", "can't delete", "open in another program"],
  Comp: FileInUse,
};
