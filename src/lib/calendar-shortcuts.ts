export type CalendarShortcut = "previous-week" | "next-week" | "today";

type ShortcutOptions = {
  typing?: boolean;
  ctrlKey?: boolean;
  altKey?: boolean;
  metaKey?: boolean;
};

export function calendarShortcut(key: string, options: ShortcutOptions = {}): CalendarShortcut | null {
  if (options.typing || options.ctrlKey || options.altKey || options.metaKey) return null;

  if (key === "ArrowLeft") return "previous-week";
  if (key === "ArrowRight") return "next-week";
  if (key.toLowerCase() === "t") return "today";
  return null;
}
