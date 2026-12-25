import assert from "node:assert/strict";
import { describe, it } from "node:test";
import {
  findRecentIndex,
  formatRecentUndoToastText,
  RecentUndoStack,
  removeRecentAt,
  restoreRecentAt,
} from "../src/recentUndo.ts";
import type { EmojiItem } from "../src/types.ts";

function emoji(e: string, n: string, base?: string): EmojiItem {
  return { e, base: base ?? e, n, s: n, k: n, v: [] };
}

describe("RecentUndoStack", () => {
  it("restores each fast removal in exact LIFO order back to its original position", () => {
    const stack = new RecentUndoStack();
    let list: EmojiItem[] = [
      emoji("😀", "grinning"),
      emoji("😎", "sunglasses"),
      emoji("🔥", "fire"),
      emoji("❤️", "red_heart"),
    ];

    // Rapidly remove 3 emojis from different positions
    const idx1 = findRecentIndex(list, "😎", "😎");
    stack.push({ item: list[idx1], index: idx1, shown: "😎" });
    list = removeRecentAt(list, idx1);

    const idx2 = findRecentIndex(list, "🔥", "🔥");
    stack.push({ item: list[idx2], index: idx2, shown: "🔥" });
    list = removeRecentAt(list, idx2);

    const idx3 = findRecentIndex(list, "😀", "😀");
    stack.push({ item: list[idx3], index: idx3, shown: "😀" });
    list = removeRecentAt(list, idx3);

    assert.deepEqual(list.map((i) => i.e), ["❤️"]);
    assert.equal(stack.length, 3);
    assert.equal(formatRecentUndoToastText("removed", "😀", stack.length), "Removed 😀 (3 to undo)");

    // Undo each one step by step
    const undo1 = stack.pop()!;
    list = restoreRecentAt(list, undo1);
    assert.deepEqual(list.map((i) => i.e), ["😀", "❤️"]);
    assert.equal(formatRecentUndoToastText("restored", undo1.shown, stack.length), "Restored 😀 (2 left)");

    const undo2 = stack.pop()!;
    list = restoreRecentAt(list, undo2);
    assert.deepEqual(list.map((i) => i.e), ["😀", "🔥", "❤️"]);
    assert.equal(formatRecentUndoToastText("restored", undo2.shown, stack.length), "Restored 🔥 (1 left)");

    const undo3 = stack.pop()!;
    list = restoreRecentAt(list, undo3);
    assert.deepEqual(list.map((i) => i.e), ["😀", "😎", "🔥", "❤️"]);
    assert.equal(formatRecentUndoToastText("restored", undo3.shown, stack.length), "Restored 😎");
    assert.equal(stack.length, 0);
  });

  it("handles removing all items down to empty and restoring them cleanly", () => {
    const stack = new RecentUndoStack();
    let list: EmojiItem[] = [emoji("👍🏽", "thumbs_up", "👍"), emoji("🎉", "tada")];

    for (const [base, shown] of [
      ["👍", "👍🏽"],
      ["🎉", "🎉"],
    ]) {
      const idx = findRecentIndex(list, base, shown);
      stack.push({ item: list[idx], index: idx, shown });
      list = removeRecentAt(list, idx);
    }

    assert.equal(list.length, 0);
    while (stack.length > 0) {
      list = restoreRecentAt(list, stack.pop()!);
    }
    assert.deepEqual(list.map((i) => i.e), ["👍🏽", "🎉"]);
  });

  it("clears pending undo entries cleanly", () => {
    const stack = new RecentUndoStack();
    stack.push({ item: emoji("😀", "grinning"), index: 0, shown: "😀" });
    stack.clear();
    assert.equal(stack.length, 0);
    assert.equal(stack.pop(), undefined);
  });
});
