export type Setting = { name: string; hint: string; section: string; target: HTMLElement };

export function settingsOnPage(page: HTMLElement): Setting[] {
  const settings: Setting[] = [];
  for (const group of page.querySelectorAll(".group")) {
    const section = group.querySelector(".group-h h2")?.textContent?.trim() ?? "";
    // Adding an email is a form, not rows. It comes first, as on the page.
    for (const target of group.querySelectorAll<HTMLElement>(".add-account .btn.primary, .add-account label")) {
      const name = (target.querySelector(".srow-l") ?? target).textContent?.trim();
      const hint = target.querySelector("input")?.placeholder ?? "";
      if (name && target.getClientRects().length) settings.push({ name, hint, section, target });
    }
    for (const row of group.querySelectorAll<HTMLElement>(".srow, summary")) {
      if (row.closest("[hidden], [inert], [aria-hidden=true]") || !row.getClientRects().length) continue;
      const name = row.querySelector(".srow-l")?.textContent?.trim();
      // Choices named only by their words ("Next meeting", "Crab") find their row.
      const choices = [...row.querySelectorAll(".chip:not([aria-label])")].map((c) => c.textContent);
      const hint = [row.querySelector(".srow-h")?.textContent, ...choices].filter(Boolean).join(" ");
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

/** Words people type for what Settings calls something else. */
const SAME: Record<string, string> = { color: "colour", center: "centre", gmail: "google", startup: "start" };

const has = (text: string, word: string) => text.includes(word) || (word in SAME && text.includes(SAME[word]));

export function matchingSettings(settings: Setting[], query: string): Setting[] {
  const words = query.trim().toLowerCase().split(/\s+/);
  const matches = settings.filter(({ name, hint, section }) => {
    const text = [name, hint, section].join(" ").toLowerCase();
    return words.every((word) => has(text, word));
  });
  const rank = ({ name }: Setting) => Number(!words.every((word) => has(name.toLowerCase(), word)));
  return matches.sort((a, b) => rank(a) - rank(b));
}
