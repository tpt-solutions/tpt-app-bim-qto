// SPDX-License-Identifier: MIT OR Apache-2.0
/**
 * Token storage and the signed-in state.
 *
 * The token lives in sessionStorage: it is gone when the tab closes, and it is not sent to other
 * sites. It is still readable by any script on this origin, so the app keeps no third-party
 * scripts. Who issues tokens is an open decision (todo.md), so sign-in takes a pasted token for now.
 *
 * Local single-user mode (ADR 0019) needs no sign-in: the server acts as one local user, and
 * `/health` says so. The app then treats the user as signed in from the start.
 */
import { createSignal } from "solid-js";

export const TOKEN_KEY = "tpt-qto.access-token";

/**
 * True when the server's `/health` body says it runs in local mode. Anything else, including a
 * body that is not an object, means token sign-in.
 * @param {unknown} body
 * @returns {boolean}
 */
export function isLocalAuth(body) {
  return typeof body === "object" && body !== null && /** @type {{auth?: unknown}} */ (body).auth === "local";
}

/**
 * @param {Pick<Storage, "getItem" | "setItem" | "removeItem">} [storage]
 * @param {{ localMode?: boolean }} [options] `localMode` true skips sign-in (see `isLocalAuth`).
 */
export function createAuth(storage = globalThis.sessionStorage, { localMode = false } = {}) {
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
    /** True when the server runs in local single-user mode, so no sign-in is needed. */
    isLocal: () => localMode,
    /** Reactive: true when a token is held, or the server is in local mode. */
    signedIn: () => localMode || token() !== null,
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
