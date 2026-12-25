import type { AppUpdateStatus } from "./types.ts";

export interface AppUpdateUiDecision {
  busy: boolean;
  showProgress: boolean;
  showCheckBtn: boolean;
  showInstallBtn: boolean;
  showDot: boolean;
}

/**
 * Computes UI visibility for the Settings updater card without ever letting
 * stale non-busy status payloads hide an active download in progress.
 */
export function resolveAppUpdateUiState(
  status: AppUpdateStatus,
  activeDownloadBusy: boolean,
  notifyOnUpdate: boolean
): AppUpdateUiDecision {
  const busy = activeDownloadBusy || status.busy;
  const showDot = Boolean(status.updateAvailable && notifyOnUpdate);

  if (busy) {
    return {
      busy: true,
      showProgress: true,
      showCheckBtn: false,
      showInstallBtn: false,
      showDot,
    };
  }

  return {
    busy: false,
    showProgress: false,
    showCheckBtn: true,
    showInstallBtn: Boolean(status.updateAvailable && status.latestVersion),
    showDot,
  };
}
