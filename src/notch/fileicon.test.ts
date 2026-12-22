import { Archive, File, FileText, Folder, Image } from "lucide-react";
import { expect, it } from "vitest";
import { fileIcon } from "./fileicon";

it("picks an icon from the file's last extension, whatever its case", () => {
  expect(fileIcon("Photo.JPG")).toBe(Image);
  expect(fileIcon("backup.tar.gz")).toBe(Archive);
  expect(fileIcon("report.v2.pdf")).toBe(FileText);
});

it("falls back to a plain file, and never reads a dotfile's name as an extension", () => {
  expect(fileIcon("README")).toBe(File);
  expect(fileIcon("data.xyz")).toBe(File);
  expect(fileIcon(".zip")).toBe(File);
  expect(fileIcon("photos.png", true)).toBe(Folder);
});
