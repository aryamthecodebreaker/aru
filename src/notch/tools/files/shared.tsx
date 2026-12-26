// Bits shared by the file tools (bulk-rename, file-in-use, quick-look,
// file-templates, file-previews, registry-viewer, hosts-file, env-vars).
// Owner: thread "Build file tools".
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { FilePlus, FolderPlus, PackageOpen, X, type IconType } from "../../../ui/icons";
import { useEffect, type ReactNode } from "react";
import { api, errText } from "../../../lib/api";
import { dateText } from "../../../lib/intl";
import { useJsonSetting } from "../../../lib/hooks";
import { toolFiles } from "../types";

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
  ms ? dateText(new Date(ms), undefined, { day: "numeric", month: "short", year: "numeric", hour: "2-digit", minute: "2-digit" }) : "—";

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

type PickerProps = {
  paths: string[];
  onChange: (p: string[]) => void;
  folders?: boolean;
  files?: boolean;
  single?: boolean;
  label?: string;
};

/** `more` added to `paths` without repeats; `single` tools swap to the first new one. */
const withPaths = ({ paths, single }: PickerProps, more: string[]) => (single ? more.slice(0, 1) : [...paths, ...more.filter((m) => !paths.includes(m))]);

/** "Add files · Add folder · From Shelf (n) · Clear" row for tools that work
 *  on a list of files. Also takes files dropped on the notch meanwhile. */
export function PathPicker(props: PickerProps & { children?: ReactNode }) {
  const { paths, onChange, folders = true, files = true, single = false, label = "Add files" } = props;
  const shelf = useShelfFiles();
  const add = (more: string[]) => more.length > 0 && onChange(withPaths(props, more));
  const dropped = toolFiles.use();
  useEffect(() => {
    if (!dropped.length || !files) return;
    toolFiles.set([]);
    add(dropped);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [dropped]);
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
      {props.children}
    </div>
  );
}

/** The empty state of a file tool: says what it does, and a click picks files. */
export function PickArea({ icon: Icon, title, hint, ...props }: PickerProps & { icon: IconType; title: string; hint: string }) {
  const pick = async () => {
    const more = await pickFiles({ multiple: !props.single });
    if (more.length) props.onChange(withPaths(props, more));
  };
  return (
    <button className="dropzone ft-drop" onClick={() => void pick()}>
      <Icon width={26} height={26} aria-hidden />
      <span>{title}</span>
      <span className="faint">{hint}</span>
    </button>
  );
}
