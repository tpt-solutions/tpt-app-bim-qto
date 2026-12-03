// SPDX-License-Identifier: MIT OR Apache-2.0
/**
 * Hash routes (#/projects/...). Hash routing needs no server rewrite rules, so the
 * static build can be served from any host.
 */

/**
 * @typedef {"signin"|"projects"|"project"|"rules"|"rule-new"|"rule"|"takeoffs"|"takeoff"|"compare"|"not-found"} RouteName
 */

/**
 * @typedef {Object} Route
 * @property {RouteName} name
 * @property {Record<string, string>} params
 */

/** Order matters: "rule-new" must come before "rule", or "new" would match :rid. */
const ROUTES = /** @type {const} */ ([
  ["signin", "/sign-in"],
  ["projects", "/projects"],
  ["project", "/projects/:pid"],
  ["rules", "/projects/:pid/rules"],
  ["rule-new", "/projects/:pid/rules/new"],
  ["rule", "/projects/:pid/rules/:rid"],
  ["takeoffs", "/projects/:pid/takeoffs"],
  ["takeoff", "/projects/:pid/takeoffs/:tid"],
  ["compare", "/projects/:pid/takeoffs/:tid/compare"],
]);

/**
 * @param {string} pattern
 * @param {string[]} segments
 * @returns {Record<string, string> | null}
 */
function matchPattern(pattern, segments) {
  const parts = pattern.split("/").filter(Boolean);
  if (parts.length !== segments.length) return null;
  /** @type {Record<string, string>} */
  const params = {};
  for (let i = 0; i < parts.length; i++) {
    if (parts[i].startsWith(":")) {
      params[parts[i].slice(1)] = segments[i];
    } else if (parts[i] !== segments[i]) {
      return null;
    }
  }
  return params;
}

/**
 * Match a hash ("#/projects/p1") or a path ("/projects/p1"). A query string is ignored.
 * An empty path goes to "projects".
 * @param {string} hashOrPath
 * @returns {Route}
 */
export function matchRoute(hashOrPath) {
  const path = hashOrPath.replace(/^#/, "").split("?")[0];
  const segments = path.split("/").filter(Boolean).map((s) => {
    try {
      return decodeURIComponent(s);
    } catch {
      return s;
    }
  });
  if (segments.length === 0) return { name: "projects", params: {} };
  for (const [name, pattern] of ROUTES) {
    const params = matchPattern(pattern, segments);
    if (params) return { name, params };
  }
  return { name: "not-found", params: {} };
}

/**
 * Build a hash link for a named route, encoding each parameter.
 * @param {RouteName} name
 * @param {Record<string, string>} [params]
 * @returns {string} For example "#/projects/p1/takeoffs/t1".
 */
export function routePath(name, params = {}) {
  const entry = ROUTES.find(([n]) => n === name);
  if (!entry) return "#/projects";
  const path = entry[1].replace(/:(\w+)/g, (_, key) => encodeURIComponent(params[key] ?? ""));
  return `#${path}`;
}
