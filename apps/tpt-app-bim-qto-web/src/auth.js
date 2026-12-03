// SPDX-License-Identifier: MIT OR Apache-2.0
/**
 * Token storage and the signed-in state.
 *
 * The token lives in sessionStorage: it is gone when the tab closes, and it is not sent to other
 * sites. It is still readable by any script on this origin, so the app keeps no third-party
 * scripts. Who issues tokens is an open decision (todo.md), so sign-in takes a pasted token for now.
 */
import { createSignal } from "solid-js";

export const TOKEN_KEY = "tpt-qto.access-token";

/**
 * @param {Pick<Storage, "getItem" | "setItem" | "removeItem">} [storage]
 */
export function createAuth(storage = globalThis.sessionStorage) {
  const [token, setToken] = createSignal(readStored());

  /** @returns {string | null} */
  function readStored() {
    try {
      return storage.getItem(TOKEN_KEY);
    } catch {
      return null;
    }
  }

  return {
    /** Reactive: the current token, or null. */
    token,
    /** Reactive: true when a token is held. */
    signedIn: () => token() !== null,
    /** The token for the next request. Not reactive; the API client reads it per request. */
    getToken: () => storage.getItem(TOKEN_KEY),
    /** @param {string} value */
    signIn(value) {
      const trimmed = value.trim();
      if (!trimmed) throw new Error("a token is required");
      storage.setItem(TOKEN_KEY, trimmed);
      setToken(trimmed);
    },
    signOut() {
      storage.removeItem(TOKEN_KEY);
      setToken(null);
    },
  };
}
