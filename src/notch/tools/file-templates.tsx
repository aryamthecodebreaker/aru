import { FilePlus, Folder, FolderOpen, FolderPlus, Plus, Trash2 } from "../../ui/icons";
import { useCallback, useEffect, useState } from "react";
import { api } from "../../lib/api";
import { useJsonSetting } from "../../lib/hooks";
import { FILE_MANAGER } from "../../lib/platform";
import { Notice, Spinner } from "../../ui/controls";
import { filledName } from "./files/names";
import { baseName, errText, fmtSize, ft, pickFiles } from "./files/shared";
import type { ToolCtx, ToolDef } from "./types";

// Owner: thread "Build file tools". Native side: src-tauri/src/tools/file_templates.rs.

type Template = { name: string; path: string; dir: boolean; size: number };
type List = { folder: string; items: Template[] };

function FileTemplates({ flash }: ToolCtx) {
  const [list, setList] = useState<List | null>(null);
  const [target, setTarget] = useJsonSetting<string>("tool.file-templates.target", "");
  const [names, setNames] = useState<Record<string, string>>({});
  const [made, setMade] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [confirm, setConfirm] = useState<string | null>(null);

  const load = useCallback(() => ft<List>("file-templates", "list").then(setList).catch((e) => setErr(errText(e))), []);
  useEffect(() => void load(), [load]);

  const pickTarget = async () => {
    const [p] = await pickFiles({ folders: true, multiple: false });
    if (p) await setTarget(p);
    return p;
  };
  const create = async (t: Template) => {
    setErr(null);
    try {
      // No folder yet: ask for one, then go straight on.
      const into = target || (await pickTarget());
      if (!into) return;
      const path = await ft<string>("file-templates", "create", { template: t.path, target: into, name: names[t.path]?.trim() || null });
      setMade(path);
      setNames((n) => ({ ...n, [t.path]: "" }));
    } catch (e) {
      setErr(errText(e));
    }
  };
  const addTemplate = async (folders: boolean) => {
    const picked = await pickFiles({ folders, multiple: true });
    try {
      for (const p of picked) await ft<string>("file-templates", "add", { from: p });
      if (picked.length) flash(`Added ${picked.length === 1 ? baseName(picked[0]) : `${picked.length} templates`}`);
      await load();
    } catch (e) {
      setErr(errText(e));
    }
  };
  const remove = async (t: Template) => {
    setConfirm(null);
    try {
      await ft("file-templates", "remove", { template: t.path });
      await load();
    } catch (e) {
      setErr(errText(e));
    }
  };

  return (
    <div className="ft">
      <div className="row">
        <span className="faint">Make it in</span>
        <strong className="truncate grow" title={target}>
          {target ? baseName(target) : "a folder you pick"}
        </strong>
        <button className="btn sm" onClick={() => void pickTarget().catch((e) => setErr(errText(e)))}>
          <FolderOpen /> {target ? "Change" : "Pick folder"}
        </button>
      </div>
      {err && <Notice>{err}</Notice>}
      {made && (
        <Notice info>
          <span className="row">
            <span className="grow truncate">Made {baseName(made)}</span>
            <button className="btn sm ghost" onClick={() => api.fileOpen(made).catch((e) => setErr(errText(e)))}>
              Open
            </button>
            <button className="btn sm ghost" onClick={() => api.showInFolder(made).catch((e) => setErr(errText(e)))}>
              Show
            </button>
          </span>
        </Notice>
      )}
      {!list ? (
        <Spinner />
      ) : (
        <ul className="list ft-scroll">
          {list.items.map((t) => (
            <li key={t.path} className="ft-tpl">
              {t.dir ? <Folder width={16} className="faint" /> : <FilePlus width={16} className="faint" />}
              <div className="grow ft-holder-main">
                <span className="truncate" title={t.name}>
                  {t.name}
                </span>
                <span className="faint">{t.dir ? `Folder · ${fmtSize(t.size)}` : fmtSize(t.size)}</span>
              </div>
              <input
                className="field ft-tpl-name"
                placeholder={filledName(t.name)}
                value={names[t.path] ?? ""}
                onChange={(e) => setNames((n) => ({ ...n, [t.path]: e.target.value }))}
                onKeyDown={(e) => e.key === "Enter" && void create(t)}
                aria-label={`Name for the new ${t.name}`}
              />
              <button className="btn sm" onClick={() => void create(t)}>
                <Plus /> Make
              </button>
              {confirm === t.path ? (
                <button className="btn sm danger" autoFocus onBlur={() => setConfirm(null)} onClick={() => void remove(t)}>
                  Remove
                </button>
              ) : (
                <button className="icon-btn" aria-label={`Remove template ${t.name}`} title="Remove template" onClick={() => setConfirm(t.path)}>
                  <Trash2 />
                </button>
              )}
            </li>
          ))}
          {list.items.length === 0 && <li className="faint">No templates yet. Add a file or folder below.</li>}
        </ul>
      )}
      <div className="row">
        <span className="faint">New template</span>
        <button className="btn sm" onClick={() => void addTemplate(false)}>
          <FilePlus /> Add a file
        </button>
        <button className="btn sm" onClick={() => void addTemplate(true)}>
          <FolderPlus /> Add a folder
        </button>
        <span className="grow" />
        {list && (
          <button className="btn sm ghost" onClick={() => api.fileOpen(list.folder).catch((e) => setErr(errText(e)))} title={list.folder}>
            <FolderOpen /> Open in {FILE_MANAGER}
          </button>
        )}
      </div>
      <p className="faint">
        A template's own name can hold $YYYY, $MM, $DD, $hh, $mm and $USER. If the new name is taken, Aru adds (2).
      </p>
    </div>
  );
}

export const tool: ToolDef = {
  id: "file-templates",
  name: "File templates",
  blurb: "Make new files from your own templates.",
  icon: FilePlus,
  group: "Files",
  platforms: ["windows", "mac", "linux"],
  status: "ready",
  words: ["create from template", "new plus", "new file", "template", "new folder", "starter project"],
  Comp: FileTemplates,
};
