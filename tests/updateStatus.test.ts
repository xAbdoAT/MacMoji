import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { resolveAppUpdateUiState } from "../src/updateStatus.ts";
import type { AppUpdateStatus } from "../src/types.ts";

function makeStatus(overrides: Partial<AppUpdateStatus> = {}): AppUpdateStatus {
  return {
    currentVersion: "1.0.6",
    updateAvailable: true,
    latestVersion: "1.0.7",
    latestTag: "v1.0.7",
    releaseNotes: "## MacMoji v1.0.7",
    assetName: "MacMoji_1.0.7_x64-setup.exe",
    downloadUrl: "https://example.invalid/setup.exe",
    assetSha256: "abc",
    assetSizeMb: 2.4,
    checked: true,
    error: null,
    busy: false,
    ...overrides,
  };
}

describe("resolveAppUpdateUiState", () => {
  it("never clears updateBusy or hides progress when busy=false status arrives mid-download", () => {
    // Active download started on frontend (updateBusy = true), backend emits status/available with busy=false
    const decision = resolveAppUpdateUiState(makeStatus({ busy: false }), true, true);
    assert.deepEqual(decision, {
      busy: true,
      showProgress: true,
      showCheckBtn: false,
      showInstallBtn: false,
      showDot: true,
    });
  });

  it("stays in progress mode when backend reports busy=true", () => {
    const decision = resolveAppUpdateUiState(makeStatus({ busy: true }), false, false);
    assert.deepEqual(decision, {
      busy: true,
      showProgress: true,
      showCheckBtn: false,
      showInstallBtn: false,
      showDot: false,
    });
  });

  it("shows check and install buttons once download completes or errors with busy=false", () => {
    const ready = resolveAppUpdateUiState(makeStatus({ busy: false }), false, true);
    assert.deepEqual(ready, {
      busy: false,
      showProgress: false,
      showCheckBtn: true,
      showInstallBtn: true,
      showDot: true,
    });

    const upToDate = resolveAppUpdateUiState(
      makeStatus({ updateAvailable: false, latestVersion: null, busy: false }),
      false,
      true
    );
    assert.deepEqual(upToDate, {
      busy: false,
      showProgress: false,
      showCheckBtn: true,
      showInstallBtn: false,
      showDot: false,
    });
  });
});
