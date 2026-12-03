// SPDX-License-Identifier: MIT OR Apache-2.0
/**
 * Client for the takeoff, model, audit and compare routes (docs/api/README.md). The server
 * computes every quantity, diff and status; this module only builds requests and reads errors.
 *
 * The token comes from `useToken()`, which session.js wires to auth.js. A 401 calls
 * `onUnauthorized()` (also wired there) so the app can send the user to sign in again.
 */

/** @typedef {{ project: string }} Session */

/** @type {() => string | null} */
let tokenSource = () => null;
/** @type {() => void} */
let unauthorizedHandler = () => {};

/**
 * @param {() => string | null} getToken
 * @param {() => void} [onUnauthorized]
 */
export function useToken(getToken, onUnauthorized = () => {}) {
  tokenSource = getToken;
  unauthorizedHandler = onUnauthorized;
}

/** The current bearer token, for clients that call another origin (the tpt-app-bim viewer). */
export function currentToken() {
  return tokenSource();
}

export class ApiFailure extends Error {
  /**
   * @param {number} status
   * @param {string} code
   * @param {string} message
   * @param {{ path: string, message: string }[]} violations
   */
  constructor(status, code, message, violations = []) {
    super(message);
    this.name = "ApiFailure";
    this.status = status;
    this.code = code;
    this.violations = violations;
  }
}

/** @param {string} text @returns {any} */
function parseJson(text) {
  if (!text) return null;
  try {
    return JSON.parse(text);
  } catch {
    return null;
  }
}

/**
 * Sends one request. Throws ApiFailure on any non-2xx status, using the server's error envelope.
 * @param {string} method
 * @param {string} path absolute path starting with /api/v1 (or /health)
 * @param {unknown} [body]
 * @param {{ anonymous?: boolean }} [opts] anonymous sends no token (used for /health)
 * @returns {Promise<any>}
 */
export async function request(method, path, body, opts = {}) {
  /** @type {Record<string, string>} */
  const headers = { Accept: "application/json" };
  const token = opts.anonymous ? null : tokenSource();
  if (token) headers.Authorization = `Bearer ${token}`;
  if (body !== undefined) headers["Content-Type"] = "application/json";

  const res = await fetch(path, {
    method,
    headers,
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const data = parseJson(await res.text());
  if (res.ok) return data;
  if (res.status === 401) unauthorizedHandler();

  const err = data?.error ?? {};
  // 422 rule-set failures carry `violations`; the envelope may hold it inside `error` or beside it.
  const violations = data?.violations ?? err.violations ?? [];
  throw new ApiFailure(
    res.status,
    err.code ?? "http_error",
    err.message ?? `HTTP ${res.status}`,
    Array.isArray(violations) ? violations : [],
  );
}

/** @param {string} project @param {string} [rest] */
function projectPath(project, rest = "") {
  return `/api/v1/projects/${encodeURIComponent(project)}${rest}`;
}

/** @param {Session} s */
export const listModels = (s) => request("GET", projectPath(s.project, "/models")).then((r) => r.items);

/** @param {Session} s */
export const listRuleSets = (s) => request("GET", projectPath(s.project, "/rules")).then((r) => r.items);

/** @param {Session} s @param {string} ruleSetId */
export const getRuleSet = (s, ruleSetId) =>
  request("GET", projectPath(s.project, `/rules/${encodeURIComponent(ruleSetId)}`));

/** @param {Session} s */
export const listTakeoffs = (s) => request("GET", projectPath(s.project, "/takeoffs")).then((r) => r.items);

/** @param {Session} s @param {string} takeoffId */
export const getTakeoff = (s, takeoffId) =>
  request("GET", projectPath(s.project, `/takeoffs/${encodeURIComponent(takeoffId)}`));

/** @param {Session} s @param {string} takeoffId */
export const getAudit = (s, takeoffId) =>
  request("GET", projectPath(s.project, `/takeoffs/${encodeURIComponent(takeoffId)}/audit`)).then(
    (r) => r.items,
  );

/**
 * @param {Session} s
 * @param {{ model_id: string, rule_set_id: string }} input
 */
export const createTakeoff = (s, input) => request("POST", projectPath(s.project, "/takeoffs"), input);

/**
 * Compares a base takeoff with another one. The server answers 409 unless both are completed.
 * @param {Session} s
 * @param {string} takeoffId
 * @param {string} withId
 */
export const compareTakeoffs = (s, takeoffId, withId) =>
  request(
    "GET",
    projectPath(
      s.project,
      `/takeoffs/${encodeURIComponent(takeoffId)}/compare?with=${encodeURIComponent(withId)}`,
    ),
  );

/** Liveness check for the header. No token needed. @returns {Promise<string>} */
export async function health() {
  try {
    const body = await request("GET", "/health", undefined, { anonymous: true });
    return body?.status ?? "unknown";
  } catch {
    return "unreachable";
  }
}
