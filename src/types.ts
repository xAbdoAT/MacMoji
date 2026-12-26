export interface EmojiItem {
  e: string;
  base?: string;
  n: string;
  s?: string;
  k: string;
  v: string[];
}

export interface EmojiCategory {
  id: string;
  name: string;
  emojis: EmojiItem[];
}

export type ClipKind = "text" | "link" | "image";
export type ClipPage = "history" | "favorites";
export type ClipFilter = "all" | "text" | "link" | "image";

export interface ClipboardItem {
  id: string;
  kind: ClipKind;
  text?: string;
  imageFile?: string;
  thumbFile?: string;
  width?: number;
  height?: number;
  byteSize?: number;
  contentHash: string;
  createdAt: number;
  favorite: boolean;
  pinned?: boolean;
  pinnedAt?: number;
}

export interface FaviconReadyPayload {
  originKey: string;
  fileName: string | null;
}

export interface ClipboardHistoryPayload {
  history: ClipboardItem[];
  favorites: ClipboardItem[];
}

export interface PickerShownPayload {
  openSettings: boolean;
  view: "emoji" | "clipboard";
}

export interface InitialData {
  categories: EmojiCategory[];
  recent: EmojiItem[];
  skinPrefs: Record<string, string>;
  theme: "dark" | "light";
  appIcon: "smoked" | "pearl";
  win10Blur: boolean;
  alwaysOnTop: boolean;
  showPreviewBar: boolean;
  restoreClipboard: boolean;
  defaultSkinTone: number;
  startupEnabled: boolean;
  isWin11: boolean;
  hasHdFont: boolean;
  fontPath: string | null;
  positionMode: string;
  appVersion: string;
  autoCheckUpdates: boolean;
  notifyOnUpdate: boolean;
  hotkey: string;
  hotkeyWarning?: string | null;
  hotkeyNotice?: { level: "error" | "warning"; message: string } | null;
  clipboardHotkey: string;
  clipboardHotkeyNotice?: { level: "error" | "warning"; message: string } | null;
  clipboardPaused: boolean;
  fetchLinkIcons: boolean;
  clipboardTrailingSpace: boolean;
  clipboardHistory: ClipboardItem[];
  clipboardFavorites: ClipboardItem[];
  clipboardFavicons: Record<string, string>;
  selectionMode: "paste" | "copy-only";
  isVisible?: boolean;
}

export interface AppUpdateStatus {
  currentVersion: string;
  updateAvailable: boolean;
  latestVersion: string | null;
  latestTag: string | null;
  releaseNotes: string | null;
  assetName: string | null;
  downloadUrl: string | null;
  assetSha256: string | null;
  assetSizeMb: number | null;
  checked: boolean;
  error: string | null;
  busy: boolean;
}

export interface AppUpdateProgress {
  stage: string;
  percent: number;
  downloadedMb: number;
  totalMb: number;
  message: string;
}

export interface SelectResponse {
  recent: EmojiItem[];
  skinPrefs: Record<string, string>;
}

export interface FontPackStatus {
  installed: boolean;
  systemApplied: boolean;
  installedTag: string | null;
  latestTag: string | null;
  latestName: string | null;
  latestSizeMb: number | null;
  updateAvailable: boolean;
  pendingRestart: boolean;
  busy: boolean;
}

export interface FontPackProgress {
  stage: string;
  percent: number;
  downloadedMb: number;
  totalMb: number;
  message: string;
}
