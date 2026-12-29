export type Setting = { name: string; hint: string; section: string; target: HTMLElement };

export function settingsOnPage(page: HTMLElement): Setting[] {
  const settings: Setting[] = [];
  for (const group of page.querySelectorAll(".group")) {
    const section = group.querySelector(".group-h h2")?.textContent?.trim() ?? "";
    for (const row of group.querySelectorAll<HTMLElement>(".srow, summary")) {
      if (row.closest("[hidden], [inert], [aria-hidden=true]") || !row.getClientRects().length) continue;
      const name = row.querySelector(".srow-l")?.textContent?.trim();
      const hint = row.querySelector(".srow-h")?.textContent ?? "";
      if (name) settings.push({ name, hint, section, target: row });
      // Feature chips have individual names. Account actions have no row label.
      const controls = row.tagName === "SUMMARY" ? [row] : row.querySelectorAll<HTMLElement>(name ? ".chip[aria-label]" : ":scope > button");
      for (const target of controls) {
        const label = (target.getAttribute("aria-label") || target.textContent)?.trim();
        if (label && target.getClientRects().length) settings.push({ name: label, hint: "", section, target });
      }
    }
  }
  return settings;
}

export function matchingSettings(settings: Setting[], query: string): Setting[] {
  const words = query.trim().toLowerCase().split(/\s+/);
  const matches = settings.filter(({ name, hint, section }) => {
    const text = [name, hint, section].join(" ").toLowerCase();
    return words.every((word) => text.includes(word));
  });
  const rank = ({ name }: Setting) => Number(!words.every((word) => name.toLowerCase().includes(word)));
  return matches.sort((a, b) => rank(a) - rank(b));
}
