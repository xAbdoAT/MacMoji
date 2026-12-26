import "./styles.css";
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { CATEGORY_ICONS, UI_ICONS } from "./icons.ts";
import {
  checkHotkeyConflictError,
  DEFAULT_CLIPBOARD_HOTKEY,
  DEFAULT_HOTKEY,
  formatHotkeyDisplay,
  getHotkeyNotice,
  hotkeyFromKeyEvent,
  type HotkeyNotice,
} from "./hotkey.ts";
import {
  clipItemShortLabel,
  clipboardPreviewText,
  ClipUndoStack,
  extractLinkOriginKey,
  filterClipboardItems,
  formatClipboardItemSub,
  formatClipUndoToastText,
  formatImageGridMeta,
  partitionPinnedHistory,
} from "./clipboardHistory.ts";
import { renderReleaseNotesHtml } from "./markdown.ts";
import {
  findRecentIndex,
  formatRecentUndoToastText,
  RecentUndoStack,
  removeRecentAt,
  restoreRecentAt,
} from "./recentUndo.ts";
import { searchCatalog } from "./search.ts";
import { resolveAppUpdateUiState } from "./updateStatus.ts";
import type {
  AppUpdateProgress,
  AppUpdateStatus,
  ClipboardHistoryPayload,
  ClipboardItem,
  ClipFilter,
  ClipPage,
  EmojiCategory,
  EmojiItem,
  FaviconReadyPayload,
  FontPackProgress,
  FontPackStatus,
  InitialData,
  PickerShownPayload,
  SelectResponse,
} from "./types.ts";
import smokedIconUrl from "../src-tauri/icons/variants/smoked.png";
import pearlIconUrl from "../src-tauri/icons/variants/pearl.png";

const COLS = 8;
const SKIN_SAMPLE_EMOJI = ["👋", "👋🏻", "👋🏼", "👋🏽", "👋🏾", "👋🏿"];

type PickerView = "emoji" | "clipboard";
type HotkeySlot = "main" | "clipboard";

let catalog: EmojiCategory[] = [];
let recent: EmojiItem[] = [];
let skinPrefs: Record<string, string> = {};
let activeView: PickerView = "emoji";
let activeTab = "smileys";
let clipPage: ClipPage = "history";
let clipHistoryFilter: ClipFilter = "all";
let clipFavFilter: ClipFilter = "all";
let clipHistory: ClipboardItem[] = [];
let clipFavorites: ClipboardItem[] = [];
let clipboardPaused = false;
let fetchLinkIcons = true;
let clipboardTrailingSpace = true;
let clipFavicons: Record<string, string> = {};
let clipRows: HTMLElement[] = [];
let clipFocusedIndex = -1;
let isLight = false;
let appIcon: "smoked" | "pearl" = "pearl";
let isWin11 = false;
let win10Blur = false;
let alwaysOnTop = true;
let showPreviewBar = false;
let restoreClipboard = true;
let defaultSkinTone = 0;
let startupEnabled = true;
let hasHdFont = false;
let positionMode = "bottom-right";
let appVersion = "1.0.0";
let autoCheckUpdates = true;
let notifyOnUpdate = true;
let activeHotkey = DEFAULT_HOTKEY;
let activeClipboardHotkey = DEFAULT_CLIPBOARD_HOTKEY;
let hotkeyWarning: string | null = null;
const hotkeyTransientErrors: Record<HotkeySlot, string | null> = {
  main: null,
  clipboard: null,
};
let selectionMode: "paste" | "copy-only" = "paste";
let updateBusy = false;
let settingsOpen = false;
let recordingSlot: HotkeySlot | null = null;
let hotkeySubmitting = false;
let hotkeyBlurArmed = false;
let hotkeyArmTimer: number | null = null;
let ignoreScrollUntil = 0;

const recentUndoStack = new RecentUndoStack();
const clipUndoStack = new ClipUndoStack();
let activeUndoKind: "recent" | "clipboard" = "recent";
let recentIpcChain: Promise<void> = Promise.resolve();
let recentSyncPending = 0;

let renderedButtons: HTMLButtonElement[] = [];
let focusedIndex = -1;
let toastTimer: number | null = null;
let lastToastedUpdateVersion: string | null = null;

const pickerCard = document.getElementById("picker-card") as HTMLDivElement;
const topbar = document.getElementById("topbar") as HTMLElement;
const scrollArea = document.getElementById("scroll-area") as HTMLElement;
const clipboardView = document.getElementById("clipboard-view") as HTMLElement;
const clipBackBtn = document.getElementById("clip-back-btn") as HTMLButtonElement;
const clipFiltersEl = document.getElementById("clip-filters") as HTMLDivElement;
const clipFavNavBtn = document.getElementById("clip-favorites-nav-btn") as HTMLButtonElement;
const clipPausedBanner = document.getElementById("clip-paused-banner") as HTMLDivElement;
const clipResumeBtn = document.getElementById("clip-resume-btn") as HTMLButtonElement;
const clipboardList = document.getElementById("clipboard-list") as HTMLDivElement;
const tabbar = document.getElementById("tabbar") as HTMLElement;
const previewBar = document.getElementById("preview-bar") as HTMLElement;
const settingsPanel = document.getElementById("settings-panel") as HTMLElement;
const searchInput = document.getElementById("search-input") as HTMLInputElement;
const clearBtn = document.getElementById("clear-btn") as HTMLButtonElement;
const backBtn = document.getElementById("back-btn") as HTMLButtonElement;
const settingsBtn = document.getElementById("settings-btn") as HTMLButtonElement;
const settingsIconSlot = document.getElementById("settings-icon-slot") as HTMLSpanElement;
const updateDot = document.getElementById("update-dot") as HTMLSpanElement;
const settingsDoneBtn = document.getElementById("settings-done-btn") as HTMLButtonElement;
const closeBtn = document.getElementById("close-btn") as HTMLButtonElement;
const previewThumb = document.getElementById("preview-thumb") as HTMLDivElement;
const previewName = document.getElementById("preview-name") as HTMLDivElement;
const previewSub = document.getElementById("preview-sub") as HTMLDivElement;
const skinPopover = document.getElementById("skin-popover") as HTMLDivElement;
const toastEl = document.getElementById("toast") as HTMLDivElement;

const packSub = document.getElementById("pack-sub") as HTMLSpanElement;
const packInstallBtn = document.getElementById("pack-install-btn") as HTMLButtonElement;
const packUpdateBtn = document.getElementById("pack-update-btn") as HTMLButtonElement;
const packInstalledPill = document.getElementById("pack-installed-pill") as HTMLSpanElement;
const packTrashBtn = document.getElementById("pack-trash-btn") as HTMLButtonElement;
const packProgressWrap = document.getElementById("pack-progress-wrap") as HTMLDivElement;
const packProgressFill = document.getElementById("pack-progress-fill") as HTMLDivElement;
const packProgressMsg = document.getElementById("pack-progress-msg") as HTMLSpanElement;
const packProgressPct = document.getElementById("pack-progress-pct") as HTMLSpanElement;
const packRestartBanner = document.getElementById("pack-restart-banner") as HTMLDivElement;
const packRestartNowBtn = document.getElementById("pack-restart-now-btn") as HTMLButtonElement;
const packRestartLaterBtn = document.getElementById("pack-restart-later-btn") as HTMLButtonElement;

const skinSwatchRow = document.getElementById("skin-swatch-row") as HTMLDivElement;
const themeSeg = document.getElementById("theme-seg") as HTMLDivElement;
const iconSeg = document.getElementById("icon-seg") as HTMLDivElement;
const glassSeg = document.getElementById("glass-seg") as HTMLDivElement;
const posSeg = document.getElementById("pos-seg") as HTMLDivElement;
const posHotkeySub = document.getElementById("pos-hotkey-sub") as HTMLSpanElement;
const hotkeyWarnBtn = document.getElementById("hotkey-warn-btn") as HTMLButtonElement;
const hotkeyRecordBtn = document.getElementById("hotkey-record-btn") as HTMLButtonElement;
const hotkeyResetBtn = document.getElementById("hotkey-reset-btn") as HTMLButtonElement;
const hotkeyErrorEl = document.getElementById("hotkey-error") as HTMLDivElement;
const clipHotkeyWarnBtn = document.getElementById("clip-hotkey-warn-btn") as HTMLButtonElement;
const clipHotkeyRecordBtn = document.getElementById("clip-hotkey-record-btn") as HTMLButtonElement;
const clipHotkeyResetBtn = document.getElementById("clip-hotkey-reset-btn") as HTMLButtonElement;
const clipHotkeyErrorEl = document.getElementById("clip-hotkey-error") as HTMLDivElement;
const toggleClipPaused = document.getElementById("toggle-clip-paused") as HTMLInputElement;
const toggleFetchFavicons = document.getElementById("toggle-fetch-favicons") as HTMLInputElement;
const toggleClipTrailingSpace = document.getElementById(
  "toggle-clip-trailing-space"
) as HTMLInputElement;
const clearClipHistoryBtn = document.getElementById("clear-clip-history-btn") as HTMLButtonElement;
const selectionModeSeg = document.getElementById("selection-mode-seg") as HTMLDivElement;
const restoreClipRow = document.getElementById("restore-clip-row") as HTMLDivElement;
const restoreClipSub = document.getElementById("restore-clip-sub") as HTMLSpanElement;
const win10GlassRow = document.getElementById("win10-glass-row") as HTMLDivElement;
const togglePreviewBar = document.getElementById("toggle-preview-bar") as HTMLInputElement;
const toggleAlwaysOnTop = document.getElementById("toggle-always-on-top") as HTMLInputElement;
const toggleRestoreClip = document.getElementById("toggle-restore-clip") as HTMLInputElement;
const toggleStartup = document.getElementById("toggle-startup") as HTMLInputElement;
const toggleAutoUpdate = document.getElementById("toggle-auto-update") as HTMLInputElement;
const toggleNotifyUpdate = document.getElementById("toggle-notify-update") as HTMLInputElement;
const appUpdateTitle = document.getElementById("app-update-title") as HTMLSpanElement;
const appUpdateSub = document.getElementById("app-update-sub") as HTMLSpanElement;
const appCheckBtn = document.getElementById("app-check-btn") as HTMLButtonElement;
const appInstallBtn = document.getElementById("app-install-btn") as HTMLButtonElement;
const appUpdateNotesWrap = document.getElementById("app-update-notes-wrap") as HTMLDivElement;
const appUpdateNotes = document.getElementById("app-update-notes") as HTMLDivElement;
const appUpdateProgressWrap = document.getElementById("app-update-progress-wrap") as HTMLDivElement;
const appUpdateProgressFill = document.getElementById("app-update-progress-fill") as HTMLDivElement;
const appUpdateProgressMsg = document.getElementById("app-update-progress-msg") as HTMLSpanElement;
const appUpdateProgressPct = document.getElementById("app-update-progress-pct") as HTMLSpanElement;
const clearRecentBtn = document.getElementById("clear-recent-btn") as HTMLButtonElement;

(document.getElementById("search-icon-slot") as HTMLElement).innerHTML = UI_ICONS.search;
(document.getElementById("clear-icon-slot") as HTMLElement).innerHTML = UI_ICONS.clear;
backBtn.innerHTML = UI_ICONS.backspace;
settingsIconSlot.innerHTML = UI_ICONS.gear;
closeBtn.innerHTML = UI_ICONS.close;
packTrashBtn.innerHTML = UI_ICONS.trash;
hotkeyWarnBtn.innerHTML = UI_ICONS.warnTriangle;
clipHotkeyWarnBtn.innerHTML = UI_ICONS.warnTriangle;
(document.getElementById("clip-back-icon-slot") as HTMLElement).innerHTML = UI_ICONS.chevronLeft;
(document.getElementById("clip-fav-nav-icon") as HTMLElement).innerHTML = UI_ICONS.starFilled;
(document.getElementById("icon-preview-smoked") as HTMLImageElement).src = smokedIconUrl;
(document.getElementById("icon-preview-pearl") as HTMLImageElement).src = pearlIconUrl;

// Safe window dragging ONLY on empty topbar background so buttons always click reliably
topbar.addEventListener("mousedown", (e) => {
  if (e.button !== 0) return;
  const target = e.target as HTMLElement | null;
  if (target && target.closest("button, input, .search-wrap")) return;
  getCurrentWindow().startDragging().catch(() => {});
});

function emojiToHexKey(str: string): string {
  const parts: string[] = [];
  for (const ch of str) {
    const cp = ch.codePointAt(0);
    if (cp !== undefined) {
      parts.push(cp.toString(16));
    }
  }
  return `${parts.join("-")}.png`;
}

const urlCache = new Map<string, string>();
function getEmojiImageUrl(emojiStr: string): string {
  let cached = urlCache.get(emojiStr);
  if (!cached) {
    cached = convertFileSrc(emojiToHexKey(emojiStr), "emoji");
    urlCache.set(emojiStr, cached);
  }
  return cached;
}

function getClipboardImageUrl(assetName: string): string {
  return convertFileSrc(assetName, "clipboard");
}

function getFaviconImageUrl(assetName: string): string {
  return convertFileSrc(assetName, "favicon");
}

function setLinkThumbVisual(thumb: HTMLElement, originKey: string | null) {
  thumb.innerHTML = "";
  const fname = fetchLinkIcons && originKey ? clipFavicons[originKey] : undefined;
  if (fname) {
    const img = document.createElement("img");
    img.className = "clip-favicon-img";
    img.src = getFaviconImageUrl(fname);
    img.alt = "";
    img.draggable = false;
    img.decoding = "async";
    img.onerror = () => {
      thumb.innerHTML = UI_ICONS.clipLink;
    };
    thumb.appendChild(img);
  } else {
    thumb.innerHTML = UI_ICONS.clipLink;
  }
}

function applyFaviconsToVisibleRows(originKeys?: string[]) {
  const targets = originKeys ? new Set(originKeys) : null;
  clipboardList
    .querySelectorAll<HTMLElement>(".clip-thumb[data-favicon-origin]")
    .forEach((thumb) => {
      const origin = thumb.dataset.faviconOrigin || "";
      if (!targets || targets.has(origin)) {
        setLinkThumbVisual(thumb, origin || null);
      }
    });
}

function createEmojiVisual(emojiStr: string, eager = false): HTMLElement {
  if (hasHdFont) {
    const img = document.createElement("img");
    img.className = "emoji-img";
    img.src = getEmojiImageUrl(emojiStr);
    img.alt = emojiStr;
    img.draggable = false;
    img.decoding = "async";
    img.loading = eager ? "eager" : "lazy";
    img.onerror = () => {
      const span = document.createElement("span");
      span.className = "emoji-glyph";
      span.textContent = emojiStr;
      img.replaceWith(span);
    };
    return img;
  }
  const span = document.createElement("span");
  span.className = "emoji-glyph";
  span.textContent = emojiStr;
  return span;
}

function getDisplayEmoji(item: EmojiItem): string {
  const base = item.base || item.e;
  if (skinPrefs[base]) return skinPrefs[base];
  if (defaultSkinTone > 0 && item.v && item.v.length >= defaultSkinTone) {
    return item.v[defaultSkinTone - 1];
  }
  return item.e;
}

function clearToastEl() {
  if (toastTimer !== null) {
    window.clearTimeout(toastTimer);
    toastTimer = null;
  }
  toastEl.classList.remove("show", "interactive");
}

function enqueueRecentIpc<T>(task: () => Promise<T>): Promise<T | null> {
  recentSyncPending++;
  const run = recentIpcChain.then(task);
  recentIpcChain = run.then(
    () => undefined,
    () => undefined
  );
  return run
    .catch(() => null)
    .finally(() => {
      recentSyncPending = Math.max(0, recentSyncPending - 1);
    });
}

function showToast(msg: string) {
  toastEl.classList.remove("interactive");
  toastEl.textContent = msg;
  toastEl.classList.add("show");
  if (toastTimer !== null) window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => {
    toastEl.classList.remove("show");
  }, 1500);
}

function clearAllUndoState() {
  recentUndoStack.clear();
  if (clipUndoStack.length > 0) {
    clipUndoStack.clear();
    invoke("clear_clipboard_undo").catch(() => {});
  }
  clearToastEl();
}

async function handleUndoClipDeletion() {
  const entry = clipUndoStack.pop();
  if (!entry) return;

  const updated = await invoke<ClipboardHistoryPayload>("restore_deleted_clipboard_item", {
    id: entry.id,
  }).catch(() => null);
  if (updated) {
    clipHistory = updated.history;
    clipFavorites = updated.favorites;
    if (activeView === "clipboard" && !settingsOpen) {
      renderClipboardView();
    }
  }

  if (clipUndoStack.length > 0) {
    renderUndoToast(
      "clipboard",
      formatClipUndoToastText("restored", entry.label, clipUndoStack.length)
    );
  } else {
    showToast(formatClipUndoToastText("restored", entry.label, 0));
  }
}

function renderUndoToast(kind: "recent" | "clipboard", msg: string) {
  activeUndoKind = kind;
  let label = toastEl.querySelector<HTMLSpanElement>(".toast-undo-label");
  let btn = toastEl.querySelector<HTMLButtonElement>(".toast-undo-btn");
  if (!toastEl.classList.contains("interactive") || !label || !btn) {
    toastEl.innerHTML = "";
    toastEl.classList.add("interactive");
    label = document.createElement("span");
    label.className = "toast-undo-label";
    btn = document.createElement("button");
    btn.type = "button";
    btn.className = "toast-undo-btn";
    btn.textContent = "Undo";
    btn.onclick = (e) => {
      e.preventDefault();
      e.stopPropagation();
      if (activeUndoKind === "clipboard") {
        void handleUndoClipDeletion();
      } else {
        void handleUndoRecentRemoval();
      }
    };
    toastEl.appendChild(label);
    toastEl.appendChild(btn);
  }
  label.textContent = msg;
  toastEl.classList.add("show");
  if (toastTimer !== null) window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => {
    clearAllUndoState();
  }, 4200);
}

async function handleUndoRecentRemoval() {
  const entry = recentUndoStack.pop();
  if (!entry) return;

  recent = restoreRecentAt(recent, entry);
  refreshRecentSection();

  if (recentUndoStack.length > 0) {
    renderUndoToast(
      "recent",
      formatRecentUndoToastText("restored", entry.shown, recentUndoStack.length)
    );
  } else {
    showToast(formatRecentUndoToastText("restored", entry.shown, 0));
  }

  const authoritative = await enqueueRecentIpc(() =>
    invoke<EmojiItem[]>("restore_recent_item", {
      item: entry.item,
      index: entry.index,
    })
  );
  if (authoritative && recentSyncPending === 0 && recentUndoStack.length === 0) {
    recent = authoritative;
    refreshRecentSection();
  }
}

function syncSettingsControls() {
  themeSeg.querySelectorAll<HTMLButtonElement>(".seg-btn").forEach((b) => {
    b.classList.toggle("active", (b.dataset.theme === "light") === isLight);
  });

  iconSeg.querySelectorAll<HTMLButtonElement>(".icon-choice-btn").forEach((b) => {
    b.classList.toggle("active", b.dataset.icon === appIcon);
  });

  win10GlassRow.classList.toggle("hidden", isWin11);
  glassSeg.querySelectorAll<HTMLButtonElement>(".seg-btn").forEach((b) => {
    b.classList.toggle("active", (b.dataset.glass === "blur") === win10Blur);
  });

  for (const slot of ["main", "clipboard"] as HotkeySlot[]) {
    const isClip = slot === "clipboard";
    const btn = isClip ? clipHotkeyRecordBtn : hotkeyRecordBtn;
    const resetBtn = isClip ? clipHotkeyResetBtn : hotkeyResetBtn;
    const defCombo = isClip ? DEFAULT_CLIPBOARD_HOTKEY : DEFAULT_HOTKEY;
    const current = isClip ? activeClipboardHotkey : activeHotkey;
    const isRec = recordingSlot === slot;
    if (!isRec) {
      btn.textContent = formatHotkeyDisplay(current);
    }
    btn.classList.toggle("recording", isRec);
    resetBtn.classList.toggle("hidden", current === defCombo || isRec);
    syncSlotNotice(slot);
  }
  posHotkeySub.textContent = "Opens on ";
  const hkSpan = document.createElement("span");
  hkSpan.className = "hotkey-inline";
  hkSpan.textContent = formatHotkeyDisplay(activeHotkey);
  posHotkeySub.appendChild(hkSpan);

  selectionModeSeg.querySelectorAll<HTMLButtonElement>(".seg-btn").forEach((b) => {
    b.classList.toggle("active", b.dataset.mode === selectionMode);
  });
  const copyOnly = selectionMode === "copy-only";
  restoreClipRow.classList.toggle("row-disabled", copyOnly);
  toggleRestoreClip.disabled = copyOnly;
  restoreClipSub.textContent = copyOnly
    ? "Not used in Copy Only mode"
    : "Keep previous copied text after paste";

  togglePreviewBar.checked = showPreviewBar;
  toggleAlwaysOnTop.checked = alwaysOnTop;
  toggleRestoreClip.checked = restoreClipboard;
  toggleStartup.checked = startupEnabled;
  toggleClipPaused.checked = clipboardPaused;
  toggleFetchFavicons.checked = fetchLinkIcons;
  toggleClipTrailingSpace.checked = clipboardTrailingSpace;
  clipPausedBanner.classList.toggle("hidden", !clipboardPaused);
  toggleAutoUpdate.checked = autoCheckUpdates;
  toggleNotifyUpdate.checked = notifyOnUpdate;
  appUpdateTitle.textContent = `MacMoji v${appVersion}`;

  posSeg.querySelectorAll<HTMLButtonElement>(".seg-btn").forEach((b) => {
    b.classList.toggle("active", b.dataset.pos === positionMode);
  });

  skinSwatchRow.querySelectorAll<HTMLButtonElement>(".skin-swatch-btn").forEach((b) => {
    b.classList.toggle("active", Number(b.dataset.tone) === defaultSkinTone);
  });
}

function applyVisualState() {
  document.body.classList.toggle("light", isLight);
  document.body.dataset.os = isWin11 ? "win11" : "win10";
  document.body.dataset.glass = isWin11 ? "acrylic" : win10Blur ? "blur" : "card";

  const showClip = !settingsOpen && activeView === "clipboard";
  const showEmoji = !settingsOpen && activeView === "emoji";

  previewBar.classList.toggle("hidden", !showEmoji || !showPreviewBar);
  scrollArea.classList.toggle("hidden", !showEmoji);
  clipboardView.classList.toggle("hidden", !showClip);
  tabbar.classList.toggle("hidden", settingsOpen);
  settingsPanel.classList.toggle("hidden", !settingsOpen);
  settingsBtn.classList.toggle("active-mode", settingsOpen);
  searchInput.placeholder =
    activeView === "clipboard"
      ? clipPage === "favorites"
        ? "Search Favorites"
        : "Search Clipboard"
      : "Search Emoji";

  setActiveTab(activeView === "clipboard" ? "clipboard" : activeTab);
  syncSettingsControls();
}

let packBusy = false;
let trashConfirmTimer: number | null = null;
let restartConfirmTimer: number | null = null;

function renderPackStatus(st: FontPackStatus) {
  packBusy = st.busy;
  if (st.busy) {
    packInstallBtn.classList.add("hidden");
    packUpdateBtn.classList.add("hidden");
    packInstalledPill.classList.add("hidden");
    packTrashBtn.classList.add("hidden");
    packProgressWrap.classList.remove("hidden");
  } else {
    packProgressWrap.classList.add("hidden");
    if (st.installed) {
      packInstallBtn.classList.add("hidden");
      packInstalledPill.classList.remove("hidden");
      packInstalledPill.textContent = "Installed";
      packInstalledPill.title = st.installedTag ? `Version: ${st.installedTag}` : "Installed";
      packTrashBtn.classList.remove("hidden");
      packUpdateBtn.classList.toggle("hidden", !st.updateAvailable);
      if (st.updateAvailable && st.latestName) {
        packUpdateBtn.textContent = "Update";
        packUpdateBtn.title = `Update to ${st.latestName}`;
      }
      if (st.updateAvailable && st.latestName) {
        packSub.textContent = `Update available: ${st.latestName}`;
      } else if (st.installedTag) {
        packSub.textContent = st.systemApplied
          ? `${st.installedTag} · Active system-wide`
          : `${st.installedTag} · Active in MacMoji`;
      } else {
        packSub.textContent = st.systemApplied
          ? "Active system-wide on Windows"
          : "Active in MacMoji";
      }
    } else {
      packInstalledPill.classList.add("hidden");
      packTrashBtn.classList.add("hidden");
      packUpdateBtn.classList.add("hidden");
      packInstallBtn.classList.remove("hidden");
      packInstallBtn.textContent = st.latestSizeMb
        ? `Download & Install (${st.latestSizeMb} MB)`
        : "Download & Install";
      packSub.textContent = st.latestName
        ? `Latest: ${st.latestName}`
        : "Using Windows default emojis";
    }
  }
  packRestartBanner.classList.toggle("hidden", !st.pendingRestart);
}

async function refreshPackStatus(checkRemote: boolean) {
  const local = await invoke<FontPackStatus>("get_font_pack_status").catch(() => null);
  if (local) renderPackStatus(local);
  if (checkRemote && !packBusy) {
    const remote = await invoke<FontPackStatus>("check_font_pack_updates").catch(() => null);
    if (remote) renderPackStatus(remote);
  }
}

function renderAppUpdateStatus(st: AppUpdateStatus) {
  const ui = resolveAppUpdateUiState(st, updateBusy, notifyOnUpdate);
  updateBusy = ui.busy;
  appUpdateTitle.textContent = `MacMoji v${st.currentVersion || appVersion}`;
  updateDot.classList.toggle("hidden", !ui.showDot);

  if (ui.busy) {
    appCheckBtn.classList.add("hidden");
    appInstallBtn.classList.add("hidden");
    appUpdateProgressWrap.classList.remove("hidden");
    if (st.updateAvailable && st.latestVersion) {
      appUpdateSub.textContent = `v${st.latestVersion} available`;
    }
    return;
  }

  appUpdateProgressWrap.classList.add("hidden");
  appCheckBtn.classList.toggle("hidden", !ui.showCheckBtn);
  appCheckBtn.disabled = false;
  appCheckBtn.textContent = "Check";

  if (ui.showInstallBtn && st.latestVersion) {
    appInstallBtn.classList.remove("hidden");
    appInstallBtn.textContent = st.assetSizeMb
      ? `Update (${st.assetSizeMb} MB)`
      : `Update to v${st.latestVersion}`;
    appUpdateSub.textContent = `v${st.latestVersion} available`;
    if (st.releaseNotes) {
      appUpdateNotes.innerHTML = renderReleaseNotesHtml(st.releaseNotes);
      appUpdateNotesWrap.classList.remove("hidden");
    } else {
      appUpdateNotes.innerHTML = "";
      appUpdateNotesWrap.classList.add("hidden");
    }
  } else {
    appInstallBtn.classList.add("hidden");
    appUpdateNotesWrap.classList.add("hidden");
    if (st.error) {
      appUpdateSub.textContent = st.error;
    } else if (st.checked) {
      appUpdateSub.textContent = "Up to date";
    } else {
      appUpdateSub.textContent = autoCheckUpdates
        ? "Checks automatically in background"
        : "Manual update check";
    }
  }
}

async function refreshAppUpdateStatus(force: boolean) {
  const cached = await invoke<AppUpdateStatus>("get_app_update_status").catch(() => null);
  if (cached) renderAppUpdateStatus(cached);
  if (force && !updateBusy) {
    appCheckBtn.disabled = true;
    appCheckBtn.textContent = "Checking...";
    appUpdateSub.textContent = "Checking GitHub Releases...";
    const res = await invoke<AppUpdateStatus>("check_app_updates", { force: true }).catch(
      () => null
    );
    if (res) renderAppUpdateStatus(res);
  }
}

function setSettingsOpen(open: boolean) {
  if (!open && recordingSlot !== null) {
    void stopHotkeyCapture(true);
  }
  if (open) {
    hotkeyTransientErrors.main = null;
    hotkeyTransientErrors.clipboard = null;
    clearAllUndoState();
  }
  settingsOpen = open;
  hideSkinPopover();
  applyVisualState();
  if (open) {
    refreshPackStatus(true);
    refreshAppUpdateStatus(false);
  }
}

function renderSkinSwatches() {
  skinSwatchRow.innerHTML = "";
  const names = ["Default Yellow", "Light", "Medium-Light", "Medium", "Medium-Dark", "Dark"];
  SKIN_SAMPLE_EMOJI.forEach((glyph, idx) => {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "skin-swatch-btn" + (idx === defaultSkinTone ? " active" : "");
    btn.dataset.tone = String(idx);
    btn.title = names[idx];
    btn.appendChild(createEmojiVisual(glyph, true));
    btn.onclick = async () => {
      recentUndoStack.clear();
      defaultSkinTone = idx;
      const res = await invoke<SelectResponse>("set_default_skin_tone", { tone: idx }).catch(
        () => null
      );
      if (res) {
        recent = res.recent || recent;
        skinPrefs = res.skinPrefs || {};
      } else {
        skinPrefs = {};
      }
      syncSettingsControls();
      renderBrowseView();
      showToast(`Default skin: ${names[idx]}`);
    };
    skinSwatchRow.appendChild(btn);
  });
}

let previewImgEl: HTMLImageElement | null = null;
let previewGlyphEl: HTMLSpanElement | null = null;
let lastPreviewSeq = "";

function setPreview(emojiStr: string, item: EmojiItem, inRecent = false) {
  if (lastPreviewSeq !== emojiStr) {
    lastPreviewSeq = emojiStr;
    if (hasHdFont) {
      if (!previewImgEl) {
        previewThumb.innerHTML = "";
        previewGlyphEl = null;
        previewImgEl = document.createElement("img");
        previewImgEl.className = "emoji-img";
        previewImgEl.draggable = false;
        previewImgEl.decoding = "async";
        previewThumb.appendChild(previewImgEl);
      }
      previewImgEl.src = getEmojiImageUrl(emojiStr);
      previewImgEl.alt = emojiStr;
    } else {
      if (!previewGlyphEl) {
        previewThumb.innerHTML = "";
        previewImgEl = null;
        previewGlyphEl = document.createElement("span");
        previewGlyphEl.className = "emoji-glyph";
        previewThumb.appendChild(previewGlyphEl);
      }
      previewGlyphEl.textContent = emojiStr;
    }
  }
  previewName.textContent = item.n || "Emoji";
  const parts: string[] = [];
  if (item.s) parts.push(`:${item.s}:`);
  if (inRecent) {
    parts.push("Right-click to remove");
  } else if (item.v && item.v.length > 0) {
    parts.push("Right-click for skin tone");
  }
  const verb = selectionMode === "copy-only" ? "copy" : "paste";
  previewSub.textContent =
    parts.length > 0 ? parts.join(" · ") : `Click or press Enter to ${verb}`;
}

function resetPreview() {
  lastPreviewSeq = "";
  previewImgEl = null;
  previewGlyphEl = null;
  previewThumb.innerHTML = "";
  previewName.textContent =
    selectionMode === "copy-only" ? "Click or Enter to copy" : "Click or Enter to paste";
  previewSub.textContent = "Right-click for skin tone · Esc to close";
}

function renderTabs() {
  tabbar.innerHTML = "";
  const tabs = [{ id: "recent", name: "Frequently Used" }].concat(
    catalog.map((c) => ({ id: c.id, name: c.name }))
  );

  for (const tab of tabs) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "tab-btn" + (activeView === "emoji" && tab.id === activeTab ? " active" : "");
    btn.innerHTML = CATEGORY_ICONS[tab.id] || CATEGORY_ICONS.smileys;
    btn.title = tab.name;
    btn.setAttribute("aria-label", tab.name);
    btn.dataset.id = tab.id;
    btn.onclick = () => jumpToCategory(tab.id);
    tabbar.appendChild(btn);
  }

  const clipBtn = document.createElement("button");
  clipBtn.type = "button";
  clipBtn.className =
    "tab-btn tab-clipboard" + (activeView === "clipboard" ? " active" : "");
  clipBtn.innerHTML = CATEGORY_ICONS.clipboard;
  clipBtn.title = "Clipboard History";
  clipBtn.setAttribute("aria-label", "Clipboard History");
  clipBtn.dataset.id = "clipboard";
  clipBtn.onclick = () => openClipboardTab();
  tabbar.appendChild(clipBtn);
}

function setActiveTab(id: string) {
  if (id !== "clipboard") {
    activeTab = id;
  }
  const highlighted = activeView === "clipboard" ? "clipboard" : activeTab;
  tabbar.querySelectorAll<HTMLButtonElement>(".tab-btn").forEach((b) => {
    b.classList.toggle("active", b.dataset.id === highlighted);
  });
}

function setActiveView(view: PickerView, clearQuery = true) {
  const viewChanged = activeView !== view;
  activeView = view;
  if (clearQuery && viewChanged && searchInput.value) {
    searchInput.value = "";
    clearBtn.classList.remove("visible");
    if (view === "emoji") {
      renderBrowseView();
    }
  }
  invoke("set_active_view", { view }).catch(() => {});
  applyVisualState();
  if (view === "clipboard") {
    renderClipboardView();
  }
}

function openClipboardTab() {
  if (settingsOpen) setSettingsOpen(false);
  hideSkinPopover();
  if (activeView === "clipboard" && clipPage === "favorites") {
    backToClipboardHistory();
    return;
  }
  clipPage = "history";
  setActiveView("clipboard", true);
  clipboardList.scrollTop = 0;
}

function getActiveClipFilter(): ClipFilter {
  return clipPage === "favorites" ? clipFavFilter : clipHistoryFilter;
}

function setActiveClipFilter(next: ClipFilter) {
  if (clipPage === "favorites") {
    clipFavFilter = next;
  } else {
    clipHistoryFilter = next;
  }
}

function openFavoritesPage() {
  if (searchInput.value) {
    searchInput.value = "";
    clearBtn.classList.remove("visible");
  }
  clipPage = "favorites";
  renderClipboardView(true);
}

function backToClipboardHistory() {
  if (searchInput.value) {
    searchInput.value = "";
    clearBtn.classList.remove("visible");
  }
  clipPage = "history";
  renderClipboardView(true);
}

function jumpToCategory(id: string) {
  if (settingsOpen) setSettingsOpen(false);
  if (activeView !== "emoji") {
    setActiveView("emoji", true);
  } else if (searchInput.value.trim()) {
    searchInput.value = "";
    clearBtn.classList.remove("visible");
    renderBrowseView();
  }
  setActiveTab(id);
  const el = document.getElementById("cat-" + id);
  if (el) {
    ignoreScrollUntil = performance.now() + 140;
    scrollArea.scrollTop = el.offsetTop;
  }
}

function createEmojiBtn(item: EmojiItem, eager = false): HTMLButtonElement {
  const base = item.base || item.e;
  const shown = getDisplayEmoji(item);
  const btn = document.createElement("button");
  btn.type = "button";
  btn.className = "emoji-btn" + (item.v && item.v.length > 0 ? " has-var" : "");
  btn.dataset.base = base;
  btn.dataset.shown = shown;
  btn.setAttribute("aria-label", item.n);
  btn.appendChild(createEmojiVisual(shown, eager));
  (btn as HTMLButtonElement & { _emojiItem?: EmojiItem })._emojiItem = item;
  return btn;
}

function buildSection(id: string, title: string, emojis: EmojiItem[], eager = false): HTMLElement {
  const sec = document.createElement("section");
  sec.id = "cat-" + id;
  sec.className = "cat-section" + (id === "recent" ? " cat-recent" : "");
  sec.dataset.id = id;

  const hdr = document.createElement("div");
  hdr.className = "cat-header";
  hdr.textContent = title;
  sec.appendChild(hdr);

  if (emojis.length === 0) {
    const empty = document.createElement("div");
    empty.className = "recent-empty";
    empty.textContent = "Your frequently used emojis will appear here.";
    sec.appendChild(empty);
    return sec;
  }

  const grid = document.createElement("div");
  grid.className = "emoji-grid";
  const frag = document.createDocumentFragment();
  emojis.forEach((item, idx) => {
    frag.appendChild(createEmojiBtn(item, eager && idx < 48));
  });
  grid.appendChild(frag);
  sec.appendChild(grid);
  if (id === "flags" && !hasHdFont) {
    const note = document.createElement("div");
    note.className = "recent-empty";
    note.textContent = "Country flags require the macOS Emoji Pack — install in Settings.";
    sec.appendChild(note);
  }
  return sec;
}

function collectRenderedButtons() {
  renderedButtons = Array.from(scrollArea.querySelectorAll<HTMLButtonElement>(".emoji-btn"));
  focusedIndex = -1;
}

function setKeyboardFocus(index: number) {
  if (renderedButtons.length === 0) return;
  if (focusedIndex >= 0 && focusedIndex < renderedButtons.length) {
    renderedButtons[focusedIndex].classList.remove("kb-focus");
  }
  focusedIndex = Math.max(0, Math.min(renderedButtons.length - 1, index));
  const btn = renderedButtons[focusedIndex];
  btn.classList.add("kb-focus");
  btn.scrollIntoView({ block: "nearest" });
  const item = (btn as HTMLButtonElement & { _emojiItem?: EmojiItem })._emojiItem;
  if (item) {
    setPreview(btn.dataset.shown || item.e, item);
  }
}

function renderBrowseView() {
  hideSkinPopover();
  scrollArea.innerHTML = "";
  const frag = document.createDocumentFragment();
  frag.appendChild(buildSection("recent", "Frequently Used", recent, true));
  catalog.forEach((cat, i) => {
    frag.appendChild(buildSection(cat.id, cat.name, cat.emojis, i === 0));
  });
  scrollArea.appendChild(frag);
  collectRenderedButtons();
}

function refreshRecentSection() {
  const sec = document.getElementById("cat-recent");
  if (!sec) return;
  let grid = sec.querySelector<HTMLDivElement>(".emoji-grid");
  if (recent.length === 0) {
    if (grid) {
      sec.replaceWith(buildSection("recent", "Frequently Used", recent, true));
      collectRenderedButtons();
    }
    return;
  }
  if (!grid) {
    sec.replaceWith(buildSection("recent", "Frequently Used", recent, true));
    collectRenderedButtons();
    return;
  }

  // Update in-place by reusing existing DOM buttons so images never reload or flicker
  const existingByBase = new Map<string, HTMLButtonElement>();
  for (const child of Array.from(grid.children) as HTMLButtonElement[]) {
    const b = child.dataset.base;
    if (b) existingByBase.set(b, child);
  }

  const ordered: HTMLButtonElement[] = [];
  for (const item of recent) {
    const base = item.base || item.e;
    const shown = getDisplayEmoji(item);
    const existing = existingByBase.get(base);
    if (existing) {
      existingByBase.delete(base);
      if (existing.dataset.shown !== shown) {
        existing.dataset.shown = shown;
        const img = existing.querySelector<HTMLImageElement>(".emoji-img");
        if (img) {
          img.src = getEmojiImageUrl(shown);
          img.alt = shown;
        } else {
          existing.innerHTML = "";
          existing.appendChild(createEmojiVisual(shown, true));
        }
      }
      ordered.push(existing);
    } else {
      ordered.push(createEmojiBtn(item, true));
    }
  }

  for (const leftover of existingByBase.values()) {
    leftover.remove();
  }

  ordered.forEach((btn, idx) => {
    const curAtIdx = grid!.children[idx];
    if (curAtIdx !== btn) {
      grid!.insertBefore(btn, curAtIdx || null);
    }
  });
  collectRenderedButtons();
}

function setClipboardKeyboardFocus(index: number) {
  if (clipRows.length === 0) return;
  if (clipFocusedIndex >= 0 && clipFocusedIndex < clipRows.length) {
    clipRows[clipFocusedIndex].classList.remove("kb-focus");
  }
  clipFocusedIndex = Math.max(0, Math.min(clipRows.length - 1, index));
  const row = clipRows[clipFocusedIndex];
  row.classList.add("kb-focus");
  row.scrollIntoView({ block: "nearest" });
}

function buildClipboardActions(item: ClipboardItem, extraClass = ""): HTMLDivElement {
  const wrap = document.createElement("div");
  wrap.className = extraClass ? `clip-actions ${extraClass}` : "clip-actions";

  if (!item.favorite) {
    const pinBtn = document.createElement("button");
    pinBtn.type = "button";
    pinBtn.className = "clip-action-btn clip-pin-btn" + (item.pinned ? " is-pinned" : "");
    pinBtn.innerHTML = item.pinned ? UI_ICONS.pinFilled : UI_ICONS.pinOutline;
    pinBtn.title = item.pinned ? "Unpin from top" : "Pin to top of History";
    pinBtn.setAttribute("aria-label", pinBtn.title);
    pinBtn.onclick = async (ev) => {
      ev.preventDefault();
      ev.stopPropagation();
      const updated = await invoke<ClipboardHistoryPayload>("toggle_clipboard_pin", {
        id: item.id,
      }).catch(() => null);
      if (updated) {
        clipHistory = updated.history;
        clipFavorites = updated.favorites;
        renderClipboardView();
        showToast(item.pinned ? "Unpinned" : "Pinned to top");
      }
    };
    wrap.appendChild(pinBtn);
  }

  const starBtn = document.createElement("button");
  starBtn.type = "button";
  starBtn.className = "clip-action-btn clip-star-btn" + (item.favorite ? " is-fav" : "");
  starBtn.innerHTML = item.favorite ? UI_ICONS.starFilled : UI_ICONS.starOutline;
  starBtn.title = item.favorite ? "Unfavorite (return to History)" : "Save to Favorites";
  starBtn.setAttribute("aria-label", starBtn.title);
  starBtn.onclick = async (ev) => {
    ev.preventDefault();
    ev.stopPropagation();
    const updated = await invoke<ClipboardHistoryPayload>("toggle_clipboard_favorite", {
      id: item.id,
    }).catch(() => null);
    if (updated) {
      clipHistory = updated.history;
      clipFavorites = updated.favorites;
      renderClipboardView();
      showToast(item.favorite ? "Moved back to History" : "Saved to Favorites");
    }
  };
  wrap.appendChild(starBtn);

  const delBtn = document.createElement("button");
  delBtn.type = "button";
  delBtn.className = "clip-action-btn clip-del-btn";
  delBtn.innerHTML = UI_ICONS.trash;
  delBtn.title = "Delete permanently";
  delBtn.setAttribute("aria-label", delBtn.title);
  delBtn.onclick = async (ev) => {
    ev.preventDefault();
    ev.stopPropagation();
    recentUndoStack.clear();
    const label = clipItemShortLabel(item);
    const updated = await invoke<ClipboardHistoryPayload>("delete_clipboard_item", {
      id: item.id,
    }).catch(() => null);
    if (updated) {
      clipHistory = updated.history;
      clipFavorites = updated.favorites;
      const count = clipUndoStack.push({ id: item.id, label });
      renderClipboardView();
      renderUndoToast("clipboard", formatClipUndoToastText("deleted", label, count));
    }
  };
  wrap.appendChild(delBtn);

  return wrap;
}

function createClipListRow(item: ClipboardItem, now: number): HTMLDivElement {
  const row = document.createElement("div");
  row.className = "clip-row" + (item.kind === "link" ? " is-link" : "");
  row.dataset.id = item.id;
  row.tabIndex = -1;

  const thumb = document.createElement("div");
  thumb.className =
    "clip-thumb" +
    (item.kind === "image" ? " is-image" : item.kind === "link" ? " is-link" : "");
  if (item.kind === "image" && (item.thumbFile || item.imageFile)) {
    const img = document.createElement("img");
    img.className = "clip-thumb-img";
    img.src = getClipboardImageUrl(item.thumbFile || item.imageFile || "");
    img.alt = "Copied image";
    img.draggable = false;
    img.decoding = "async";
    img.loading = "lazy";
    thumb.appendChild(img);
  } else if (item.kind === "link") {
    const originKey = extractLinkOriginKey(item.text || "");
    if (originKey) {
      thumb.dataset.faviconOrigin = originKey;
    }
    setLinkThumbVisual(thumb, originKey);
  } else {
    thumb.innerHTML = item.kind === "image" ? UI_ICONS.clipImage : UI_ICONS.clipText;
  }

  const meta = document.createElement("div");
  meta.className = "clip-meta";
  const preview = document.createElement("div");
  preview.className = "clip-preview";
  preview.textContent = clipboardPreviewText(item);
  const sub = document.createElement("div");
  sub.className = "clip-sub";
  sub.textContent = formatClipboardItemSub(item, now);
  meta.appendChild(preview);
  meta.appendChild(sub);

  row.onclick = (ev) => {
    if ((ev.target as HTMLElement | null)?.closest(".clip-action-btn")) return;
    invoke("paste_clipboard_item", { id: item.id }).catch(console.error);
  };

  row.appendChild(thumb);
  row.appendChild(meta);
  row.appendChild(buildClipboardActions(item));
  return row;
}

function createClipImageTile(item: ClipboardItem, now: number): HTMLDivElement {
  const tile = document.createElement("div");
  tile.className = "clip-img-tile";
  tile.dataset.id = item.id;
  tile.tabIndex = -1;

  const stage = document.createElement("div");
  stage.className = "clip-img-stage";
  if (item.imageFile || item.thumbFile) {
    const img = document.createElement("img");
    img.className = "clip-grid-img";
    img.src = getClipboardImageUrl(item.imageFile || item.thumbFile || "");
    img.alt = "Copied image";
    img.draggable = false;
    img.decoding = "async";
    img.loading = "lazy";
    stage.appendChild(img);
  } else {
    stage.innerHTML = UI_ICONS.clipImage;
  }
  const footer = document.createElement("div");
  footer.className = "clip-tile-meta";
  const metaParts = formatImageGridMeta(item, now);
  const sizeSpan = document.createElement("span");
  sizeSpan.className = "clip-tile-size";
  sizeSpan.textContent = metaParts.size || metaParts.time;
  footer.appendChild(sizeSpan);
  if (metaParts.size) {
    const timeSpan = document.createElement("span");
    timeSpan.className = "clip-tile-time";
    timeSpan.textContent = metaParts.time;
    footer.appendChild(timeSpan);
  }
  stage.appendChild(footer);
  stage.appendChild(buildClipboardActions(item, "clip-tile-actions"));

  tile.onclick = (ev) => {
    if ((ev.target as HTMLElement | null)?.closest(".clip-action-btn")) return;
    invoke("paste_clipboard_item", { id: item.id }).catch(console.error);
  };

  tile.appendChild(stage);
  return tile;
}

function renderClipboardView(resetScroll = false) {
  const prevScroll = resetScroll ? 0 : clipboardList.scrollTop;
  const activeFilter = getActiveClipFilter();
  const isFavPage = clipPage === "favorites";

  clipBackBtn.classList.toggle("hidden", !isFavPage);
  clipFavNavBtn.classList.toggle("hidden", isFavPage);

  if (activeView === "clipboard") {
    searchInput.placeholder = isFavPage ? "Search Favorites" : "Search Clipboard";
  }

  clipFiltersEl.querySelectorAll<HTMLButtonElement>(".clip-filter-btn").forEach((btn) => {
    btn.classList.toggle("active", btn.dataset.filter === activeFilter);
  });
  clipPausedBanner.classList.toggle("hidden", !clipboardPaused);

  const query = activeView === "clipboard" ? searchInput.value : "";
  const items = filterClipboardItems(clipHistory, clipFavorites, clipPage, activeFilter, query);

  clipboardList.innerHTML = "";
  clipRows = [];
  clipFocusedIndex = -1;

  if (items.length === 0) {
    const empty = document.createElement("div");
    empty.className = "empty-state";
    const escaped = query.trim().replace(/[<>&"]/g, "");
    if (escaped) {
      empty.innerHTML = isFavPage
        ? `<strong>No Matching Favorites</strong>Nothing matched "${escaped}"`
        : `<strong>No Matching Items</strong>Nothing matched "${escaped}"`;
    } else if (isFavPage) {
      if (activeFilter === "text") {
        empty.innerHTML =
          "<strong>No Favorite Text</strong>Star any text snippet in History to keep it here.";
      } else if (activeFilter === "link") {
        empty.innerHTML =
          "<strong>No Favorite Links</strong>Star any link in History to keep it here.";
      } else if (activeFilter === "image") {
        empty.innerHTML =
          "<strong>No Favorite Images</strong>Star any screenshot in History to keep it here.";
      } else {
        empty.innerHTML =
          "<strong>No Favorites Yet</strong>Click the star on any copied item to save it here.";
      }
    } else if (activeFilter === "text") {
      empty.innerHTML =
        "<strong>No Text Clips</strong>Copied text snippets will appear here.";
    } else if (activeFilter === "link") {
      empty.innerHTML =
        "<strong>No Links Yet</strong>Copied URLs will appear here.";
    } else if (activeFilter === "image") {
      empty.innerHTML =
        "<strong>No Images Yet</strong>Copied screenshots and images will appear here.";
    } else {
      empty.innerHTML =
        "<strong>Clipboard Empty</strong>Copied text, links, and screenshots will show up here.";
    }
    clipboardList.appendChild(empty);
    return;
  }

  const now = Date.now();
  const frag = document.createDocumentFragment();
  const isImageMode = activeFilter === "image";

  const appendGroup = (groupItems: ClipboardItem[], sectionLabel?: string) => {
    if (groupItems.length === 0) return;
    if (sectionLabel) {
      const lbl = document.createElement("div");
      lbl.className = "clip-section-label";
      lbl.textContent = sectionLabel;
      frag.appendChild(lbl);
    }
    if (isImageMode) {
      const grid = document.createElement("div");
      grid.className = "clip-image-grid";
      for (const item of groupItems) {
        const tile = createClipImageTile(item, now);
        grid.appendChild(tile);
        clipRows.push(tile);
      }
      frag.appendChild(grid);
    } else {
      for (const item of groupItems) {
        const row = createClipListRow(item, now);
        frag.appendChild(row);
        clipRows.push(row);
      }
    }
  };

  if (!isFavPage) {
    const { pinned, unpinned } = partitionPinnedHistory(items);
    if (pinned.length > 0) {
      appendGroup(pinned, "Pinned");
      appendGroup(unpinned, unpinned.length > 0 ? "Recent" : undefined);
    } else {
      appendGroup(unpinned);
    }
  } else {
    appendGroup(items);
  }

  clipboardList.appendChild(frag);
  clipboardList.scrollTop = prevScroll;

  if (fetchLinkIcons && activeFilter !== "image") {
    const unresolvedUrls: string[] = [];
    const seenOrigin = new Set<string>();
    for (const item of items) {
      if (item.kind !== "link" || !item.text) continue;
      const originKey = extractLinkOriginKey(item.text);
      if (originKey && clipFavicons[originKey] === undefined && !seenOrigin.has(originKey)) {
        seenOrigin.add(originKey);
        unresolvedUrls.push(item.text);
      }
    }
    if (unresolvedUrls.length > 0) {
      invoke<Record<string, string>>("resolve_link_favicons", { urls: unresolvedUrls })
        .then((hits) => {
          if (!hits) return;
          const updatedOrigins: string[] = [];
          for (const [originKey, fname] of Object.entries(hits)) {
            clipFavicons[originKey] = fname;
            if (fname) updatedOrigins.push(originKey);
          }
          if (updatedOrigins.length > 0 && fetchLinkIcons) {
            applyFaviconsToVisibleRows(updatedOrigins);
          }
        })
        .catch(() => {});
    }
  }
}

function renderSearchView(query: string) {
  hideSkinPopover();
  scrollArea.innerHTML = "";
  const matches = searchCatalog(catalog, query);

  if (matches.length === 0) {
    const empty = document.createElement("div");
    empty.className = "empty-state";
    empty.innerHTML = `<strong>No Results</strong>No emojis matched "${query.replace(/[<>&"]/g, "")}"`;
    scrollArea.appendChild(empty);
    renderedButtons = [];
    focusedIndex = -1;
    return;
  }

  const hdr = document.createElement("div");
  hdr.className = "cat-header";
  hdr.textContent = `Search Results (${matches.length})`;
  scrollArea.appendChild(hdr);

  const grid = document.createElement("div");
  grid.className = "emoji-grid";
  const frag = document.createDocumentFragment();
  matches.slice(0, 240).forEach((m, idx) => {
    frag.appendChild(createEmojiBtn(m, idx < 48));
  });
  grid.appendChild(frag);
  scrollArea.appendChild(grid);
  scrollArea.scrollTop = 0;
  collectRenderedButtons();

  if (renderedButtons.length > 0) {
    setKeyboardFocus(0);
  }
}

function showSkinPopover(anchorBtn: HTMLButtonElement, item: EmojiItem) {
  const base = item.base || item.e;
  skinPopover.innerHTML = "";
  const variants = [base].concat(item.v);

  for (const seq of variants) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "emoji-btn";
    b.appendChild(createEmojiVisual(seq, true));

    const choose = (ev: MouseEvent) => {
      ev.preventDefault();
      ev.stopPropagation();
      hideSkinPopover();
      skinPrefs[base] = seq;

      document
        .querySelectorAll<HTMLButtonElement>(`.emoji-btn[data-base="${CSS.escape(base)}"]`)
        .forEach((el) => {
          el.dataset.shown = seq;
          el.innerHTML = "";
          el.appendChild(createEmojiVisual(seq, true));
        });

      pickEmoji({ e: seq, base, n: item.n, s: item.s, k: item.k, v: item.v }, true);
    };

    b.onclick = choose;
    b.oncontextmenu = choose;
    skinPopover.appendChild(b);
  }

  skinPopover.classList.add("open");
  const rect = anchorBtn.getBoundingClientRect();
  const popW = skinPopover.offsetWidth;
  const popH = skinPopover.offsetHeight;

  const left = Math.max(
    18,
    Math.min(window.innerWidth - popW - 18, rect.left + rect.width / 2 - popW / 2)
  );
  let top = rect.top - popH - 6;
  if (top < 54) {
    top = rect.bottom + 6;
  }
  skinPopover.style.left = `${Math.round(left)}px`;
  skinPopover.style.top = `${Math.round(top)}px`;
}

function hideSkinPopover() {
  skinPopover.classList.remove("open");
}

async function pickEmoji(item: EmojiItem, saveSkin: boolean) {
  if (recentUndoStack.length > 0 || clipUndoStack.length > 0) {
    clearAllUndoState();
  }
  try {
    const res = await invoke<SelectResponse>("select_emoji", {
      payload: {
        e: item.e,
        base: item.base || item.e,
        n: item.n,
        s: item.s || "",
        k: item.k,
        v: item.v,
        saveSkin,
      },
    });
    if (res) {
      recent = res.recent || recent;
      skinPrefs = res.skinPrefs || skinPrefs;
      if (!searchInput.value.trim()) {
        refreshRecentSection();
      }
      if (selectionMode === "copy-only") {
        showToast(`Copied ${item.e}`);
      }
    }
  } catch (err) {
    console.error("Failed to select emoji:", err);
  }
}

let isHiding = false;
let openEpoch = 0;
let lastEscMs = 0;

function resetToBrowseStartState(nextView: PickerView = "emoji") {
  clearAllUndoState();
  if (settingsOpen) {
    setSettingsOpen(false);
  } else {
    hideSkinPopover();
  }
  if (searchInput.value) {
    searchInput.value = "";
    clearBtn.classList.remove("visible");
    if (activeView === "emoji") {
      renderBrowseView();
    }
  } else {
    refreshRecentSection();
  }
  clipPage = "history";
  activeView = nextView;
  resetPreview();
  const target = recent.length > 0 ? "recent" : "smileys";
  ignoreScrollUntil = performance.now() + 140;
  setActiveTab(target);
  const el = document.getElementById("cat-" + target);
  scrollArea.scrollTop = el ? el.offsetTop : 0;
  applyVisualState();
}

function prepareAndHide(gen?: number) {
  if (isHiding) return;
  isHiding = true;
  const epoch = openEpoch;
  pickerCard.classList.remove("animate-in");
  pickerCard.classList.add("pre-open");
  resetToBrowseStartState("emoji");
  requestAnimationFrame(() => {
    if (openEpoch !== epoch) return;
    invoke("hide_picker", gen !== undefined ? { gen } : {}).catch(() =>
      getCurrentWindow().hide().catch(() => {})
    );
  });
}

function handleEscapeAction() {
  if (recordingSlot !== null) {
    void stopHotkeyCapture(true);
    return;
  }
  const now = performance.now();
  if (now - lastEscMs < 60) return;
  lastEscMs = now;
  if (skinPopover.classList.contains("open")) {
    hideSkinPopover();
  } else if (settingsOpen) {
    setSettingsOpen(false);
  } else if (searchInput.value) {
    clearBtn.click();
  } else {
    prepareAndHide();
  }
}

function onPickerShown(payload: PickerShownPayload) {
  openEpoch++;
  isHiding = false;
  const targetView: PickerView = payload.view === "clipboard" ? "clipboard" : "emoji";
  activeView = targetView;

  if (searchInput.value) {
    searchInput.value = "";
    clearBtn.classList.remove("visible");
    renderBrowseView();
  }

  if (payload.openSettings) {
    setSettingsOpen(true);
  } else {
    if (settingsOpen) {
      setSettingsOpen(false);
    } else {
      applyVisualState();
    }
  }

  if (targetView === "clipboard") {
    clipPage = "history";
    invoke<ClipboardHistoryPayload>("get_clipboard_history")
      .then((res) => {
        if (res) {
          clipHistory = res.history;
          clipFavorites = res.favorites;
          if (activeView === "clipboard" && !settingsOpen) {
            renderClipboardView(true);
          }
        }
      })
      .catch(() => {});
    renderClipboardView(true);
  } else {
    const target = recent.length > 0 ? "recent" : "smileys";
    const el = document.getElementById("cat-" + target);
    if (el && Math.abs(scrollArea.scrollTop - el.offsetTop) > 2) {
      ignoreScrollUntil = performance.now() + 140;
      setActiveTab(target);
      scrollArea.scrollTop = el.offsetTop;
    }
  }

  if (pickerCard.classList.contains("pre-open")) {
    requestAnimationFrame(() => {
      if (isHiding) return;
      pickerCard.classList.remove("pre-open");
      pickerCard.classList.add("animate-in");
    });
  } else if (!pickerCard.classList.contains("animate-in")) {
    pickerCard.classList.add("animate-in");
  }
}

scrollArea.addEventListener("mouseover", (ev) => {
  const btn = (ev.target as HTMLElement | null)?.closest<HTMLButtonElement>(".emoji-btn");
  if (!btn) return;
  const item = (btn as HTMLButtonElement & { _emojiItem?: EmojiItem })._emojiItem;
  if (item) {
    setPreview(btn.dataset.shown || item.e, item, Boolean(btn.closest("#cat-recent")));
  }
});

scrollArea.addEventListener("click", (ev) => {
  const btn = (ev.target as HTMLElement | null)?.closest<HTMLButtonElement>(".emoji-btn");
  if (!btn) return;
  ev.stopPropagation();
  hideSkinPopover();
  const item = (btn as HTMLButtonElement & { _emojiItem?: EmojiItem })._emojiItem;
  if (!item) return;
  const base = btn.dataset.base || item.base || item.e;
  const cur = btn.dataset.shown || item.e;
  pickEmoji({ e: cur, base, n: item.n, s: item.s, k: item.k, v: item.v }, false);
});

scrollArea.addEventListener("contextmenu", async (ev) => {
  const btn = (ev.target as HTMLElement | null)?.closest<HTMLButtonElement>(".emoji-btn");
  if (!btn) return;
  ev.preventDefault();
  ev.stopPropagation();
  const item = (btn as HTMLButtonElement & { _emojiItem?: EmojiItem })._emojiItem;
  if (!item) return;

  if (btn.closest("#cat-recent")) {
    hideSkinPopover();
    if (clipUndoStack.length > 0) {
      clipUndoStack.clear();
      invoke("clear_clipboard_undo").catch(() => {});
    }
    const base = btn.dataset.base || item.base || item.e;
    const cur = btn.dataset.shown || item.e;
    const prevIdx = findRecentIndex(recent, base, cur);
    if (prevIdx < 0) return;

    const removedSnapshot = recent[prevIdx];
    recent = removeRecentAt(recent, prevIdx);
    const stackSize = recentUndoStack.push({
      item: removedSnapshot,
      index: prevIdx,
      shown: cur,
    });
    refreshRecentSection();
    renderUndoToast("recent", formatRecentUndoToastText("removed", cur, stackSize));

    const authoritative = await enqueueRecentIpc(() =>
      invoke<EmojiItem[]>("remove_recent_item", {
        base,
        emoji: cur,
      })
    );
    if (authoritative && recentSyncPending === 0 && recentUndoStack.length === 0) {
      recent = authoritative;
      refreshRecentSection();
    }
    return;
  }

  if (item.v && item.v.length > 0) {
    showSkinPopover(btn, item);
  }
});

scrollArea.addEventListener("scroll", () => {
  hideSkinPopover();
  if (performance.now() < ignoreScrollUntil || searchInput.value.trim()) return;
  const sections = scrollArea.querySelectorAll<HTMLElement>(".cat-section");
  const top = scrollArea.scrollTop + 32;
  let current = sections[0]?.dataset.id || "recent";
  for (const s of sections) {
    if (s.offsetTop <= top) current = s.dataset.id || current;
  }
  if (current !== activeTab) setActiveTab(current);
});

searchInput.addEventListener("pointerdown", async () => {
  if (settingsOpen) setSettingsOpen(false);
  await invoke("set_search_active", { active: true }).catch(() => {});
  searchInput.focus();
});

searchInput.addEventListener("blur", () => {
  invoke("set_search_active", { active: false }).catch(() => {});
});

searchInput.addEventListener("input", () => {
  if (settingsOpen) setSettingsOpen(false);
  const q = searchInput.value.trim();
  clearBtn.classList.toggle("visible", q.length > 0);
  if (activeView === "clipboard") {
    renderClipboardView(true);
  } else if (q) {
    renderSearchView(q);
  } else {
    renderBrowseView();
    setActiveTab(recent.length > 0 ? "recent" : "smileys");
  }
});

clearBtn.onclick = () => {
  searchInput.value = "";
  clearBtn.classList.remove("visible");
  if (activeView === "clipboard") {
    renderClipboardView(true);
  } else {
    renderBrowseView();
    setActiveTab(recent.length > 0 ? "recent" : "smileys");
  }
  searchInput.focus();
};

clipFiltersEl.querySelectorAll<HTMLButtonElement>(".clip-filter-btn").forEach((btn) => {
  btn.onclick = () => {
    setActiveClipFilter((btn.dataset.filter as ClipFilter) || "all");
    renderClipboardView(true);
  };
});

clipFavNavBtn.onclick = () => {
  openFavoritesPage();
};

clipBackBtn.onclick = () => {
  backToClipboardHistory();
};

clipResumeBtn.onclick = async () => {
  clipboardPaused = await invoke<boolean>("set_clipboard_paused", { paused: false }).catch(
    () => false
  );
  syncSettingsControls();
  renderClipboardView();
  showToast("Clipboard Watching Resumed");
};

[backBtn, settingsBtn, closeBtn].forEach((btn) => {
  btn.addEventListener("mousedown", (e) => {
    e.stopPropagation();
  });
});

backBtn.onclick = (e) => {
  e.stopPropagation();
  invoke("send_backspace").catch(console.error);
};

settingsBtn.onclick = (e) => {
  e.stopPropagation();
  setSettingsOpen(!settingsOpen);
};

settingsDoneBtn.onclick = () => {
  setSettingsOpen(false);
};

const doHidePicker = (e: Event) => {
  e.preventDefault();
  e.stopPropagation();
  prepareAndHide();
};

closeBtn.addEventListener("click", doHidePicker);
closeBtn.addEventListener("pointerup", (e) => {
  if (e.button === 0) doHidePicker(e);
});

// Settings Panel handlers
themeSeg.querySelectorAll<HTMLButtonElement>(".seg-btn").forEach((btn) => {
  btn.onclick = async () => {
    const t = btn.dataset.theme === "light" ? "light" : "dark";
    isLight = t === "light";
    applyVisualState();
    await invoke("set_theme", { theme: t }).catch(console.error);
    showToast(isLight ? "Light Mode" : "Dark Mode");
  };
});

iconSeg.querySelectorAll<HTMLButtonElement>(".icon-choice-btn").forEach((btn) => {
  btn.onclick = async () => {
    const choice = btn.dataset.icon === "pearl" ? "pearl" : "smoked";
    appIcon = choice;
    syncSettingsControls();
    await invoke("set_app_icon", { icon: choice }).catch(console.error);
    showToast(choice === "pearl" ? "Bright Pearl Icon" : "Smoked Glass Icon");
  };
});

glassSeg.querySelectorAll<HTMLButtonElement>(".seg-btn").forEach((btn) => {
  btn.onclick = async () => {
    if (isWin11) return;
    win10Blur = btn.dataset.glass === "blur";
    applyVisualState();
    await invoke("set_win10_blur", { enabled: win10Blur }).catch(console.error);
    showToast(win10Blur ? "Windows 10 Live Blur" : "Rounded Glass Card");
  };
});

function setSlotNoticeEl(slot: HotkeySlot, notice: HotkeyNotice | null) {
  const errEl = slot === "clipboard" ? clipHotkeyErrorEl : hotkeyErrorEl;
  const warnBtn = slot === "clipboard" ? clipHotkeyWarnBtn : hotkeyWarnBtn;
  if (notice?.level === "error") {
    warnBtn.classList.add("hidden");
    warnBtn.title = "";
    errEl.textContent = notice.message;
    errEl.classList.remove("is-warning", "hidden");
  } else if (notice?.level === "warning") {
    errEl.textContent = "";
    errEl.classList.remove("is-warning");
    errEl.classList.add("hidden");
    warnBtn.title = notice.message;
    warnBtn.setAttribute("aria-label", notice.message);
    warnBtn.classList.remove("hidden");
  } else {
    warnBtn.classList.add("hidden");
    warnBtn.title = "";
    errEl.textContent = "";
    errEl.classList.remove("is-warning");
    errEl.classList.add("hidden");
  }
}

function syncSlotNotice(slot: HotkeySlot) {
  if (recordingSlot === slot) {
    setSlotNoticeEl(slot, null);
    return;
  }
  const transient = hotkeyTransientErrors[slot];
  if (transient) {
    setSlotNoticeEl(slot, { level: "error", message: transient });
    return;
  }
  if (slot === "main" && hotkeyWarning) {
    setSlotNoticeEl(slot, { level: "error", message: hotkeyWarning });
    return;
  }
  const cur = slot === "clipboard" ? activeClipboardHotkey : activeHotkey;
  setSlotNoticeEl(slot, getHotkeyNotice(cur));
}

function slotMeta(slot: HotkeySlot) {
  if (slot === "clipboard") {
    return {
      btn: clipHotkeyRecordBtn,
      ipcCommand: "update_clipboard_hotkey",
      defaultCombo: DEFAULT_CLIPBOARD_HOTKEY,
      otherLabel: "Global Hotkey",
      getOtherCombo: () => activeHotkey,
      setCombo: (s: string) => {
        activeClipboardHotkey = s;
      },
    };
  }
  return {
    btn: hotkeyRecordBtn,
    ipcCommand: "update_hotkey",
    defaultCombo: DEFAULT_HOTKEY,
    otherLabel: "Clipboard Hotkey",
    getOtherCombo: () => activeClipboardHotkey,
    setCombo: (s: string) => {
      activeHotkey = s;
      hotkeyWarning = null;
    },
  };
}

async function stopHotkeyCapture(restorePreviousOnBackend: boolean) {
  if (hotkeyArmTimer !== null) {
    window.clearTimeout(hotkeyArmTimer);
    hotkeyArmTimer = null;
  }
  hotkeyBlurArmed = false;
  if (recordingSlot === null) return;
  recordingSlot = null;
  window.removeEventListener("keydown", handleHotkeyCaptureKeydown, true);
  syncSettingsControls();
  if (restorePreviousOnBackend) {
    await invoke("cancel_hotkey_capture").catch(console.error);
  }
}

async function handleHotkeyCaptureKeydown(e: KeyboardEvent) {
  const slot = recordingSlot;
  if (!slot || hotkeySubmitting) return;
  e.preventDefault();
  e.stopPropagation();
  if (e.repeat) return;

  const meta = slotMeta(slot);
  const parsed = hotkeyFromKeyEvent({
    code: e.code,
    ctrlKey: e.ctrlKey,
    altKey: e.altKey,
    shiftKey: e.shiftKey,
    metaKey: e.metaKey,
  });

  if (parsed.status === "pending") {
    meta.btn.textContent = parsed.preview;
    return;
  }

  if (parsed.status === "cancel") {
    await stopHotkeyCapture(true);
    return;
  }

  if (parsed.status === "invalid") {
    hotkeyTransientErrors[slot] = parsed.error;
    await stopHotkeyCapture(true);
    return;
  }

  const pairErr = checkHotkeyConflictError(parsed.combo, meta.getOtherCombo(), meta.otherLabel);
  if (pairErr) {
    hotkeyTransientErrors[slot] = pairErr;
    await stopHotkeyCapture(true);
    return;
  }

  hotkeySubmitting = true;
  if (hotkeyArmTimer !== null) {
    window.clearTimeout(hotkeyArmTimer);
    hotkeyArmTimer = null;
  }
  hotkeyBlurArmed = false;
  try {
    const saved = await invoke<string>(meta.ipcCommand, { hotkey: parsed.combo });
    meta.setCombo(saved);
    hotkeyTransientErrors[slot] = null;
    recordingSlot = null;
    window.removeEventListener("keydown", handleHotkeyCaptureKeydown, true);
    syncSettingsControls();
    showToast(`Shortcut: ${formatHotkeyDisplay(saved)}`);
  } catch (err) {
    hotkeyTransientErrors[slot] = typeof err === "string" ? err : String(err);
    recordingSlot = null;
    window.removeEventListener("keydown", handleHotkeyCaptureKeydown, true);
    syncSettingsControls();
  } finally {
    hotkeySubmitting = false;
  }
}

function bindHotkeySlotControls(slot: HotkeySlot) {
  const meta = slotMeta(slot);
  const resetBtn = slot === "clipboard" ? clipHotkeyResetBtn : hotkeyResetBtn;
  const warnBtn = slot === "clipboard" ? clipHotkeyWarnBtn : hotkeyWarnBtn;

  warnBtn.onclick = (e) => {
    e.stopPropagation();
    if (warnBtn.title) showToast(warnBtn.title);
  };

  meta.btn.onclick = async (e) => {
    e.stopPropagation();
    if (recordingSlot === slot) {
      await stopHotkeyCapture(true);
      return;
    }
    if (recordingSlot !== null) {
      await stopHotkeyCapture(false);
    }
    hotkeyTransientErrors[slot] = null;
    recordingSlot = slot;
    hotkeyBlurArmed = false;
    meta.btn.textContent = "Press shortcut...";
    syncSettingsControls();
    window.addEventListener("keydown", handleHotkeyCaptureKeydown, true);
    await invoke("begin_hotkey_capture").catch(console.error);
    if (recordingSlot !== slot) return;
    meta.btn.focus();
    requestAnimationFrame(() => {
      if (recordingSlot === slot) meta.btn.focus();
    });
    hotkeyArmTimer = window.setTimeout(() => {
      hotkeyArmTimer = null;
      if (recordingSlot === slot) hotkeyBlurArmed = true;
    }, 220);
  };

  meta.btn.addEventListener("blur", () => {
    if (
      recordingSlot === slot &&
      hotkeyBlurArmed &&
      !hotkeySubmitting &&
      document.activeElement !== meta.btn
    ) {
      void stopHotkeyCapture(true);
    }
  });

  resetBtn.onclick = async () => {
    hotkeyTransientErrors[slot] = null;
    if (recordingSlot !== null) {
      await stopHotkeyCapture(false);
    }
    const pairErr = checkHotkeyConflictError(
      meta.defaultCombo,
      meta.getOtherCombo(),
      meta.otherLabel
    );
    if (pairErr) {
      hotkeyTransientErrors[slot] = pairErr;
      syncSettingsControls();
      return;
    }
    try {
      const saved = await invoke<string>(meta.ipcCommand, { hotkey: meta.defaultCombo });
      meta.setCombo(saved);
      syncSettingsControls();
      showToast(`Shortcut reset to ${formatHotkeyDisplay(saved)}`);
    } catch (err) {
      hotkeyTransientErrors[slot] = typeof err === "string" ? err : String(err);
      syncSettingsControls();
    }
  };
}

bindHotkeySlotControls("main");
bindHotkeySlotControls("clipboard");

window.addEventListener("blur", () => {
  if (recordingSlot !== null && hotkeyBlurArmed && !hotkeySubmitting) {
    void stopHotkeyCapture(true);
  }
});

document.addEventListener("pointerdown", (e) => {
  if (recordingSlot === null || !hotkeyBlurArmed || hotkeySubmitting) return;
  const target = e.target as HTMLElement | null;
  if (!target?.closest(".hotkey-btn")) {
    void stopHotkeyCapture(true);
  }
});

selectionModeSeg.querySelectorAll<HTMLButtonElement>(".seg-btn").forEach((btn) => {
  btn.onclick = async () => {
    const mode = btn.dataset.mode === "copy-only" ? "copy-only" : "paste";
    const saved = await invoke<"paste" | "copy-only">("set_selection_mode", { mode }).catch(
      () => mode
    );
    selectionMode = saved;
    syncSettingsControls();
    resetPreview();
    showToast(saved === "copy-only" ? "Copy Only Mode" : "Paste Mode");
  };
});

posSeg.querySelectorAll<HTMLButtonElement>(".seg-btn").forEach((btn) => {
  btn.onclick = async () => {
    positionMode = btn.dataset.pos || "smart";
    syncSettingsControls();
    await invoke("set_position_mode", { mode: positionMode }).catch(console.error);
    const label =
      positionMode === "smart"
        ? "Remember Last Position"
        : positionMode === "bottom-right"
        ? "Bottom-Right Corner"
        : "Near Mouse Cursor";
    showToast(label);
  };
});

togglePreviewBar.onchange = async () => {
  showPreviewBar = togglePreviewBar.checked;
  applyVisualState();
  await invoke("set_show_preview_bar", { enabled: showPreviewBar }).catch(console.error);
};

toggleAlwaysOnTop.onchange = async () => {
  alwaysOnTop = toggleAlwaysOnTop.checked;
  await invoke("set_always_on_top", { enabled: alwaysOnTop }).catch(console.error);
  showToast(alwaysOnTop ? "Pinned Always on Top" : "Unpinned");
};

toggleRestoreClip.onchange = async () => {
  restoreClipboard = toggleRestoreClip.checked;
  await invoke("set_restore_clipboard", { enabled: restoreClipboard }).catch(console.error);
};

toggleStartup.onchange = async () => {
  const actual = await invoke<boolean>("set_startup_enabled", {
    enabled: toggleStartup.checked,
  }).catch(() => toggleStartup.checked);
  startupEnabled = actual;
  toggleStartup.checked = actual;
  showToast(actual ? "Starts with Windows" : "Startup Disabled");
};

toggleClipPaused.onchange = async () => {
  const actual = await invoke<boolean>("set_clipboard_paused", {
    paused: toggleClipPaused.checked,
  }).catch(() => toggleClipPaused.checked);
  clipboardPaused = actual;
  toggleClipPaused.checked = actual;
  clipPausedBanner.classList.toggle("hidden", !actual);
  showToast(actual ? "Clipboard Watching Paused" : "Clipboard Watching Active");
};

toggleFetchFavicons.onchange = async () => {
  const actual = await invoke<boolean>("set_fetch_link_icons", {
    enabled: toggleFetchFavicons.checked,
  }).catch(() => toggleFetchFavicons.checked);
  fetchLinkIcons = actual;
  toggleFetchFavicons.checked = actual;
  if (activeView === "clipboard") {
    if (!actual) {
      applyFaviconsToVisibleRows();
    } else {
      renderClipboardView();
    }
  }
  showToast(actual ? "Link Favicons Enabled" : "Link Favicons Disabled");
};

toggleClipTrailingSpace.onchange = async () => {
  const actual = await invoke<boolean>("set_clipboard_trailing_space", {
    enabled: toggleClipTrailingSpace.checked,
  }).catch(() => toggleClipTrailingSpace.checked);
  clipboardTrailingSpace = actual;
  toggleClipTrailingSpace.checked = actual;
  showToast(actual ? "Adds Space After Paste" : "No Trailing Space");
};

toggleAutoUpdate.onchange = async () => {
  autoCheckUpdates = toggleAutoUpdate.checked;
  await invoke("set_auto_check_updates", { enabled: autoCheckUpdates }).catch(console.error);
  refreshAppUpdateStatus(false);
};

toggleNotifyUpdate.onchange = async () => {
  notifyOnUpdate = toggleNotifyUpdate.checked;
  await invoke("set_notify_on_update", { enabled: notifyOnUpdate }).catch(console.error);
  refreshAppUpdateStatus(false);
};

appCheckBtn.onclick = () => {
  refreshAppUpdateStatus(true);
};

appUpdateNotes.addEventListener("click", (e) => {
  const link = (e.target as HTMLElement | null)?.closest<HTMLAnchorElement>("a[href]");
  if (!link) return;
  e.preventDefault();
  e.stopPropagation();
  const href = link.getAttribute("href") || "";
  if (href.startsWith("https://") || href.startsWith("http://")) {
    invoke("open_external_url", { url: href }).catch(console.error);
  }
});

appInstallBtn.onclick = () => {
  if (updateBusy) return;
  updateBusy = true;
  appCheckBtn.classList.add("hidden");
  appInstallBtn.classList.add("hidden");
  appUpdateProgressWrap.classList.remove("hidden");
  appUpdateProgressFill.style.width = "3%";
  appUpdateProgressPct.textContent = "0%";
  appUpdateProgressMsg.textContent = "Starting download...";
  invoke("install_app_update").catch((err) => {
    updateBusy = false;
    showToast(`Update failed: ${err}`);
    refreshAppUpdateStatus(false);
  });
};

clearClipHistoryBtn.onclick = async () => {
  if (clipUndoStack.length > 0) {
    clipUndoStack.clear();
    invoke("clear_clipboard_undo").catch(() => {});
  }
  const updated = await invoke<ClipboardHistoryPayload>("clear_clipboard_history").catch(
    () => null
  );
  if (updated) {
    clipHistory = updated.history;
    clipFavorites = updated.favorites;
  } else {
    clipHistory = [];
  }
  if (activeView === "clipboard") {
    renderClipboardView();
  }
  showToast("Clipboard History Cleared");
};

clearRecentBtn.onclick = async () => {
  recentUndoStack.clear();
  clearToastEl();
  recent = await invoke<EmojiItem[]>("clear_recent").catch(() => []);
  refreshRecentSection();
  showToast("Frequently Used Cleared");
};

const startPackInstall = () => {
  if (packBusy) return;
  packBusy = true;
  packInstallBtn.classList.add("hidden");
  packUpdateBtn.classList.add("hidden");
  packInstalledPill.classList.add("hidden");
  packTrashBtn.classList.add("hidden");
  packProgressWrap.classList.remove("hidden");
  packProgressFill.style.width = "2%";
  packProgressPct.textContent = "0%";
  packProgressMsg.textContent = "Preparing download...";
  invoke("install_mac_emoji_pack").catch((err) => {
    packBusy = false;
    showToast(`Failed: ${err}`);
    refreshPackStatus(false);
  });
};

packInstallBtn.onclick = startPackInstall;
packUpdateBtn.onclick = startPackInstall;

packTrashBtn.onclick = async () => {
  if (!packTrashBtn.classList.contains("confirming")) {
    packTrashBtn.classList.add("confirming");
    packTrashBtn.textContent = "Revert?";
    if (trashConfirmTimer !== null) window.clearTimeout(trashConfirmTimer);
    trashConfirmTimer = window.setTimeout(() => {
      packTrashBtn.classList.remove("confirming");
      packTrashBtn.innerHTML = UI_ICONS.trash;
    }, 3000);
    return;
  }

  if (trashConfirmTimer !== null) window.clearTimeout(trashConfirmTimer);
  packTrashBtn.classList.remove("confirming");
  packTrashBtn.innerHTML = UI_ICONS.trash;
  packSub.textContent = "Reverting to Windows default emojis...";

  await invoke<boolean>("uninstall_mac_emoji_pack").catch((err) => {
    showToast(`Revert failed: ${err}`);
  });
  await refreshPackStatus(true);
};

packRestartNowBtn.onclick = async () => {
  if (!packRestartNowBtn.classList.contains("confirming")) {
    packRestartNowBtn.classList.add("confirming");
    packRestartNowBtn.textContent = "Confirm?";
    if (restartConfirmTimer !== null) window.clearTimeout(restartConfirmTimer);
    restartConfirmTimer = window.setTimeout(() => {
      packRestartNowBtn.classList.remove("confirming");
      packRestartNowBtn.textContent = "Restart";
    }, 3000);
    return;
  }
  await invoke("restart_windows_now").catch((err) => showToast(`Restart failed: ${err}`));
};

packRestartLaterBtn.onclick = async () => {
  packRestartBanner.classList.add("hidden");
  await invoke("dismiss_restart_prompt").catch(() => {});
};

document.addEventListener("click", () => hideSkinPopover());

document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") {
    handleEscapeAction();
    return;
  }

  if (settingsOpen) return;

  if (e.key === "Backspace" && !searchInput.value && document.activeElement === searchInput) {
    e.preventDefault();
    invoke("send_backspace").catch(console.error);
    return;
  }

  if (["ArrowRight", "ArrowLeft", "ArrowDown", "ArrowUp"].includes(e.key)) {
    if (activeView === "clipboard") {
      if (clipRows.length === 0) return;
      const inGrid = getActiveClipFilter() === "image";
      if (
        (e.key === "ArrowLeft" || e.key === "ArrowRight") &&
        document.activeElement === searchInput &&
        searchInput.value.length > 0 &&
        clipFocusedIndex < 0
      ) {
        return;
      }
      if (e.key === "ArrowDown") {
        e.preventDefault();
        setClipboardKeyboardFocus(
          clipFocusedIndex < 0 ? 0 : clipFocusedIndex + (inGrid ? 2 : 1)
        );
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        setClipboardKeyboardFocus(
          clipFocusedIndex < 0 ? 0 : clipFocusedIndex - (inGrid ? 2 : 1)
        );
      } else if (inGrid && e.key === "ArrowRight") {
        e.preventDefault();
        setClipboardKeyboardFocus(clipFocusedIndex < 0 ? 0 : clipFocusedIndex + 1);
      } else if (inGrid && e.key === "ArrowLeft") {
        e.preventDefault();
        setClipboardKeyboardFocus(clipFocusedIndex < 0 ? 0 : clipFocusedIndex - 1);
      }
      return;
    }

    if (renderedButtons.length === 0) return;
    if (
      (e.key === "ArrowLeft" || e.key === "ArrowRight") &&
      document.activeElement === searchInput &&
      searchInput.value.length > 0 &&
      focusedIndex < 0
    ) {
      return;
    }
    e.preventDefault();
    if (focusedIndex < 0) {
      setKeyboardFocus(0);
    } else if (e.key === "ArrowRight") {
      setKeyboardFocus(focusedIndex + 1);
    } else if (e.key === "ArrowLeft") {
      setKeyboardFocus(focusedIndex - 1);
    } else if (e.key === "ArrowDown") {
      setKeyboardFocus(focusedIndex + COLS);
    } else if (e.key === "ArrowUp") {
      setKeyboardFocus(focusedIndex - COLS);
    }
    return;
  }

  if (e.key === "Enter") {
    if (
      activeView === "clipboard" &&
      clipFocusedIndex >= 0 &&
      clipFocusedIndex < clipRows.length
    ) {
      e.preventDefault();
      clipRows[clipFocusedIndex].click();
      return;
    }
    if (
      activeView === "emoji" &&
      focusedIndex >= 0 &&
      focusedIndex < renderedButtons.length
    ) {
      e.preventDefault();
      const btn = renderedButtons[focusedIndex];
      const item = (btn as HTMLButtonElement & { _emojiItem?: EmojiItem })._emojiItem;
      if (!item) return;
      if (e.shiftKey && item.v && item.v.length > 0) {
        showSkinPopover(btn, item);
      } else {
        btn.click();
      }
    }
  }
});

async function init() {
  const data = await invoke<InitialData>("get_initial_data");
  catalog = data.categories;
  recent = data.recent || [];
  skinPrefs = data.skinPrefs || {};
  isLight = data.theme === "light";
  appIcon = data.appIcon === "smoked" ? "smoked" : "pearl";
  isWin11 = data.isWin11;
  win10Blur = data.win10Blur;
  alwaysOnTop = data.alwaysOnTop ?? true;
  showPreviewBar = data.showPreviewBar ?? false;
  restoreClipboard = data.restoreClipboard ?? true;
  defaultSkinTone = data.defaultSkinTone ?? 0;
  startupEnabled = data.startupEnabled ?? true;
  hasHdFont = data.hasHdFont;
  positionMode = data.positionMode || "bottom-right";
  appVersion = data.appVersion || "1.0.0";
  autoCheckUpdates = data.autoCheckUpdates ?? true;
  notifyOnUpdate = data.notifyOnUpdate ?? true;
  activeHotkey = data.hotkey || DEFAULT_HOTKEY;
  activeClipboardHotkey = data.clipboardHotkey || DEFAULT_CLIPBOARD_HOTKEY;
  hotkeyWarning = data.hotkeyWarning ?? null;
  clipboardPaused = data.clipboardPaused ?? false;
  fetchLinkIcons = data.fetchLinkIcons ?? true;
  clipboardTrailingSpace = data.clipboardTrailingSpace ?? true;
  clipHistory = data.clipboardHistory || [];
  clipFavorites = data.clipboardFavorites || [];
  clipFavicons = data.clipboardFavicons || {};
  selectionMode = data.selectionMode === "copy-only" ? "copy-only" : "paste";

  applyVisualState();
  renderSkinSwatches();
  activeTab = recent.length > 0 ? "recent" : "smileys";
  renderTabs();
  renderBrowseView();
  renderClipboardView();
  if (!data.isVisible) {
    pickerCard.classList.add("pre-open");
  }
  refreshAppUpdateStatus(false);

  await listen<PickerShownPayload | boolean>("picker-shown", (event) => {
    if (typeof event.payload === "boolean") {
      onPickerShown({ openSettings: event.payload, view: "emoji" });
    } else {
      onPickerShown(event.payload);
    }
  });

  await listen<"emoji" | "clipboard">("picker-switch-view", (event) => {
    if (settingsOpen) setSettingsOpen(false);
    setActiveView(event.payload === "clipboard" ? "clipboard" : "emoji", true);
  });

  await listen<ClipboardHistoryPayload>("clipboard-history-changed", (event) => {
    clipHistory = event.payload.history || [];
    clipFavorites = event.payload.favorites || [];
    if (activeView === "clipboard" && !settingsOpen) {
      renderClipboardView();
    }
  });

  await listen<FaviconReadyPayload>("link-favicon-ready", (event) => {
    const { originKey, fileName } = event.payload || {};
    if (!originKey) return;
    clipFavicons[originKey] = fileName || "";
    if (fetchLinkIcons && activeView === "clipboard" && !settingsOpen) {
      applyFaviconsToVisibleRows([originKey]);
    }
  });

  await listen("open-settings", () => {
    setSettingsOpen(true);
  });

  await listen<number>("picker-prepare-hide", (event) => {
    prepareAndHide(event.payload);
  });

  await listen("picker-escape", () => {
    handleEscapeAction();
  });

  let shownEscConflictToast = false;
  await listen("escape-shortcut-failed", () => {
    if (!shownEscConflictToast) {
      shownEscConflictToast = true;
      showToast(`Esc hotkey is in use elsewhere — use ${formatHotkeyDisplay(activeHotkey)} or × to close`);
    }
  });

  await listen<string>("paste-skipped", (event) => {
    showToast(event.payload || "Clipboard preserved — paste skipped");
  });

  await listen<string>("theme-changed", (event) => {
    isLight = event.payload === "light";
    applyVisualState();
  });

  await listen("font-reloaded", async () => {
    const fresh = await invoke<InitialData>("get_initial_data");
    catalog = fresh.categories;
    hasHdFont = fresh.hasHdFont;
    urlCache.clear();
    applyVisualState();
    renderSkinSwatches();
    renderTabs();
    renderBrowseView();
    if (settingsOpen) {
      refreshPackStatus(false);
    }
    showToast(hasHdFont ? "macOS Emoji Pack Active" : "Using Windows Default Emojis");
  });

  await listen<FontPackProgress>("font-pack-progress", (event) => {
    const p = event.payload;
    if (p.stage === "error") {
      packBusy = false;
      packProgressWrap.classList.add("hidden");
      showToast(p.message || "Download failed");
      refreshPackStatus(false);
      return;
    }
    if (p.stage === "done") {
      packBusy = false;
      packProgressFill.style.width = "100%";
      packProgressPct.textContent = "100%";
      packProgressMsg.textContent = p.message;
      window.setTimeout(() => refreshPackStatus(true), 450);
      return;
    }
    packBusy = true;
    packProgressWrap.classList.remove("hidden");
    packProgressFill.style.width = `${Math.max(2, Math.min(100, p.percent)).toFixed(1)}%`;
    packProgressPct.textContent = `${Math.round(p.percent)}%`;
    packProgressMsg.textContent = p.message;
  });

  await listen<AppUpdateStatus>("app-update-status", (event) => {
    renderAppUpdateStatus(event.payload);
  });

  await listen<AppUpdateStatus>("app-update-available", (event) => {
    renderAppUpdateStatus(event.payload);
    const ver = event.payload.latestVersion;
    if (!updateBusy && notifyOnUpdate && ver && lastToastedUpdateVersion !== ver) {
      lastToastedUpdateVersion = ver;
      showToast(`MacMoji v${ver} available`);
    }
  });

  await listen<AppUpdateProgress>("app-update-progress", (event) => {
    const p = event.payload;
    if (p.stage === "error") {
      updateBusy = false;
      appUpdateProgressWrap.classList.add("hidden");
      showToast(p.message || "Update failed");
      refreshAppUpdateStatus(false);
      return;
    }
    updateBusy = true;
    appCheckBtn.classList.add("hidden");
    appInstallBtn.classList.add("hidden");
    appUpdateProgressWrap.classList.remove("hidden");
    appUpdateProgressFill.style.width = `${Math.max(3, Math.min(100, p.percent)).toFixed(1)}%`;
    appUpdateProgressPct.textContent = `${Math.round(p.percent)}%`;
    appUpdateProgressMsg.textContent = p.message;
  });
}

init().catch(console.error);
