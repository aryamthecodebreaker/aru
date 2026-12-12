// Bits shared by the file tools (bulk-rename, file-in-use, quick-look,
// file-templates, file-previews, registry-viewer, hosts-file, env-vars).
// Owner: thread "Build file tools".
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { FilePlus, FolderPlus, PackageOpen, X } from "lucide-react";
import { api, errText } from "../../../lib/api";
import { useJsonSetting } from "../../../lib/hooks";

/** Call one of this tool family's Rust actions. */
export const ft = <T,>(tool: string, action: string, args?: unknown) => api.tool<T>(tool, action, args);

export const baseName = (p: string) => p.split(/[\\/]/).filter(Boolean).pop() ?? p;
export const dirName = (p: string) => {
  const i = Math.max(p.lastIndexOf("\\"), p.lastIndexOf("/"));
  return i > 0 ? p.slice(0, i) : p;
};

export function fmtSize(n: number): string {
  if (n < 1024) return `${n} B`;
  const u = ["KB", "MB", "GB", "TB"];
  let v = n / 1024;
  let i = 0;
  while (v >= 1024 && i < u.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v < 10 ? v.toFixed(1) : Math.round(v)} ${u[i]}`;
}

export const fmtDate = (ms: number) =>
  ms ? new Date(ms).toLocaleString(undefined, { day: "numeric", month: "short", year: "numeric", hour: "2-digit", minute: "2-digit" }) : "—";

export { errText };

type ShelfItem = { kind: "file" | "text"; value: string; at: number };

/** Files from the Shelf (where files dropped on the notch land). */
export function useShelfFiles(): string[] {
  const [items] = useJsonSetting<ShelfItem[]>("shelf.items", []);
  return items.filter((i) => i.kind === "file").map((i) => i.value);
}

export async function pickFiles(opts: { folders?: boolean; multiple?: boolean; filters?: { name: string; extensions: string[] }[] } = {}): Promise<string[]> {
  const picked = await openDialog({ multiple: opts.multiple ?? true, directory: !!opts.folders, filters: opts.filters });
  return Array.isArray(picked) ? picked : picked ? [picked] : [];
}

/** "Add files · Add folder · From Shelf (n) · Clear" row for tools that work on a list of files. */
export function PathPicker({
  paths,
  onChange,
  folders = true,
  files = true,
  single = false,
  label = "Add files",
}: {
  paths: string[];
  onChange: (p: string[]) => void;
  folders?: boolean;
  files?: boolean;
  single?: boolean;
  label?: string;
}) {
  const shelf = useShelfFiles();
  const add = (more: string[]) => {
    if (!more.length) return;
    if (single) return onChange(more.slice(0, 1));
    onChange([...paths, ...more.filter((m) => !paths.includes(m))]);
  };
  return (
    <div className="row wrap ft-pick">
      {files && (
        <button className="btn sm" onClick={async () => add(await pickFiles({ multiple: !single }))}>
          <FilePlus /> {label}
        </button>
      )}
      {folders && (
        <button className="btn sm" onClick={async () => add(await pickFiles({ folders: true, multiple: !single }))}>
          <FolderPlus /> {single ? "Pick folder" : "Add folder"}
        </button>
      )}
      {files && shelf.length > 0 && (
        <button className="btn sm ghost" title="Files you dropped on the notch" onClick={() => add(single ? shelf.slice(0, 1) : shelf)}>
          <PackageOpen /> From Shelf ({shelf.length})
        </button>
      )}
      <span className="grow" />
      {paths.length > 0 && !single && (
        <button className="btn sm ghost" onClick={() => onChange([])}>
          <X /> Clear
        </button>
      )}
    </div>
  );
}
