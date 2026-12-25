import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { DEFAULT_HOTKEY, formatHotkeyDisplay, hotkeyFromKeyEvent } from "../src/hotkey.ts";

describe("hotkey capture validation", () => {
  it("builds normalized shortcut strings and display labels", () => {
    assert.equal(DEFAULT_HOTKEY, "Alt+E");
    assert.equal(formatHotkeyDisplay("Ctrl+Shift+Space"), "Ctrl + Shift + Space");

    const altE = hotkeyFromKeyEvent({
      code: "KeyE",
      ctrlKey: false,
      altKey: true,
      shiftKey: false,
      metaKey: false,
    });
    assert.deepEqual(altE, { status: "valid", combo: "Alt+E", display: "Alt + E" });

    const ctrlShiftSpace = hotkeyFromKeyEvent({
      code: "Space",
      ctrlKey: true,
      altKey: false,
      shiftKey: true,
      metaKey: false,
    });
    assert.deepEqual(ctrlShiftSpace, {
      status: "valid",
      combo: "Ctrl+Shift+Space",
      display: "Ctrl + Shift + Space",
    });
  });

  it("handles cancel and modifier-only pending state", () => {
    assert.deepEqual(
      hotkeyFromKeyEvent({
        code: "Escape",
        ctrlKey: false,
        altKey: false,
        shiftKey: false,
        metaKey: false,
      }),
      { status: "cancel" }
    );

    assert.deepEqual(
      hotkeyFromKeyEvent({
        code: "ControlLeft",
        ctrlKey: true,
        altKey: true,
        shiftKey: false,
        metaKey: false,
      }),
      { status: "pending", preview: "Ctrl + Alt + ..." }
    );
  });

  it("rejects unmodified, shift-only, Escape combos, and OS-reserved shortcuts", () => {
    const bare = hotkeyFromKeyEvent({
      code: "KeyE",
      ctrlKey: false,
      altKey: false,
      shiftKey: false,
      metaKey: false,
    });
    assert.equal(bare.status, "invalid");

    const shiftOnly = hotkeyFromKeyEvent({
      code: "KeyE",
      ctrlKey: false,
      altKey: false,
      shiftKey: true,
      metaKey: false,
    });
    assert.equal(shiftOnly.status, "invalid");

    const altF4 = hotkeyFromKeyEvent({
      code: "F4",
      ctrlKey: false,
      altKey: true,
      shiftKey: false,
      metaKey: false,
    });
    assert.equal(altF4.status, "invalid");

    for (const [combo, code, mods] of [
      ["Ctrl+C", "KeyC", { ctrlKey: true, altKey: false, shiftKey: false, metaKey: false }],
      ["Ctrl+V", "KeyV", { ctrlKey: true, altKey: false, shiftKey: false, metaKey: false }],
      ["Ctrl+X", "KeyX", { ctrlKey: true, altKey: false, shiftKey: false, metaKey: false }],
      ["Ctrl+A", "KeyA", { ctrlKey: true, altKey: false, shiftKey: false, metaKey: false }],
      ["Ctrl+Z", "KeyZ", { ctrlKey: true, altKey: false, shiftKey: false, metaKey: false }],
      ["Ctrl+Y", "KeyY", { ctrlKey: true, altKey: false, shiftKey: false, metaKey: false }],
      ["Ctrl+S", "KeyS", { ctrlKey: true, altKey: false, shiftKey: false, metaKey: false }],
      ["Win+V", "KeyV", { ctrlKey: false, altKey: false, shiftKey: false, metaKey: true }],
    ] as const) {
      const res = hotkeyFromKeyEvent({ code, ...mods });
      assert.equal(res.status, "invalid", `${combo} should be rejected`);
    }

    const ctrlShiftC = hotkeyFromKeyEvent({
      code: "KeyC",
      ctrlKey: true,
      altKey: false,
      shiftKey: true,
      metaKey: false,
    });
    assert.deepEqual(ctrlShiftC, {
      status: "valid",
      combo: "Ctrl+Shift+C",
      display: "Ctrl + Shift + C",
    });
  });
});
