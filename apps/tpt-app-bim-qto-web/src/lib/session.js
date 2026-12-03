// SPDX-License-Identifier: MIT OR Apache-2.0
/**
 * Sign-in input checks and sessionStorage helpers. The storage is injected,
 * so these run under `node --test` with a fake.
 */

/** @typedef {import('./types.js').Session} Session */

/** @typedef {Pick<Storage, "getItem" | "setItem" | "removeItem">} KeyValueStorage */

export const TOKEN_KEY = "tpt-bim-qto.token";
export const BASE_URL_KEY = "tpt-bim-qto.baseUrl";

/**
 * @template T
 * @typedef {{ok: true, value: T} | {ok: false, error: string}} Result
 */

/**
 * Accepts "" (same origin), a path prefix such as "/proxy", or an http(s) origin.
 * A trailing "/api" is dropped, because the client adds "/api/v1" itself.
 * @param {string} raw
 * @returns {Result<string>}
 */
export function normalizeBaseUrl(raw) {
  const value = (raw ?? "").trim().replace(/\/+$/, "").replace(/\/api$/, "");
  if (value === "") return { ok: true, value: "" };
  if (value.startsWith("/") && !value.startsWith("//")) return { ok: true, value };
  if (/^https?:\/\/[^/\s]+(\/\S*)?$/.test(value)) return { ok: true, value };
  return {
    ok: false,
    error: 'Use an empty value for same origin, a path such as /proxy, or an http(s) URL.',
  };
}

/**
 * Accepts a pasted JWT, with an optional "Bearer " prefix. Checks the shape only;
 * the server validates the signature.
 * @param {string} raw
 * @returns {Result<string>}
 */
export function normalizeToken(raw) {
  const value = (raw ?? "").trim().replace(/^Bearer\s+/i, "").trim();
  if (/^[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+$/.test(value)) {
    return { ok: true, value };
  }
  return { ok: false, error: "Paste a JWT: three dot-separated base64url segments." };
}

/**
 * @param {KeyValueStorage} storage
 * @returns {Session | null}
 */
export function readSession(storage) {
  const token = storage.getItem(TOKEN_KEY);
  if (!token) return null;
  return { token, baseUrl: storage.getItem(BASE_URL_KEY) ?? "" };
}

/**
 * @param {KeyValueStorage} storage
 * @param {Session} session
 */
export function writeSession(storage, session) {
  storage.setItem(TOKEN_KEY, session.token);
  storage.setItem(BASE_URL_KEY, session.baseUrl);
}

/** @param {KeyValueStorage} storage */
export function clearSession(storage) {
  storage.removeItem(TOKEN_KEY);
  storage.removeItem(BASE_URL_KEY);
}
