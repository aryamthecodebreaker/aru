import { useEffect, useState } from "react";
import { api } from "../lib/api";

/** An app keeps its icon while Aru runs, so each is asked for once. */
const icons = new Map<string, Promise<string | null>>();
const iconOf = (id: string) => {
  let p = icons.get(id);
  if (!p) icons.set(id, (p = api.launcherIcon(id).catch(() => null)));
  return p;
};

/** An app's icon, or its first letter when Windows has none for it. */
export function AppFace({ name, icon }: { name: string; icon: string | null }) {
  return icon ? (
    <img className="app-face" src={icon} alt="" />
  ) : (
    <span className="app-face letter" aria-hidden>
      {Array.from(name.trim())[0]?.toUpperCase() ?? "?"}
    </span>
  );
}

export function AppIcon({ id, name }: { id: string; name: string }) {
  const [icon, setIcon] = useState<string | null>(null);
  useEffect(() => {
    let gone = false;
    setIcon(null);
    void iconOf(id).then((i) => !gone && setIcon(i));
    return () => {
      gone = true;
    };
  }, [id]);
  return <AppFace name={name} icon={icon} />;
}
