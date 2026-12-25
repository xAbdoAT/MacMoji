import type { ClipFilter, ClipboardItem } from "./types.ts";

export function filterClipboardItems(
  history: ClipboardItem[],
  favorites: ClipboardItem[],
  filter: ClipFilter,
  query: string
): ClipboardItem[] {
  let source: ClipboardItem[];
  if (filter === "favorites") {
    source = favorites;
  } else if (filter === "all") {
    source = history;
  } else {
    source = history.filter((item) => item.kind === filter);
  }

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
    return item.width && item.height ? `Image · ${item.width} × ${item.height}` : "Image";
  }
  const normalized = (item.text || "").replace(/\s+/g, " ").trim();
  return normalized.length > 260 ? `${normalized.slice(0, 260)}…` : normalized;
}

export function formatClipboardItemSub(item: ClipboardItem, nowMs = Date.now()): string {
  const kindLabel =
    item.kind === "link" ? "Link" : item.kind === "image" ? "Image" : "Text";
  const parts: string[] = [kindLabel];
  if (item.kind === "image") {
    const sizeLabel = formatByteSize(item.byteSize);
    if (sizeLabel) parts.push(sizeLabel);
  }
  parts.push(formatRelativeTime(item.createdAt, nowMs));
  return parts.join(" · ");
}
