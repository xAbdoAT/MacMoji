import assert from "node:assert/strict";
import { describe, it } from "node:test";
import {
  clipboardPreviewText,
  ClipUndoStack,
  extractLinkOriginKey,
  filterClipboardItems,
  formatByteSize,
  formatClipboardItemSub,
  formatClipUndoToastText,
  formatImageGridMeta,
  formatRelativeTime,
  partitionPinnedHistory,
} from "../src/clipboardHistory.ts";
import type { ClipboardItem } from "../src/types.ts";

const NOW = 1_700_000_000_000;

const TEXT_ITEM: ClipboardItem = {
  id: "t1",
  kind: "text",
  text: "Check https://github.com/xAbdoAT/MacMoji when free",
  byteSize: 50,
  contentHash: "h1",
  createdAt: NOW - 30_000,
  favorite: false,
  pinned: false,
};

const PINNED_OLD_ITEM: ClipboardItem = {
  id: "p1",
  kind: "text",
  text: "Older item pinned second",
  byteSize: 24,
  contentHash: "hp1",
  createdAt: NOW - 900_000,
  favorite: false,
  pinned: true,
  pinnedAt: NOW - 10_000,
};

const PINNED_EARLIER_ITEM: ClipboardItem = {
  id: "p2",
  kind: "link",
  text: "https://docs.rs/tauri",
  byteSize: 21,
  contentHash: "hp2",
  createdAt: NOW - 500_000,
  favorite: false,
  pinned: true,
  pinnedAt: NOW - 20_000,
};

const LINK_ITEM: ClipboardItem = {
  id: "l1",
  kind: "link",
  text: "https://github.com/xAbdoAT/MacMoji",
  byteSize: 34,
  contentHash: "h2",
  createdAt: NOW - 180_000,
  favorite: false,
  pinned: false,
};

const IMAGE_ITEM: ClipboardItem = {
  id: "i1",
  kind: "image",
  imageFile: "img_1.png",
  thumbFile: "thumb_1.png",
  width: 1366,
  height: 768,
  byteSize: 245_760,
  contentHash: "h3",
  createdAt: NOW - 7_200_000,
  favorite: false,
  pinned: false,
};

const FAV_TEXT: ClipboardItem = {
  id: "f1",
  kind: "text",
  text: "Always keep this API snippet",
  byteSize: 28,
  contentHash: "h4",
  createdAt: NOW - 86_400_000,
  favorite: true,
};

const FAV_LINK: ClipboardItem = {
  id: "f2",
  kind: "link",
  text: "https://sub.example.com/docs",
  byteSize: 28,
  contentHash: "h5",
  createdAt: NOW - 120_000,
  favorite: true,
};

const FAV_IMAGE: ClipboardItem = {
  id: "f3",
  kind: "image",
  imageFile: "img_fav.png",
  thumbFile: "thumb_fav.png",
  width: 800,
  height: 600,
  byteSize: 102_400,
  contentHash: "h6",
  createdAt: NOW - 600_000,
  favorite: true,
};

describe("clipboardHistory helpers", () => {
  it("filters History and Favorites pages independently with All/Text/Links/Images", () => {
    const history = [TEXT_ITEM, LINK_ITEM, IMAGE_ITEM];
    const favorites = [FAV_TEXT, FAV_LINK, FAV_IMAGE];

    assert.deepEqual(
      filterClipboardItems(history, favorites, "history", "all", "").map((i) => i.id),
      ["t1", "l1", "i1"]
    );
    assert.deepEqual(
      filterClipboardItems(history, favorites, "history", "text", "").map((i) => i.id),
      ["t1"]
    );
    assert.deepEqual(
      filterClipboardItems(history, favorites, "history", "link", "").map((i) => i.id),
      ["l1"]
    );
    assert.deepEqual(
      filterClipboardItems(history, favorites, "history", "image", "").map((i) => i.id),
      ["i1"]
    );

    // Favorites page sorts newest-first by createdAt and supports the same 4 filters
    assert.deepEqual(
      filterClipboardItems(history, favorites, "favorites", "all", "").map((i) => i.id),
      ["f2", "f3", "f1"]
    );
    assert.deepEqual(
      filterClipboardItems(history, favorites, "favorites", "text", "").map((i) => i.id),
      ["f1"]
    );
    assert.deepEqual(
      filterClipboardItems(history, favorites, "favorites", "link", "").map((i) => i.id),
      ["f2"]
    );
    assert.deepEqual(
      filterClipboardItems(history, favorites, "favorites", "image", "").map((i) => i.id),
      ["f3"]
    );
  });

  it("places pinned items first newest-pinned-first and partitions cleanly", () => {
    const history = [TEXT_ITEM, PINNED_EARLIER_ITEM, LINK_ITEM, PINNED_OLD_ITEM];
    const sorted = filterClipboardItems(history, [], "history", "all", "");
    assert.deepEqual(
      sorted.map((i) => i.id),
      ["p1", "p2", "t1", "l1"]
    );

    const { pinned, unpinned } = partitionPinnedHistory(sorted);
    assert.deepEqual(
      pinned.map((i) => i.id),
      ["p1", "p2"]
    );
    assert.deepEqual(
      unpinned.map((i) => i.id),
      ["t1", "l1"]
    );
  });

  it("filters items dynamically by search query across text, links, and image dimensions", () => {
    const history = [TEXT_ITEM, LINK_ITEM, IMAGE_ITEM];
    const favorites = [FAV_TEXT, FAV_LINK];

    assert.deepEqual(
      filterClipboardItems(history, favorites, "history", "all", "github macmoji").map((i) => i.id),
      ["t1", "l1"]
    );
    assert.deepEqual(
      filterClipboardItems(history, favorites, "history", "link", "github").map((i) => i.id),
      ["l1"]
    );
    assert.deepEqual(
      filterClipboardItems(history, favorites, "history", "image", "1366x768").map((i) => i.id),
      ["i1"]
    );
    assert.deepEqual(
      filterClipboardItems(history, favorites, "favorites", "all", "snippet").map((i) => i.id),
      ["f1"]
    );
    assert.equal(
      filterClipboardItems(history, favorites, "history", "all", "nonexistent").length,
      0
    );
  });

  it("extracts normalized link origin keys for favicon matching", () => {
    assert.equal(
      extractLinkOriginKey("https://Sub.Example.COM:443/path?a=1"),
      "https://sub.example.com"
    );
    assert.equal(
      extractLinkOriginKey("http://localhost:3000/home"),
      "http://localhost:3000"
    );
    assert.equal(extractLinkOriginKey("plain text"), null);
  });

  it("formats previews, image grid metadata, byte sizes, and relative timestamps", () => {
    assert.equal(formatRelativeTime(NOW - 10_000, NOW), "Just now");
    assert.equal(formatRelativeTime(NOW - 180_000, NOW), "3m ago");
    assert.equal(formatRelativeTime(NOW - 7_200_000, NOW), "2h ago");
    assert.equal(formatRelativeTime(NOW - 86_400_000, NOW), "Yesterday");

    assert.equal(formatByteSize(512), "512 B");
    assert.equal(formatByteSize(245_760), "240 KB");
    assert.equal(formatByteSize(1_572_864), "1.5 MB");

    assert.equal(clipboardPreviewText(IMAGE_ITEM), "1366 × 768");
    assert.deepEqual(formatImageGridMeta(IMAGE_ITEM, NOW), {
      size: "240 KB",
      time: "2h ago",
    });
    assert.equal(formatClipboardItemSub(IMAGE_ITEM, NOW), "240 KB · 2h ago");
    assert.equal(formatClipboardItemSub(LINK_ITEM, NOW), "Link · 3m ago");
  });

  it("stacks single-item deletions LIFO for undo toast notifications", () => {
    const stack = new ClipUndoStack();
    assert.equal(stack.push({ id: "t1", label: "clip" }), 1);
    assert.equal(stack.push({ id: "i1", label: "image" }), 2);
    assert.equal(formatClipUndoToastText("deleted", "image", stack.length), "Deleted image (2 to undo)");

    const second = stack.pop();
    assert.equal(second?.id, "i1");
    assert.equal(formatClipUndoToastText("restored", "image", stack.length), "Restored image (1 left)");

    const first = stack.pop();
    assert.equal(first?.id, "t1");
    assert.equal(formatClipUndoToastText("restored", "clip", stack.length), "Restored clip");
  });
});
