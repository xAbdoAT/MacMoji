import type { EmojiItem } from "./types.ts";

export interface RecentUndoEntry {
  item: EmojiItem;
  index: number;
  shown: string;
}

export function normalizeEmojiBase(seq: string): string {
  return seq.replace(/\uFE0F/g, "");
}

export function findRecentIndex(recent: EmojiItem[], base: string, shown: string): number {
  const normBase = normalizeEmojiBase(base);
  return recent.findIndex(
    (r) => normalizeEmojiBase(r.base || r.e) === normBase || r.e === shown
  );
}

export function removeRecentAt(recent: EmojiItem[], index: number): EmojiItem[] {
  return recent.filter((_, idx) => idx !== index);
}

export function restoreRecentAt(recent: EmojiItem[], entry: RecentUndoEntry): EmojiItem[] {
  const targetBase = normalizeEmojiBase(entry.item.base || entry.item.e);
  const filtered = recent.filter(
    (r) =>
      normalizeEmojiBase(r.base || r.e) !== targetBase &&
      r.e !== entry.item.e
  );
  const pos = Math.max(0, Math.min(entry.index, filtered.length));
  const next = filtered.slice();
  next.splice(pos, 0, entry.item);
  return next.slice(0, 36);
}

/**
 * LIFO undo stack for rapid consecutive removals in Frequently Used.
 */
export class RecentUndoStack {
  private entries: RecentUndoEntry[] = [];

  get length(): number {
    return this.entries.length;
  }

  push(entry: RecentUndoEntry): number {
    this.entries.push(entry);
    return this.entries.length;
  }

  pop(): RecentUndoEntry | undefined {
    return this.entries.pop();
  }

  peek(): RecentUndoEntry | undefined {
    return this.entries[this.entries.length - 1];
  }

  clear(): void {
    this.entries = [];
  }
}

export function formatRecentUndoToastText(
  kind: "removed" | "restored",
  shown: string,
  remainingCount: number
): string {
  if (kind === "removed") {
    return remainingCount > 1
      ? `Removed ${shown} (${remainingCount} to undo)`
      : `Removed ${shown} from Frequently Used`;
  }
  return remainingCount > 0 ? `Restored ${shown} (${remainingCount} left)` : `Restored ${shown}`;
}
