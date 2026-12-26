export const DEFAULT_HOTKEY = "Alt+E";
export const DEFAULT_CLIPBOARD_HOTKEY = "Alt+V";
export const RISKY_HOTKEY_WARNING = "This may clash with shortcuts inside apps";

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

const RESERVED_EDITING_CTRL_KEYS = new Set([
  "A",
  "C",
  "F",
  "N",
  "P",
  "S",
  "V",
  "W",
  "X",
  "Y",
  "Z",
]);
const RESERVED_WIN_KEYS = new Set(["Tab", "D", "E", "L", "R", "V", ".", ";"]);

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

export interface HotkeyNotice {
  level: "error" | "warning";
  message: string;
}

export type HotkeyCaptureResult =
  | { status: "pending"; preview: string }
  | { status: "cancel" }
  | { status: "valid"; combo: string; display: string; warning?: string }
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

export function formatModifierPrefix(
  ev: Pick<HotkeyInputEvent, "ctrlKey" | "altKey" | "shiftKey" | "metaKey">
): string {
  const mods: string[] = [];
  if (ev.ctrlKey) mods.push("Ctrl");
  if (ev.altKey) mods.push("Alt");
  if (ev.shiftKey) mods.push("Shift");
  if (ev.metaKey) mods.push("Win");
  return mods.length > 0 ? `${mods.join(" + ")} + ...` : "Press shortcut...";
}

export function isReservedModifiersAndKey(
  ev: Pick<HotkeyInputEvent, "ctrlKey" | "altKey" | "shiftKey" | "metaKey">,
  key: string
): boolean {
  const isSingleCtrl = ev.ctrlKey && !ev.altKey && !ev.shiftKey && !ev.metaKey;
  const isSingleAlt = !ev.ctrlKey && ev.altKey && !ev.shiftKey && !ev.metaKey;
  const isSingleWin = !ev.ctrlKey && !ev.altKey && !ev.shiftKey && ev.metaKey;

  return (
    (isSingleCtrl && RESERVED_EDITING_CTRL_KEYS.has(key)) ||
    (isSingleAlt && (key === "Tab" || key === "F4")) ||
    (isSingleWin && RESERVED_WIN_KEYS.has(key)) ||
    (ev.ctrlKey && ev.altKey && !ev.shiftKey && !ev.metaKey && key === "Delete")
  );
}

export function isRiskyModifiersAndKey(
  ev: Pick<HotkeyInputEvent, "ctrlKey" | "altKey" | "shiftKey" | "metaKey">,
  key: string
): boolean {
  const modCount =
    Number(ev.ctrlKey) + Number(ev.altKey) + Number(ev.shiftKey) + Number(ev.metaKey);
  return modCount === 1 && !isReservedModifiersAndKey(ev, key);
}

export function parseHotkeyString(hotkey: string): {
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
  key: string | null;
} {
  let ctrlKey = false;
  let altKey = false;
  let shiftKey = false;
  let metaKey = false;
  let key: string | null = null;

  for (const raw of hotkey.split("+")) {
    const tok = raw.trim().toLowerCase();
    if (!tok) continue;
    if (tok === "ctrl" || tok === "control") ctrlKey = true;
    else if (tok === "alt" || tok === "option") altKey = true;
    else if (tok === "shift") shiftKey = true;
    else if (tok === "win" || tok === "super" || tok === "meta" || tok === "cmd") metaKey = true;
    else if (tok.length === 1 && /^[a-z0-9]$/.test(tok)) key = tok.toUpperCase();
    else if (/^f([1-9]|1[0-2])$/.test(tok)) key = tok.toUpperCase();
    else if (tok === "space") key = "Space";
    else if (tok === "tab") key = "Tab";
    else if (tok === "enter" || tok === "return") key = "Enter";
    else if (tok === "backspace") key = "Backspace";
    else if (tok === "insert") key = "Insert";
    else if (tok === "delete" || tok === "del") key = "Delete";
    else if (tok === "home") key = "Home";
    else if (tok === "end") key = "End";
    else if (tok === "pageup") key = "PageUp";
    else if (tok === "pagedown") key = "PageDown";
    else if (tok === "up" || tok === "arrowup") key = "Up";
    else if (tok === "down" || tok === "arrowdown") key = "Down";
    else if (tok === "left" || tok === "arrowleft") key = "Left";
    else if (tok === "right" || tok === "arrowright") key = "Right";
    else if (tok === "esc" || tok === "escape") key = "Escape";
    else key = raw.trim();
  }

  return { ctrlKey, altKey, shiftKey, metaKey, key };
}

export function isDefaultHotkey(hotkey: string): boolean {
  return areSameHotkey(hotkey, DEFAULT_HOTKEY) || areSameHotkey(hotkey, DEFAULT_CLIPBOARD_HOTKEY);
}

export function getHotkeyNotice(hotkey: string): HotkeyNotice | null {
  const parsed = parseHotkeyString(hotkey);
  if (!parsed.key || (!parsed.ctrlKey && !parsed.altKey && !parsed.metaKey)) {
    return null;
  }
  if (isReservedModifiersAndKey(parsed, parsed.key)) {
    return {
      level: "error",
      message: `${hotkey} conflicts with a standard system or editing shortcut — consider choosing another.`,
    };
  }
  if (!isDefaultHotkey(hotkey) && isRiskyModifiersAndKey(parsed, parsed.key)) {
    return {
      level: "warning",
      message: RISKY_HOTKEY_WARNING,
    };
  }
  return null;
}

export function areSameHotkey(a: string, b: string): boolean {
  const pa = parseHotkeyString(a);
  const pb = parseHotkeyString(b);
  if (!pa.key || !pb.key) {
    return a.trim().toLowerCase() === b.trim().toLowerCase();
  }
  return (
    pa.ctrlKey === pb.ctrlKey &&
    pa.altKey === pb.altKey &&
    pa.shiftKey === pb.shiftKey &&
    pa.metaKey === pb.metaKey &&
    pa.key.toLowerCase() === pb.key.toLowerCase()
  );
}

export function checkHotkeyConflictError(
  candidateCombo: string,
  otherCombo: string,
  otherLabel: string
): string | null {
  if (areSameHotkey(candidateCombo, otherCombo)) {
    return `${candidateCombo} is already used for ${otherLabel}. Choose another.`;
  }
  return null;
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

  if (isReservedModifiersAndKey(ev, key)) {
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
  const result: HotkeyCaptureResult = {
    status: "valid",
    combo,
    display: parts.join(" + "),
  };
  if (!isDefaultHotkey(combo) && isRiskyModifiersAndKey(ev, key)) {
    result.warning = RISKY_HOTKEY_WARNING;
  }
  return result;
}
