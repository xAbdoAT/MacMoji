import assert from "node:assert/strict";
import { describe, it } from "node:test";
import {
  checkHotkeyConflictError,
  DEFAULT_CLIPBOARD_HOTKEY,
  DEFAULT_HOTKEY,
  formatHotkeyDisplay,
  getHotkeyNotice,
  hotkeyFromKeyEvent,
  RISKY_HOTKEY_WARNING,
} from "../src/hotkey.ts";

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
    assert.deepEqual(altE, {
      status: "valid",
      combo: "Alt+E",
      display: "Alt + E",
    });
    assert.equal(getHotkeyNotice("Alt+E"), null);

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

  it("warns on non-reserved single-modifier combos while allowing save", () => {
    for (const [code, mods] of [
      ["KeyQ", { ctrlKey: false, altKey: true, shiftKey: false, metaKey: false }],
      ["KeyE", { ctrlKey: true, altKey: false, shiftKey: false, metaKey: false }],
    ] as const) {
      const res = hotkeyFromKeyEvent({ code, ...mods });
      assert.equal(res.status, "valid");
      if (res.status === "valid") {
        assert.equal(res.warning, RISKY_HOTKEY_WARNING);
        assert.deepEqual(getHotkeyNotice(res.combo), {
          level: "warning",
          message: RISKY_HOTKEY_WARNING,
        });
      }
    }

    assert.equal(getHotkeyNotice("Ctrl+Shift+C"), null);
    assert.equal(getHotkeyNotice("Ctrl+Alt+E"), null);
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

  it("supports the clipboard hotkey default and prevents assigning both hotkeys to the same combo", () => {
    assert.equal(DEFAULT_CLIPBOARD_HOTKEY, "Alt+V");

    const altV = hotkeyFromKeyEvent({
      code: "KeyV",
      ctrlKey: false,
      altKey: true,
      shiftKey: false,
      metaKey: false,
    });
    assert.deepEqual(altV, {
      status: "valid",
      combo: "Alt+V",
      display: "Alt + V",
    });
    assert.equal(getHotkeyNotice("Alt+V"), null);

    assert.equal(
      checkHotkeyConflictError("Alt+E", "Alt+E", "Global Hotkey"),
      "Alt+E is already used for Global Hotkey. Choose another."
    );
    assert.equal(
      checkHotkeyConflictError("Shift+Alt+V", "Alt+Shift+V", "Clipboard Hotkey"),
      "Shift+Alt+V is already used for Clipboard Hotkey. Choose another."
    );
    assert.equal(checkHotkeyConflictError("Ctrl+Shift+V", "Alt+E", "Global Hotkey"), null);
  });
});
