// SPDX-License-Identifier: MIT OR Apache-2.0
/**
 * HTTP client for the tpt-app-bim-qto API (spec §7). Holds no domain logic.
 *
 * Every request carries the bearer token from `getToken()`. A 401 calls `onUnauthorized()` so
 * the app can drop the token and send the user to sign in again.
 */

/** @typedef {{ path: string, message: string }} Violation */
/** @typedef {{ target: string, category: string, waste: number }} Rule */
/** @typedef {{ name: string, standard: string, rules: Rule[] }} RuleDocument */
/** @typedef {{ id: string, project_id: string, updated_at: number, document: RuleDocument }} RuleSet */
/** @typedef {{ id: string, name: string }} Project */

export class ApiError extends Error {
  /**
   * @param {number} status HTTP status.
   * @param {string} code Machine code from the error body, or "http_error".
   * @param {string} message Human-readable message.
   * @param {Violation[]} violations Rule-set problems (422 only).
   */
  constructor(status, code, message, violations = []) {
    super(message);
    this.name = "ApiError";
    this.status = status;
    this.code = code;
    this.violations = violations;
  }
}

/**
 * @param {{
 *   baseUrl?: string,
 *   fetchImpl?: typeof fetch,
 *   getToken?: () => string | null,
 *   onUnauthorized?: () => void,
 * }} [options]
 */
export function createApi({
  baseUrl = "",
  fetchImpl = (...args) => globalThis.fetch(...args),
  getToken = () => null,
  onUnauthorized = () => {},
} = {}) {
  /**
   * @param {string} method
   * @param {string} path
   * @param {unknown} [body]
   * @returns {Promise<any>}
   */
  async function request(method, path, body) {
    /** @type {Record<string, string>} */
    const headers = { Accept: "application/json" };
    const token = getToken();
    if (token) headers.Authorization = `Bearer ${token}`;
    let payload;
    if (body !== undefined) {
      headers["Content-Type"] = "application/json";
      payload = JSON.stringify(body);
    }

    const res = await fetchImpl(baseUrl + path, { method, headers, body: payload });
    const text = await res.text();
    let data = null;
    if (text) {
      try {
        data = JSON.parse(text);
      } catch {
        data = null;
      }
    }

    if (!res.ok) {
      if (res.status === 401) onUnauthorized();
      const err = data?.error ?? {};
      throw new ApiError(
        res.status,
        err.code ?? "http_error",
        err.message ?? `HTTP ${res.status}`,
        Array.isArray(data?.violations) ? data.violations : [],
      );
    }
    return data;
  }

  const seg = encodeURIComponent;

  return {
    /** The caller's subject and tenant. Used to check a token is accepted. */
    me: () => request("GET", "/api/v1/me"),

    /** @returns {Promise<Project[]>} */
    listProjects: async () => (await request("GET", "/api/v1/projects")).items,

    /** @returns {Promise<Project>} */
    createProject: (name) => request("POST", "/api/v1/projects", { name }),

    /** @returns {Promise<RuleSet[]>} */
    listRuleSets: async (projectId) =>
      (await request("GET", `/api/v1/projects/${seg(projectId)}/rules`)).items,

    /** @returns {Promise<RuleSet>} */
    getRuleSet: (projectId, ruleSetId) =>
      request("GET", `/api/v1/projects/${seg(projectId)}/rules/${seg(ruleSetId)}`),

    /** @returns {Promise<RuleSet>} */
    createRuleSet: (projectId, document) =>
      request("POST", `/api/v1/projects/${seg(projectId)}/rules`, document),

    /** @returns {Promise<RuleSet>} */
    updateRuleSet: (projectId, ruleSetId, document) =>
      request("PUT", `/api/v1/projects/${seg(projectId)}/rules/${seg(ruleSetId)}`, document),
  };
}
