import type { EmojiCategory, EmojiItem } from "./types.ts";

export function searchCatalog(catalog: EmojiCategory[], query: string): EmojiItem[] {
  const qRaw = query.trim().toLowerCase();
  if (!qRaw) return [];

  const qClean = qRaw.replace(/^:+|:+$/g, "");
  const terms = qRaw.split(/\s+/).filter(Boolean);
  const cleanTerms = qClean ? qClean.split(/[\s_]+/).filter(Boolean) : [];
  const useColonSyntax = qRaw.startsWith(":") || qRaw.endsWith(":");

  const scored: Array<{ item: EmojiItem; score: number }> = [];
  const seen = new Set<string>();

  for (const cat of catalog) {
    for (const item of cat.emojis) {
      if (seen.has(item.e)) continue;

      const nameLower = item.n.toLowerCase();
      const sc = (item.s || "").toLowerCase();
      const scWrapped = sc ? `:${sc}:` : "";
      const scSpaces = sc.replace(/_/g, " ");
      const nameSnake = nameLower.replace(/[^a-z0-9]+/g, "_").replace(/^_+|_+$/g, "");
      const hay = `${item.k || nameLower} ${nameLower} ${sc} ${scWrapped} ${scSpaces} :${nameSnake}: ${item.e}`;

      const matched = useColonSyntax
        ? terms.every((t) => hay.includes(t)) ||
          (cleanTerms.length > 0 && cleanTerms.every((t) => hay.includes(t)))
        : terms.every((t) => hay.includes(t));

      if (!matched) continue;

      seen.add(item.e);
      let score = 0;

      if ((qClean && (sc === qClean || nameSnake === qClean)) || nameLower === qRaw) {
        score += 120;
      } else if (
        (qClean && (sc.startsWith(qClean) || nameSnake.startsWith(qClean))) ||
        nameLower.startsWith(qRaw)
      ) {
        score += 70;
      } else if (
        cleanTerms.some((t) => nameLower.split(/\s+/).some((w) => w.startsWith(t)))
      ) {
        score += 30;
      }

      scored.push({ item, score });
    }
  }

  scored.sort((a, b) => b.score - a.score);
  return scored.map((s) => s.item);
}
