import { AppWindow, Archive, File, FileCode, FileSpreadsheet, FileText, Film, Folder, Image, Music, Presentation, type LucideIcon } from "lucide-react";

const KINDS: [LucideIcon, string[]][] = [
  [Image, ["png", "jpg", "jpeg", "gif", "webp", "bmp", "tif", "tiff", "svg", "heic", "avif", "ico", "psd"]],
  [Film, ["mp4", "mov", "mkv", "webm", "avi", "m4v"]],
  [Music, ["mp3", "wav", "flac", "m4a", "aac", "ogg", "opus"]],
  [Archive, ["zip", "rar", "7z", "tar", "gz", "xz", "bz2", "iso"]],
  [AppWindow, ["exe", "msi", "msix", "dmg", "pkg", "deb", "rpm", "appimage", "apk"]],
  [FileSpreadsheet, ["xls", "xlsx", "csv", "ods", "numbers"]],
  [Presentation, ["ppt", "pptx", "odp"]],
  [FileText, ["pdf", "doc", "docx", "txt", "md", "rtf", "odt", "epub"]],
  [FileCode, ["js", "ts", "tsx", "jsx", "json", "html", "css", "py", "rs", "go", "java", "c", "cpp", "cs", "sh", "ps1", "yml", "yaml", "toml", "xml"]],
];
const BY_EXT = new Map(KINDS.flatMap(([icon, exts]) => exts.map((e) => [e, icon] as const)));

/** An icon for what a file is, from its name. */
export function fileIcon(name: string, isDir = false): LucideIcon {
  if (isDir) return Folder;
  const dot = name.lastIndexOf(".");
  return (dot > 0 && BY_EXT.get(name.slice(dot + 1).toLowerCase())) || File;
}
