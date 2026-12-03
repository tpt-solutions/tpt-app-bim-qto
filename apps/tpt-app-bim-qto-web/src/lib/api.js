// SPDX-License-Identifier: MIT OR Apache-2.0
/**
 * HTTP client for the tpt-app-bim-qto API (docs/api/README.md).
 *
 * The fetch implementation is injected, so this module runs under `node --test`
 * without a network. It holds no domain logic: it sends and receives payloads.
 */

/** @typedef {import('./types.js').Project} Project */
/** @typedef {import('./types.js').Model} Model */
/** @typedef {import('./types.js').RuleSetDocument} RuleSetDocument */
/** @typedef {import('./types.js').RuleRecord} RuleRecord */
/** @typedef {import('./types.js').Takeoff} Takeoff */
/** @typedef {import('./types.js').TakeoffDetail} TakeoffDetail */
/** @typedef {import('./types.js').AuditEvent} AuditEvent */
/** @typedef {import('./types.js').CompareResponse} CompareResponse */
/** @typedef {import('./types.js').ExportResult} ExportResult */
/** @typedef {import('./types.js').Identity} Identity */
/** @typedef {import('./types.js').Violation} Violation */

/** Error from the API, or a transport failure (status 0). */
export class ApiError extends Error {
  /**
   * @param {number} status HTTP status, or 0 when the server was not reached.
   * @param {string} code Machine code from the error envelope.
   * @param {string} message
   * @param {Violation[]} [violations] Present on rule-set 422 responses.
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
 * Build a full URL from the origin prefix, a path and optional query parameters.
 * @param {string} baseUrl "" for same origin, or an origin such as "https://host".
 * @param {string} path Path starting with "/".
 * @param {Record<string, string>} [query]
 * @returns {string}
 */
export function buildUrl(baseUrl, path, query) {
  const base = baseUrl.replace(/\/+$/, "");
  const qs = query ? new URLSearchParams(query).toString() : "";
  return qs ? `${base}${path}?${qs}` : `${base}${path}`;
}

/**
 * Turn a non-2xx response into an ApiError, using the error envelope when present.
 * @param {Response} res
 * @returns {Promise<ApiError>}
 */
async function toApiError(res) {
  /** @type {any} */
  let body = null;
  try {
    body = await res.json();
  } catch {
    body = null;
  }
  const err = body && body.error ? body.error : null;
  const code = err && err.code ? err.code : "http_error";
  const message = err && err.message ? err.message : res.statusText || `HTTP ${res.status}`;
  const violations = body && Array.isArray(body.violations) ? body.violations : [];
  return new ApiError(res.status, code, message, violations);
}

/**
 * Normalise a rule-set response. Create and update return a wrapper
 * `{id, project_id, updated_at, document}`; a plain GET may return the bare
 * document, and then `id` is null unless the server includes it.
 * @param {any} raw
 * @returns {RuleRecord}
 */
export function toRuleRecord(raw) {
  if (raw && typeof raw === "object" && "document" in raw) {
    return { id: raw.id ?? null, updated_at: raw.updated_at ?? null, document: raw.document };
  }
  return {
    id: raw && raw.id ? raw.id : null,
    updated_at: raw && raw.updated_at !== undefined ? raw.updated_at : null,
    document: { name: raw.name, standard: raw.standard, rules: raw.rules ?? [] },
  };
}

/**
 * @typedef {Object} ClientOptions
 * @property {string} baseUrl Origin prefix: "" for same origin.
 * @property {string} token Bearer JWT.
 * @property {typeof fetch} [fetchImpl] Injected for tests. Defaults to the global fetch.
 */

/**
 * Create an API client bound to one base URL and token.
 * @param {ClientOptions} options
 */
export function createApiClient({ baseUrl, token, fetchImpl = globalThis.fetch }) {
  /**
   * @param {string} method
   * @param {string} path
   * @param {{query?: Record<string,string>, body?: unknown}} [opts]
   * @returns {Promise<any>}
   */
  async function request(method, path, opts = {}) {
    /** @type {Record<string, string>} */
    const headers = { Accept: "application/json", Authorization: `Bearer ${token}` };
    /** @type {RequestInit} */
    const init = { method, headers };
    if (opts.body !== undefined) {
      headers["Content-Type"] = "application/json";
      init.body = JSON.stringify(opts.body);
    }
    let res;
    try {
      res = await fetchImpl(buildUrl(baseUrl, path, opts.query), init);
    } catch {
      throw new ApiError(0, "network_error", "Could not reach the server. Check the API base URL and that the server is running.");
    }
    if (!res.ok) throw await toApiError(res);
    return res.json();
  }

  /** @param {string} pid */
  const project = (pid) => `/api/v1/projects/${encodeURIComponent(pid)}`;
  /** @param {string} pid @param {string} tid */
  const takeoff = (pid, tid) => `${project(pid)}/takeoffs/${encodeURIComponent(tid)}`;

  return {
    /** GET /api/v1/me. @returns {Promise<Identity>} */
    me: () => request("GET", "/api/v1/me"),

    /**
     * GET /health (no token). Resolves to the status string.
     * @returns {Promise<string>}
     */
    async health() {
      try {
        const res = await fetchImpl(buildUrl(baseUrl, "/health"));
        if (!res.ok) return `HTTP ${res.status}`;
        const body = await res.json();
        return body.status ?? "unknown";
      } catch {
        return "unreachable";
      }
    },

    /**
     * Projects can only be created today. If GET is not served (404/405), resolves
     * to null so the caller falls back to the locally remembered list.
     * @returns {Promise<Project[] | null>}
     */
    async listProjects() {
      try {
        const body = await request("GET", "/api/v1/projects");
        return body.items ?? [];
      } catch (e) {
        if (e instanceof ApiError && (e.status === 404 || e.status === 405)) return null;
        throw e;
      }
    },

    /** @param {string} name @returns {Promise<Project>} */
    createProject: (name) => request("POST", "/api/v1/projects", { body: { name } }),

    /** @param {string} pid @returns {Promise<Model[]>} */
    async listModels(pid) {
      return (await request("GET", `${project(pid)}/models`)).items;
    },

    /** @param {string} pid @param {string} neutralModelKey @returns {Promise<Model>} */
    createModel: (pid, neutralModelKey) =>
      request("POST", `${project(pid)}/models`, { body: { neutral_model_key: neutralModelKey } }),

    /** @param {string} pid @returns {Promise<RuleRecord[]>} */
    async listRules(pid) {
      const body = await request("GET", `${project(pid)}/rules`);
      return body.items.map(toRuleRecord);
    },

    /** @param {string} pid @param {string} rid @returns {Promise<RuleRecord>} */
    async getRule(pid, rid) {
      return toRuleRecord(await request("GET", `${project(pid)}/rules/${encodeURIComponent(rid)}`));
    },

    /** @param {string} pid @param {RuleSetDocument} doc @returns {Promise<RuleRecord>} */
    async createRule(pid, doc) {
      return toRuleRecord(await request("POST", `${project(pid)}/rules`, { body: doc }));
    },

    /**
     * @param {string} pid
     * @param {string} rid
     * @param {RuleSetDocument} doc
     * @returns {Promise<RuleRecord>}
     */
    async updateRule(pid, rid, doc) {
      return toRuleRecord(
        await request("PUT", `${project(pid)}/rules/${encodeURIComponent(rid)}`, { body: doc }),
      );
    },

    /** @param {string} pid @returns {Promise<Takeoff[]>} */
    async listTakeoffs(pid) {
      return (await request("GET", `${project(pid)}/takeoffs`)).items;
    },

    /**
     * The run is inline on the server, so the response is already the final state
     * (201). A failed run is also 201 with status "failed". No polling is needed.
     * @param {string} pid
     * @param {{model_id: string, rule_set_id: string}} input
     * @returns {Promise<Takeoff>}
     */
    createTakeoff: (pid, input) => request("POST", `${project(pid)}/takeoffs`, { body: input }),

    /** @param {string} pid @param {string} tid @returns {Promise<Takeoff & TakeoffDetail>} */
    getTakeoff: (pid, tid) => request("GET", takeoff(pid, tid)),

    /** @param {string} pid @param {string} tid @returns {Promise<AuditEvent[]>} */
    async listAudit(pid, tid) {
      return (await request("GET", `${takeoff(pid, tid)}/audit`)).items;
    },

    /**
     * @param {string} pid
     * @param {string} tid
     * @param {string} otherTid
     * @returns {Promise<CompareResponse>}
     */
    compare: (pid, tid, otherTid) =>
      request("GET", `${takeoff(pid, tid)}/compare`, { query: { with: otherTid } }),

    /**
     * Export is being implemented on the server. Until then it may answer 404.
     * @param {string} pid
     * @param {string} tid
     * @param {"csv"|"xlsx"} format
     * @returns {Promise<ExportResult>}
     */
    exportTakeoff: (pid, tid, format) =>
      request("POST", `${takeoff(pid, tid)}/export`, { body: { format } }),
  };
}
