// SPDX-License-Identifier: MIT OR Apache-2.0
/**
 * The selected project id, kept in sessionStorage so it lasts for the tab only.
 * The access token is not stored here: auth.js owns it (see session.js).
 */

const KEY = "tpt-app-bim-qto.project";

/**
 * @param {{ getItem(k: string): string | null } | undefined} [storage]
 * @returns {{ project: string }}
 */
export function loadSettings(storage = globalThis.sessionStorage) {
  try {
    return { project: storage?.getItem(KEY) ?? "" };
  } catch {
    return { project: "" };
  }
}

const BIM_KEY = "tpt-app-bim-qto.bimBase";

/**
 * Where the tpt-app-bim API lives (for glTF). Empty means same origin.
 * @param {{ getItem(k: string): string | null } | undefined} [storage]
 * @returns {string}
 */
export function loadBimBase(storage = globalThis.sessionStorage) {
  try {
    return storage?.getItem(BIM_KEY) ?? "";
  } catch {
    return "";
  }
}

/**
 * @param {string} base
 * @param {{ setItem(k: string, v: string): void } | undefined} [storage]
 */
export function saveBimBase(base, storage = globalThis.sessionStorage) {
  storage?.setItem(BIM_KEY, base.trim().replace(/\/+$/, ""));
}

/**
 * @param {{ project: string }} settings
 * @param {{ setItem(k: string, v: string): void } | undefined} [storage]
 */
export function saveSettings(settings, storage = globalThis.sessionStorage) {
  storage?.setItem(KEY, settings.project.trim());
}
