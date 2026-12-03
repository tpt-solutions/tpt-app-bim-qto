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

/**
 * @param {{ project: string }} settings
 * @param {{ setItem(k: string, v: string): void } | undefined} [storage]
 */
export function saveSettings(settings, storage = globalThis.sessionStorage) {
  storage?.setItem(KEY, settings.project.trim());
}
