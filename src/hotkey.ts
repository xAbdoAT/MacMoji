export const DEFAULT_HOTKEY = "Alt+E";

const MODIFIER_CODES = new Set([
  "ControlLeft",
  "ControlRight",
  "AltLeft",
  "AltRight",
  "ShiftLeft",
  "ShiftRight",
  "MetaLeft",
  "MetaRight",
  "OSLeft",
  "OSRight",
]);

const CODE_LABELS: Record<string, string> = {
  Space: "Space",
  Tab: "Tab",
  Enter: "Enter",
  Backspace: "Backspace",
  Insert: "Insert",
  Delete: "Delete",
  Home: "Home",
  End: "End",
  PageUp: "PageUp",
  PageDown: "PageDown",
  ArrowUp: "Up",
  ArrowDown: "Down",
  ArrowLeft: "Left",
  ArrowRight: "Right",
  Semicolon: ";",
  Equal: "=",
  Comma: ",",
  Minus: "-",
  Period: ".",
  Slash: "/",
  Backquote: "`",
  BracketLeft: "[",
  Backslash: "\\",
  BracketRight: "]",
  Quote: "'",
  Escape: "Escape",
};

export interface HotkeyInputEvent {
  code: string;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
}

export type HotkeyCaptureResult =
  | { status: "pending"; preview: string }
  | { status: "cancel" }
  | { status: "valid"; combo: string; display: string }
  | { status: "invalid"; error: string };

export function codeToKeyToken(code: string): string | null {
  if (!code || MODIFIER_CODES.has(code)) return null;
  if (/^Key[A-Z]$/.test(code)) return code.slice(3);
  if (/^Digit[0-9]$/.test(code)) return code.slice(5);
  if (/^F([1-9]|1[0-2])$/.test(code)) return code;
  return CODE_LABELS[code] || null;
}

export function formatHotkeyDisplay(hotkey: string): string {
  return hotkey
    .split("+")
    .map((p) => p.trim())
    .filter(Boolean)
    .join(" + ");
}

export function formatModifierPrefix(ev: Pick<HotkeyInputEvent, "ctrlKey" | "altKey" | "shiftKey" | "metaKey">): string {
  const mods: string[] = [];
  if (ev.ctrlKey) mods.push("Ctrl");
  if (ev.altKey) mods.push("Alt");
  if (ev.shiftKey) mods.push("Shift");
  if (ev.metaKey) mods.push("Win");
  return mods.length > 0 ? `${mods.join(" + ")} + ...` : "Press shortcut...";
}

export function hotkeyFromKeyEvent(ev: HotkeyInputEvent): HotkeyCaptureResult {
  const hasPrimaryModifier = ev.ctrlKey || ev.altKey || ev.metaKey;

  if (ev.code === "Escape" && !hasPrimaryModifier && !ev.shiftKey) {
    return { status: "cancel" };
  }

  if (MODIFIER_CODES.has(ev.code)) {
    return { status: "pending", preview: formatModifierPrefix(ev) };
  }

  const key = codeToKeyToken(ev.code);
  if (!key) {
    return { status: "invalid", error: "That key is not supported for global shortcuts." };
  }

  if (key === "Escape") {
    return { status: "invalid", error: "Escape is reserved to close the picker." };
  }

  if (!hasPrimaryModifier) {
    return {
      status: "invalid",
      error: "Include Ctrl, Alt, or Win so normal typing still works.",
    };
  }

  const isSingleCtrl = ev.ctrlKey && !ev.altKey && !ev.shiftKey && !ev.metaKey;
  const isSingleAlt = !ev.ctrlKey && ev.altKey && !ev.shiftKey && !ev.metaKey;
  const isSingleWin = !ev.ctrlKey && !ev.altKey && !ev.shiftKey && ev.metaKey;
  const reservedEditingCtrlKeys = new Set(["A", "C", "F", "N", "P", "S", "V", "W", "X", "Y", "Z"]);
  const reservedWinKeys = new Set(["Tab", "D", "E", "L", "R", "V", ".", ";"]);

  if (
    (isSingleCtrl && reservedEditingCtrlKeys.has(key)) ||
    (isSingleAlt && (key === "Tab" || key === "F4")) ||
    (isSingleWin && reservedWinKeys.has(key)) ||
    (ev.ctrlKey && ev.altKey && !ev.shiftKey && !ev.metaKey && key === "Delete")
  ) {
    return {
      status: "invalid",
      error: `${[ev.ctrlKey ? "Ctrl" : "", ev.altKey ? "Alt" : "", ev.metaKey ? "Win" : "", key].filter(Boolean).join("+")} is a reserved system or editing shortcut. Choose another.`,
    };
  }

  const parts: string[] = [];
  if (ev.ctrlKey) parts.push("Ctrl");
  if (ev.altKey) parts.push("Alt");
  if (ev.shiftKey) parts.push("Shift");
  if (ev.metaKey) parts.push("Win");
  parts.push(key);

  const combo = parts.join("+");
  return {
    status: "valid",
    combo,
    display: parts.join(" + "),
  };
}
