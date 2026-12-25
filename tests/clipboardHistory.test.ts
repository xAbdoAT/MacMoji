import assert from "node:assert/strict";
import { describe, it } from "node:test";
import {
  clipboardPreviewText,
  filterClipboardItems,
  formatByteSize,
  formatClipboardItemSub,
  formatRelativeTime,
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
};

const LINK_ITEM: ClipboardItem = {
  id: "l1",
  kind: "link",
  text: "https://github.com/xAbdoAT/MacMoji",
  byteSize: 34,
  contentHash: "h2",
  createdAt: NOW - 180_000,
  favorite: false,
};

const IMAGE_ITEM: ClipboardItem = {
  id: "i1",
  kind: "image",
  imageFile: "img_1.png",
  thumbFile: "thumb_1.png",
  width: 1920,
  height: 1080,
  byteSize: 245_760,
  contentHash: "h3",
  createdAt: NOW - 7_200_000,
  favorite: false,
};

const FAV_ITEM: ClipboardItem = {
  id: "f1",
  kind: "text",
  text: "Always keep this API snippet",
  byteSize: 28,
  contentHash: "h4",
  createdAt: NOW - 86_400_000,
  favorite: true,
};

describe("clipboardHistory helpers", () => {
  it("separates All/Text/Links/Images history from Favorites cleanly", () => {
    const history = [TEXT_ITEM, LINK_ITEM, IMAGE_ITEM];
    const favorites = [FAV_ITEM];

    assert.deepEqual(
      filterClipboardItems(history, favorites, "all", "").map((i) => i.id),
      ["t1", "l1", "i1"]
    );
    assert.deepEqual(
      filterClipboardItems(history, favorites, "text", "").map((i) => i.id),
      ["t1"]
    );
    assert.deepEqual(
      filterClipboardItems(history, favorites, "link", "").map((i) => i.id),
      ["l1"]
    );
    assert.deepEqual(
      filterClipboardItems(history, favorites, "image", "").map((i) => i.id),
      ["i1"]
    );
    assert.deepEqual(
      filterClipboardItems(history, favorites, "favorites", "").map((i) => i.id),
      ["f1"]
    );
  });

  it("filters items dynamically by search query across text, links, and image dimensions", () => {
    const history = [TEXT_ITEM, LINK_ITEM, IMAGE_ITEM];
    const favorites = [FAV_ITEM];

    assert.deepEqual(
      filterClipboardItems(history, favorites, "all", "github macmoji").map((i) => i.id),
      ["t1", "l1"]
    );
    assert.deepEqual(
      filterClipboardItems(history, favorites, "link", "github").map((i) => i.id),
      ["l1"]
    );
    assert.deepEqual(
      filterClipboardItems(history, favorites, "image", "1920x1080").map((i) => i.id),
      ["i1"]
    );
    assert.deepEqual(
      filterClipboardItems(history, favorites, "favorites", "snippet").map((i) => i.id),
      ["f1"]
    );
    assert.equal(filterClipboardItems(history, favorites, "all", "nonexistent").length, 0);
  });

  it("formats previews, byte sizes, and relative timestamps cleanly", () => {
    assert.equal(formatRelativeTime(NOW - 10_000, NOW), "Just now");
    assert.equal(formatRelativeTime(NOW - 180_000, NOW), "3m ago");
    assert.equal(formatRelativeTime(NOW - 7_200_000, NOW), "2h ago");
    assert.equal(formatRelativeTime(NOW - 86_400_000, NOW), "Yesterday");

    assert.equal(formatByteSize(512), "512 B");
    assert.equal(formatByteSize(245_760), "240 KB");
    assert.equal(formatByteSize(1_572_864), "1.5 MB");

    assert.equal(clipboardPreviewText(IMAGE_ITEM), "Image · 1920 × 1080");
    assert.equal(formatClipboardItemSub(IMAGE_ITEM, NOW), "Image · 240 KB · 2h ago");
    assert.equal(formatClipboardItemSub(LINK_ITEM, NOW), "Link · 3m ago");
  });
});
