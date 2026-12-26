import type { ClipFilter, ClipPage, ClipboardItem } from "./types.ts";

export function sortClipboardHistoryItems(items: ClipboardItem[]): ClipboardItem[] {
  return items.slice().sort((a, b) => {
    const ap = Boolean(a.pinned);
    const bp = Boolean(b.pinned);
    if (ap !== bp) return ap ? -1 : 1;
    if (ap && bp) {
      const aPin = a.pinnedAt ?? a.createdAt;
      const bPin = b.pinnedAt ?? b.createdAt;
      if (bPin !== aPin) return bPin - aPin;
    }
    return b.createdAt - a.createdAt;
  });
}

export function sortClipboardFavoritesItems(items: ClipboardItem[]): ClipboardItem[] {
  return items.slice().sort((a, b) => b.createdAt - a.createdAt);
}

export function partitionPinnedHistory(items: ClipboardItem[]): {
  pinned: ClipboardItem[];
  unpinned: ClipboardItem[];
} {
  const pinned: ClipboardItem[] = [];
  const unpinned: ClipboardItem[] = [];
  for (const item of items) {
    if (item.pinned) {
      pinned.push(item);
    } else {
      unpinned.push(item);
    }
  }
  return { pinned, unpinned };
}

export function filterClipboardItems(
  history: ClipboardItem[],
  favorites: ClipboardItem[],
  page: ClipPage,
  filter: ClipFilter,
  query: string
): ClipboardItem[] {
  const base =
    page === "favorites"
      ? sortClipboardFavoritesItems(favorites)
      : sortClipboardHistoryItems(history);
  const source = filter === "all" ? base : base.filter((item) => item.kind === filter);

  const trimmed = query.trim().toLowerCase();
  if (!trimmed) return source;
  const tokens = trimmed.split(/\s+/).filter(Boolean);

  return source.filter((item) => {
    const haystack =
      item.kind === "image"
        ? `image screenshot ${item.width ?? ""}x${item.height ?? ""} ${item.width ?? ""} ${item.height ?? ""}`.toLowerCase()
        : (item.text || "").toLowerCase();
    return tokens.every((tok) => haystack.includes(tok));
  });
}

export function extractLinkOriginKey(rawUrl: string): string | null {
  const trimmed = rawUrl.trim();
  const lower = trimmed.toLowerCase();
  let scheme: string;
  let rest: string;
  if (lower.startsWith("https://")) {
    scheme = "https";
    rest = lower.slice("https://".length);
  } else if (lower.startsWith("http://")) {
    scheme = "http";
    rest = lower.slice("http://".length);
  } else {
    return null;
  }

  const authority = rest.split(/[/?#]/)[0] || "";
  const hostPort = authority.split("@").pop() || "";
  if (!hostPort) return null;

  let host: string;
  let port: string | undefined;
  if (hostPort.startsWith("[")) {
    const end = hostPort.indexOf("]");
    if (end < 0) return null;
    host = hostPort.slice(0, end + 1);
    const after = hostPort.slice(end + 1);
    if (after.startsWith(":")) port = after.slice(1) || undefined;
  } else {
    const colon = hostPort.lastIndexOf(":");
    if (colon >= 0) {
      host = hostPort.slice(0, colon);
      port = hostPort.slice(colon + 1) || undefined;
    } else {
      host = hostPort;
    }
  }

  const bareHost = host.replace(/^\[|\]$/g, "");
  if (!bareHost || bareHost.startsWith(".") || bareHost.endsWith(".")) return null;
  if (!(bareHost === "localhost" || bareHost.includes(".") || bareHost.includes(":"))) return null;

  const isDefaultPort =
    (scheme === "http" && port === "80") || (scheme === "https" && port === "443");
  return port && !isDefaultPort ? `${scheme}://${host}:${port}` : `${scheme}://${host}`;
}

export function formatRelativeTime(createdAtMs: number, nowMs = Date.now()): string {
  const diffSec = Math.max(0, Math.floor((nowMs - createdAtMs) / 1000));
  if (diffSec < 45) return "Just now";
  const mins = Math.floor(diffSec / 60);
  if (mins < 60) return `${mins}m ago`;
  const hours = Math.floor(mins / 60);
  if (hours < 24) return `${hours}h ago`;
  const days = Math.floor(hours / 24);
  if (days === 1) return "Yesterday";
  if (days < 7) return `${days}d ago`;
  try {
    return new Date(createdAtMs).toLocaleDateString(undefined, {
      month: "short",
      day: "numeric",
    });
  } catch {
    return `${days}d ago`;
  }
}

export function formatByteSize(bytes?: number): string {
  if (!bytes || bytes <= 0) return "";
  if (bytes < 1024) return `${bytes} B`;
  const kb = bytes / 1024;
  if (kb < 1024) return `${Math.round(kb)} KB`;
  return `${(kb / 1024).toFixed(1)} MB`;
}

export function clipboardPreviewText(item: ClipboardItem): string {
  if (item.kind === "image") {
    return item.width && item.height ? `${item.width} × ${item.height}` : "Screenshot";
  }
  const normalized = (item.text || "").replace(/\s+/g, " ").trim();
  return normalized.length > 260 ? `${normalized.slice(0, 260)}…` : normalized;
}

export function formatImageGridMeta(
  item: ClipboardItem,
  nowMs = Date.now()
): { size: string; time: string } {
  return {
    size: formatByteSize(item.byteSize),
    time: formatRelativeTime(item.createdAt, nowMs),
  };
}

export function formatClipboardItemSub(item: ClipboardItem, nowMs = Date.now()): string {
  if (item.kind === "image") {
    const parts: string[] = [];
    const sizeLabel = formatByteSize(item.byteSize);
    if (sizeLabel) parts.push(sizeLabel);
    parts.push(formatRelativeTime(item.createdAt, nowMs));
    return parts.join(" · ");
  }
  const kindLabel = item.kind === "link" ? "Link" : "Text";
  return `${kindLabel} · ${formatRelativeTime(item.createdAt, nowMs)}`;
}

export interface ClipUndoEntry {
  id: string;
  label: string;
}

export class ClipUndoStack {
  private entries: ClipUndoEntry[] = [];

  get length(): number {
    return this.entries.length;
  }

  push(entry: ClipUndoEntry): number {
    this.entries.push(entry);
    return this.entries.length;
  }

  pop(): ClipUndoEntry | undefined {
    return this.entries.pop();
  }

  clear(): void {
    this.entries = [];
  }
}

export function clipItemShortLabel(item: ClipboardItem): string {
  if (item.kind === "image") return "image";
  if (item.kind === "link") return "link";
  return "clip";
}

export function formatClipUndoToastText(
  kind: "deleted" | "restored",
  label: string,
  remainingCount: number
): string {
  if (kind === "deleted") {
    return remainingCount > 1
      ? `Deleted ${label} (${remainingCount} to undo)`
      : `Deleted ${label}`;
  }
  return remainingCount > 0 ? `Restored ${label} (${remainingCount} left)` : `Restored ${label}`;
}
